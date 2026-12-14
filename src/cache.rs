use std::env;

use crate::http;
use crate::json::{self, Json};

const DEFAULT_API: &str = "https://api.cloudflare.com/client/v4";

fn env_value(names: &[&str]) -> Option<String> {
    for name in names {
        if let Ok(value) = env::var(name) {
            let value = value.trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn api_base() -> String {
    env_value(&["CLOUDFLARE_API_URL", "CF_API_URL"])
        .unwrap_or_else(|| DEFAULT_API.to_string())
        .trim_end_matches('/')
        .to_string()
}

fn auth_headers() -> Result<Vec<(String, String)>, String> {
    if let Some(token) = env_value(&["CLOUDFLARE_API_TOKEN", "CF_API_TOKEN"]) {
        return Ok(vec![(
            "Authorization".to_string(),
            format!("Bearer {}", token),
        )]);
    }
    if let Some(email) = env_value(&["CLOUDFLARE_EMAIL", "CF_EMAIL"]) {
        if let Some(key) = env_value(&["CLOUDFLARE_API_KEY", "CF_API_KEY"]) {
            return Ok(vec![
                ("X-Auth-Email".to_string(), email),
                ("X-Auth-Key".to_string(), key),
            ]);
        }
    }
    Err(
        "CLOUDFLARE_API_TOKEN not set (or set CLOUDFLARE_EMAIL and CLOUDFLARE_API_KEY)."
            .to_string(),
    )
}

pub fn purge(domain: &str, zone: Option<&str>, mode: &str, urls: &[String]) -> i32 {
    if domain.trim().is_empty() {
        eprintln!("error: missing domain");
        return 2;
    }

    let files_only = match mode {
        "everything" => false,
        "urls" => true,
        other => {
            eprintln!("error: unknown purge mode '{}'", other);
            return 2;
        }
    };
    if files_only && urls.is_empty() {
        eprintln!("error: no URLs to purge");
        return 2;
    }

    let api = api_base();
    let headers = match auth_headers() {
        Ok(headers) => headers,
        Err(message) => {
            eprintln!("error: {}", message);
            return 1;
        }
    };

    let zone_id = match zone {
        Some(value) if !value.trim().is_empty() && value != "-" => value.trim().to_string(),
        _ => match resolve_zone(&api, domain, &headers) {
            Ok(id) => id,
            Err(message) => {
                eprintln!("error: {}", message);
                return 1;
            }
        },
    };

    let body = if files_only {
        files_body(urls)
    } else {
        "{\"purge_everything\":true}".to_string()
    };
    let url = format!("{}/zones/{}/purge_cache", api, zone_id);

    let mut post_headers = headers;
    post_headers.push(("Content-Type".to_string(), "application/json".to_string()));

    let response = match http::request("POST", &url, &post_headers, Some(&body)) {
        Ok(response) => response,
        Err(message) => {
            eprintln!("error: {}", message);
            return 1;
        }
    };

    let parsed = match Json::parse(&response.body) {
        Some(value) => value,
        None => {
            eprintln!(
                "error: unexpected Cloudflare response (HTTP {}): {}",
                response.status,
                snippet(&response.body)
            );
            return 1;
        }
    };

    if parsed.get("success").and_then(Json::as_bool) != Some(true) {
        let detail = api_error(&parsed, &response.body);
        eprintln!("error: Cloudflare rejected the cache purge: {}", detail);
        return 1;
    }

    if files_only {
        println!(
            "done: purged {} URL(s) from the Cloudflare cache for {} (zone {}).",
            urls.len(),
            domain,
            zone_id
        );
    } else {
        println!(
            "done: purged the Cloudflare cache for {} (zone {}).",
            domain, zone_id
        );
    }
    0
}

fn resolve_zone(
    api: &str,
    domain: &str,
    headers: &[(String, String)],
) -> Result<String, String> {
    let url = format!(
        "{}/zones?name={}&status=active&per_page=50",
        api,
        percent_encode(domain)
    );
    let response = http::request("GET", &url, headers, None)?;
    let parsed = Json::parse(&response.body).ok_or_else(|| {
        format!(
            "unexpected Cloudflare response (HTTP {}): {}",
            response.status,
            snippet(&response.body)
        )
    })?;

    if parsed.get("success").and_then(Json::as_bool) != Some(true) {
        return Err(format!(
            "could not list Cloudflare zones: {}",
            api_error(&parsed, &response.body)
        ));
    }

    let result = parsed
        .get("result")
        .and_then(Json::as_array)
        .unwrap_or(&[]);
    for zone in result {
        let name_matches = zone
            .get("name")
            .and_then(Json::as_str)
            .map(|name| name.trim_end_matches('.').eq_ignore_ascii_case(domain.trim_end_matches('.')))
            .unwrap_or(false);
        if !name_matches {
            continue;
        }
        if let Some(id) = zone.get("id").and_then(Json::as_str) {
            return Ok(id.to_string());
        }
    }

    Err(format!(
        "no active Cloudflare zone found for '{}' (set CLOUDFLARE_ZONE_ID to skip the lookup).",
        domain
    ))
}

fn files_body(urls: &[String]) -> String {
    let items: Vec<String> = urls
        .iter()
        .map(|url| format!("\"{}\"", json::escape(url)))
        .collect();
    format!("{{\"files\":[{}]}}", items.join(","))
}

fn api_error(parsed: &Json, raw: &str) -> String {
    let mut messages = Vec::new();
    if let Some(errors) = parsed.get("errors").and_then(Json::as_array) {
        for error in errors {
            let message = error
                .get("message")
                .and_then(Json::as_str)
                .unwrap_or("")
                .trim();
            if message.is_empty() {
                continue;
            }
            match error.get("code").and_then(Json::as_i64) {
                Some(code) => messages.push(format!("{} (code {})", message, code)),
                None => messages.push(message.to_string()),
            }
        }
    }
    if messages.is_empty() {
        let fallback = raw.trim();
        if fallback.is_empty() {
            "unknown error".to_string()
        } else {
            snippet(fallback)
        }
    } else {
        messages.join("; ")
    }
}

fn snippet(text: &str) -> String {
    let trimmed = text.trim();
    let mut out = String::new();
    for (idx, ch) in trimmed.chars().enumerate() {
        if idx >= 300 {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

fn percent_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        let unreserved = byte.is_ascii_alphanumeric()
            || matches!(byte, b'-' | b'_' | b'.' | b'~');
        if unreserved {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{:02X}", byte));
        }
    }
    out
}
