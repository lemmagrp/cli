use crate::cachefile::{self, Entry};
use crate::http;
use crate::json::Json;
use crate::model::*;
use std::collections::{HashMap, HashSet};
use std::env;
use std::path::{Path, PathBuf};
use std::thread;

pub(crate) fn markdown_urls(value: &str) -> Vec<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        if bytes[i] == b']' && bytes[i + 1] == b'(' {
            let start = i + 2;
            let mut j = start;
            let mut depth = 1i32;
            while j < bytes.len() {
                match bytes[j] {
                    b'(' => depth += 1,
                    b')' => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            if j < bytes.len() && depth == 0 {
                out.push(value[start..j].trim().to_string());
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(high), Some(low)) = (hex_value(bytes[i + 1]), hex_value(bytes[i + 2])) {
                out.push(high * 16 + low);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode_doi_path(doi: &str) -> String {
    let mut out = String::with_capacity(doi.len());
    for byte in doi.bytes() {
        if byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'.' | b'_' | b'~' | b'/' | b':')
        {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}

fn valid_doi_syntax(doi: &str) -> bool {
    let Some((prefix, suffix)) = doi.split_once('/') else {
        return false;
    };
    let Some(registrant) = prefix.strip_prefix("10.") else {
        return false;
    };
    !registrant.is_empty()
        && registrant.len() >= 4
        && registrant.len() <= 9
        && registrant.bytes().all(|b| b.is_ascii_digit())
        && !suffix.is_empty()
}

fn strip_route_suffix(mut doi: &str) -> &str {
    const SUFFIXES: &[&str] = &[
        "/html",
        "/pdf",
        "/epub",
        "/abs",
        "/full",
        "/abstract",
        "/references",
        "/figures",
        "/xml",
        ".html",
        ".pdf",
        ".full",
        ".abstract",
        ".short",
    ];
    loop {
        let lower = doi.to_ascii_lowercase();
        let mut changed = false;
        for suffix in SUFFIXES {
            if lower.ends_with(suffix) && doi.len() > suffix.len() {
                doi = &doi[..doi.len() - suffix.len()];
                changed = true;
                break;
            }
        }
        if !changed {
            return doi;
        }
    }
}

fn find_doi_in_path(path: &str) -> Option<String> {
    let bytes = path.as_bytes();
    for i in 0..bytes.len() {
        if (i == 0 || bytes[i - 1] == b'/') && path[i..].starts_with("10.") {
            let candidate = strip_route_suffix(&path[i..]);
            if valid_doi_syntax(candidate) {
                return Some(candidate.to_string());
            }
        }
    }
    None
}

fn trim_taylor_slug(doi: &str) -> &str {
    let mut parts = doi.splitn(3, '/');
    let _prefix = parts.next();
    let _suffix = parts.next();
    if parts.next().is_some() {
        let end = doi
            .match_indices('/')
            .nth(1)
            .map(|(idx, _)| idx)
            .unwrap_or(doi.len());
        &doi[..end]
    } else {
        doi
    }
}

pub(crate) fn doi_from_url(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://")?.1;
    let (host, path) = rest.split_once('/')?;
    let host = host.to_ascii_lowercase();
    let path = path.split(['#', '?']).next().unwrap_or(path);
    let decoded = percent_decode(path);
    let decoded = decoded.trim_end_matches('/');
    if matches!(host.as_str(), "doi.org" | "www.doi.org" | "dx.doi.org") {
        let doi = strip_route_suffix(decoded);
        if valid_doi_syntax(doi) {
            return Some(doi.to_string());
        }
    }
    if matches!(
        host.as_str(),
        "taylorfrancis.com" | "www.taylorfrancis.com"
    ) {
        if let Some(doi) = find_doi_in_path(decoded) {
            let doi = trim_taylor_slug(&doi);
            if valid_doi_syntax(doi) {
                return Some(doi.to_string());
            }
        }
    }
    find_doi_in_path(decoded)
}

pub(crate) fn is_doi_resolver_url(url: &str) -> bool {
    let Some(rest) = url.trim().split_once("://") else {
        return false;
    };
    let host = rest.1.split(['/', '?', '#']).next().unwrap_or("").to_ascii_lowercase();
    matches!(host.as_str(), "doi.org" | "www.doi.org" | "dx.doi.org")
}

pub(crate) fn check_one(doi: &str) -> Result<(), String> {
    if !valid_doi_syntax(doi) {
        return Err("invalid DOI syntax".to_string());
    }
    let url = format!("https://doi.org/api/handles/{}", encode_doi_path(doi));
    let headers = vec![
        ("Accept".to_string(), "application/json".to_string()),
        ("User-Agent".to_string(), "lemma-doi-check/1.0".to_string()),
    ];
    let mut last_error = String::new();
    for attempt in 0..3 {
        match http::request("GET", &url, &headers, None) {
            Ok(response) if response.status == 200 => {
                if let Some(parsed) = Json::parse(&response.body) {
                    if parsed.get("responseCode").and_then(Json::as_i64) == Some(1) {
                        return Ok(());
                    }
                }
                return Err("DOI API returned an invalid response".to_string());
            }
            Ok(response) if response.status == 404 => {
                return Err("DOI not found".to_string());
            }
            Ok(response) if response.status == 429 || response.status >= 500 => {
                last_error = format!("DOI API returned HTTP {}", response.status);
            }
            Ok(response) => {
                return Err(format!("DOI API returned HTTP {}", response.status));
            }
            Err(message) => {
                last_error = format!("DOI API request failed: {}", message);
            }
        }
        if attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(250 * (attempt + 1) as u64));
        }
    }
    Err(last_error)
}

fn check_many(dois: &[String]) -> HashMap<String, Result<(), String>> {
    let mut out = HashMap::new();
    if dois.is_empty() {
        return out;
    }
    let workers = 8usize.min(dois.len());
    let chunk_size = (dois.len() + workers - 1) / workers;
    let mut handles = Vec::new();
    for chunk in dois.chunks(chunk_size) {
        let chunk = chunk.to_vec();
        handles.push(thread::spawn(move || {
            chunk
                .into_iter()
                .map(|doi| {
                    let key = doi.to_ascii_lowercase();
                    (key, check_one(&doi))
                })
                .collect::<Vec<_>>()
        }));
    }
    for handle in handles {
        if let Ok(items) = handle.join() {
            for (key, result) in items {
                out.insert(key, result);
            }
        }
    }
    out
}

fn cache_ttl() -> u64 {
    env::var("LEMMA_DOI_CACHE_TTL")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(24 * 60 * 60)
}

fn offline_requested(flag: bool) -> bool {
    flag || cachefile::env_truthy("LEMMA_DOI_OFFLINE")
}

fn cacheable(result: &Result<(), String>) -> bool {
    match result {
        Ok(()) => true,
        Err(message) => message == "DOI not found",
    }
}

pub fn run(
    wikis: &[PathBuf],
    check_root: &Path,
    target: &Path,
    is_single_file: bool,
    offline_flag: bool,
) -> i32 {
    let mut occurrences: Vec<(String, usize, String)> = Vec::new();
    for wf in wikis {
        let rel = display_path(wf, check_root, target, is_single_file);
        let raw = read_text(wf);
        let ls = lines(&raw);
        for span in find_blocks(&raw, "ref") {
            let block = &ls[span.start_line..=span.end_line];
            let Some(links) = field_match(block, "links", false) else {
                continue;
            };
            let lno = span.start_line + links.line_idx + 1;
            for url in markdown_urls(&links.value) {
                if let Some(doi) = doi_from_url(&url) {
                    occurrences.push((rel.clone(), lno, doi));
                }
            }
        }
    }

    let mut unique: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (_, _, doi) in &occurrences {
        let key = doi.to_ascii_lowercase();
        if seen.insert(key) {
            unique.push(doi.clone());
        }
    }

    let ttl = cache_ttl();
    let cache_file = if ttl > 0 {
        Some(cachefile::default_path(target, "doi.tsv"))
    } else {
        None
    };
    let mut cache = cache_file
        .as_ref()
        .map(|path| cachefile::load(path, ttl))
        .unwrap_or_default();
    let offline = offline_requested(offline_flag);

    let mut results: HashMap<String, Result<(), String>> = HashMap::new();
    let mut to_check: Vec<String> = Vec::new();
    for doi in &unique {
        let key = doi.to_ascii_lowercase();
        if let Some(entry) = cache.get(&key) {
            results.insert(
                key,
                if entry.ok {
                    Ok(())
                } else {
                    Err(entry.message.clone())
                },
            );
        } else if offline {
            results.insert(key, Err("not in DOI cache (offline mode)".to_string()));
        } else {
            to_check.push(doi.clone());
        }
    }

    if !to_check.is_empty() {
        let checked = check_many(&to_check);
        let now = cachefile::now_secs();
        for (key, result) in checked {
            if cache_file.is_some() && cacheable(&result) {
                let (ok, message) = match &result {
                    Ok(()) => (true, String::new()),
                    Err(message) => (false, message.clone()),
                };
                cache.insert(
                    key.clone(),
                    Entry {
                        timestamp: now,
                        ok,
                        message,
                    },
                );
            }
            results.insert(key, result);
        }
    }
    if let Some(path) = cache_file.as_ref() {
        if !offline {
            cachefile::save(&path, &cache);
        }
    }

    let mut issues: Vec<(String, usize, String, String)> = Vec::new();
    for (rel, lno, doi) in occurrences {
        let key = doi.to_ascii_lowercase();
        if let Some(Err(message)) = results.get(&key) {
            issues.push((rel, lno, doi, message.clone()));
        }
    }

    println!("DOIs checked: {}", unique.len());
    println!("DOI issues: {}", issues.len());
    for (rel, lno, doi, message) in &issues {
        println!("  [doi]    {}:{} -> {} ({})", rel, lno, doi, message);
    }
    if issues.is_empty() {
        0
    } else {
        1
    }
}
