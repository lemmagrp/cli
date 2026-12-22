use std::fs;
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

const PROBE_USER_AGENT: &str =
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const PROBE_ACCEPT: &str = "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8";

pub struct Response {
    pub status: u16,
    pub body: String,
}

pub struct Probe {
    pub status: u16,
}

/// Performs an HTTP request through `curl`, keeping credentials out of the
/// process arguments by writing them to a private temporary config file.
pub fn request(
    method: &str,
    url: &str,
    headers: &[(String, String)],
    body: Option<&str>,
) -> Result<Response, String> {
    let mut config = String::new();
    config.push_str("silent\nshow-error\nlocation\ngloboff\nconnect-timeout = 10\nmax-time = 30\n");
    config.push_str(&format!("request = {}\n", quote(method)));
    config.push_str(&format!("url = {}\n", quote(url)));
    config.push_str("write-out = \"\\n%{http_code}\"\n");
    for (name, value) in headers {
        let header = format!("{}: {}", name, value);
        config.push_str(&format!("header = {}\n", quote(&header)));
    }
    if let Some(payload) = body {
        config.push_str(&format!("data = {}\n", quote(payload)));
    }

    let stdout = run_config(&config)?;
    let (body, code) = match stdout.rsplit_once('\n') {
        Some((body, code)) => (body.to_string(), code.trim()),
        None => (stdout, ""),
    };
    let status = code
        .parse::<u16>()
        .map_err(|_| "curl did not report an HTTP status".to_string())?;
    Ok(Response { status, body })
}

/// Probes a URL without downloading its response body, falling back from HEAD
/// to a ranged GET when the server rejects or mishandles HEAD requests.
pub fn probe(url: &str) -> Result<Probe, String> {
    match probe_once(url, true) {
        Ok(probe) if !needs_get_fallback(probe.status) => Ok(probe),
        Ok(head_probe) => match probe_once(url, false) {
            Ok(get_probe) => Ok(get_probe),
            Err(_) if head_probe.status != 0 => Ok(head_probe),
            Err(message) => Err(message),
        },
        Err(head_error) => probe_once(url, false).map_err(|_| head_error),
    }
}

fn needs_get_fallback(status: u16) -> bool {
    matches!(status, 0 | 400 | 403 | 405 | 406 | 501)
}

fn probe_once(url: &str, head: bool) -> Result<Probe, String> {
    let mut config = String::new();
    config.push_str("silent\nshow-error\nlocation\ngloboff\nmax-redirs = 10\n");
    config.push_str("connect-timeout = 8\nmax-time = 25\n");
    if head {
        config.push_str("head\n");
    } else {
        config.push_str("range = \"0-2047\"\n");
    }
    config.push_str("output = \"/dev/null\"\n");
    config.push_str(&format!("url = {}\n", quote(url)));
    config.push_str(&format!(
        "header = {}\n",
        quote(&format!("User-Agent: {}", PROBE_USER_AGENT))
    ));
    config.push_str(&format!(
        "header = {}\n",
        quote(&format!("Accept: {}", PROBE_ACCEPT))
    ));
    config.push_str("write-out = \"%{http_code}\"\n");

    let stdout = run_config(&config)?;
    let status = stdout
        .trim()
        .parse::<u16>()
        .map_err(|_| "curl did not report an HTTP status".to_string())?;
    if status == 0 {
        return Err("curl did not receive an HTTP response".to_string());
    }
    Ok(Probe { status })
}

fn run_config(config: &str) -> Result<String, String> {
    let path = temp_path();
    let write_result = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)
        .and_then(|mut file| {
            file.write_all(config.as_bytes())?;
            file.sync_all()
        });
    if let Err(err) = write_result {
        let _ = fs::remove_file(&path);
        return Err(format!("could not write the curl configuration: {}", err));
    }

    let output = Command::new("curl")
        .arg("--config")
        .arg(&path)
        .output();
    let _ = fs::remove_file(&path);

    let output = output.map_err(|err| format!("could not run curl: {}", err))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        return Err(if message.is_empty() {
            format!("curl exited with {}", output.status)
        } else {
            message
        });
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn temp_path() -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.subsec_nanos())
        .unwrap_or(0);
    let count = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "lemma-curl-{}-{}-{}.conf",
        std::process::id(),
        count,
        nanos
    ))
}

fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}
