use crate::cachefile::{self, Entry};
use crate::doi;
use crate::http;
use crate::model::*;
use std::collections::{HashMap, HashSet};
use std::env;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

struct Occurrence {
    rel: String,
    line: usize,
    url: String,
}

struct Outcome {
    ok: bool,
    message: String,
    cacheable: bool,
    retry: bool,
    blocked: bool,
}

fn normalize_url(url: &str) -> String {
    let trimmed = url.trim();
    trimmed.split('#').next().unwrap_or(trimmed).to_string()
}

fn is_http_url(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://")
}

fn cache_ttl() -> u64 {
    env::var("LEMMA_URL_CACHE_TTL")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .or_else(|| {
            env::var("LEMMA_URLS_CACHE_TTL")
                .ok()
                .and_then(|value| value.trim().parse::<u64>().ok())
        })
        .unwrap_or(24 * 60 * 60)
}

fn status_message(status: u16) -> String {
    match status {
        400 => "HTTP 400 Bad Request".to_string(),
        401 => "HTTP 401 Unauthorized".to_string(),
        403 => "HTTP 403 Forbidden (blocked)".to_string(),
        404 => "HTTP 404 Not Found".to_string(),
        410 => "HTTP 410 Gone".to_string(),
        429 => "HTTP 429 Too Many Requests".to_string(),
        500 => "HTTP 500 Internal Server Error".to_string(),
        502 => "HTTP 502 Bad Gateway".to_string(),
        503 => "HTTP 503 Service Unavailable".to_string(),
        504 => "HTTP 504 Gateway Timeout".to_string(),
        _ => format!("HTTP {}", status),
    }
}

fn blocked_status(status: u16) -> bool {
    matches!(status, 401 | 403 | 406 | 429 | 451)
}

fn blocked_message(message: &str) -> bool {
    ["HTTP 401 ", "HTTP 403 ", "HTTP 406 ", "HTTP 429 ", "HTTP 451 "]
        .iter()
        .any(|prefix| message.starts_with(prefix))
}

fn check_url_once(url: &str) -> Outcome {
    if doi::is_doi_resolver_url(url) {
        if let Some(doi_value) = doi::doi_from_url(url) {
            return match doi::check_one(&doi_value) {
                Ok(()) => Outcome {
                    ok: true,
                    message: String::new(),
                    cacheable: true,
                    retry: false,
                    blocked: false,
                },
                Err(message) => {
                    let cacheable =
                        matches!(message.as_str(), "DOI not found" | "invalid DOI syntax");
                    Outcome {
                        ok: false,
                        message,
                        cacheable,
                        retry: false,
                        blocked: false,
                    }
                }
            };
        }
    }

    match http::probe(url) {
        Ok(probe) => {
            if (200..400).contains(&probe.status) {
                Outcome {
                    ok: true,
                    message: String::new(),
                    cacheable: true,
                    retry: false,
                    blocked: false,
                }
            } else if probe.status == 408
                || probe.status == 425
                || probe.status == 429
                || probe.status >= 500
            {
                Outcome {
                    ok: false,
                    message: status_message(probe.status),
                    cacheable: false,
                    retry: true,
                    blocked: blocked_status(probe.status),
                }
            } else {
                Outcome {
                    ok: false,
                    message: status_message(probe.status),
                    cacheable: true,
                    retry: false,
                    blocked: blocked_status(probe.status),
                }
            }
        }
        Err(message) => Outcome {
            ok: false,
            message: format!("request failed: {}", message),
            cacheable: false,
            retry: true,
            blocked: false,
        },
    }
}

fn check_url(url: &str) -> Outcome {
    let mut outcome = check_url_once(url);
    let mut attempt = 0usize;
    while outcome.retry && attempt < 2 {
        attempt += 1;
        thread::sleep(Duration::from_millis(250 * attempt as u64));
        outcome = check_url_once(url);
    }
    outcome.retry = false;
    outcome
}

fn check_many(urls: &[String]) -> HashMap<String, Outcome> {
    let mut out = HashMap::new();
    if urls.is_empty() {
        return out;
    }
    let workers = 12usize.min(urls.len());
    let chunk_size = (urls.len() + workers - 1) / workers;
    let mut handles = Vec::new();
    for chunk in urls.chunks(chunk_size) {
        let chunk = chunk.to_vec();
        handles.push(thread::spawn(move || {
            chunk
                .into_iter()
                .map(|url| {
                    let key = normalize_url(&url);
                    (key, check_url(&url))
                })
                .collect::<Vec<_>>()
        }));
    }
    for handle in handles {
        if let Ok(items) = handle.join() {
            for (key, outcome) in items {
                out.insert(key, outcome);
            }
        }
    }
    out
}

pub fn run(
    wikis: &[PathBuf],
    check_root: &Path,
    target: &Path,
    is_single_file: bool,
    offline_flag: bool,
) -> i32 {
    let mut occurrences: Vec<Occurrence> = Vec::new();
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
            for url in doi::markdown_urls(&links.value) {
                let url = url.trim().to_string();
                if !is_http_url(&url) {
                    continue;
                }
                occurrences.push(Occurrence {
                    rel: rel.clone(),
                    line: lno,
                    url,
                });
            }
        }
    }

    let mut unique: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for occurrence in &occurrences {
        let key = normalize_url(&occurrence.url);
        if seen.insert(key.clone()) {
            unique.push(key);
        }
    }

    let ttl = cache_ttl();
    let cache_file = if ttl > 0 {
        Some(cachefile::default_path(target, "urls.tsv"))
    } else {
        None
    };
    let mut cache = cache_file
        .as_ref()
        .map(|path| cachefile::load(path, ttl))
        .unwrap_or_default();
    let offline = offline_flag || cachefile::env_truthy("LEMMA_URL_OFFLINE");

    let mut results: HashMap<String, Outcome> = HashMap::new();
    let mut to_check: Vec<String> = Vec::new();
    for key in &unique {
        if let Some(entry) = cache.get(key) {
            results.insert(
                key.clone(),
                Outcome {
                    ok: entry.ok,
                    message: entry.message.clone(),
                    cacheable: true,
                    retry: false,
                    blocked: blocked_message(&entry.message),
                },
            );
        } else if offline {
            results.insert(
                key.clone(),
                Outcome {
                    ok: false,
                    message: "not in URL cache (offline mode)".to_string(),
                    cacheable: false,
                    retry: false,
                    blocked: false,
                },
            );
        } else {
            to_check.push(key.clone());
        }
    }

    if !to_check.is_empty() {
        let checked = check_many(&to_check);
        let now = cachefile::now_secs();
        for (key, outcome) in checked {
            if cache_file.is_some() && outcome.cacheable {
                cache.insert(
                    key.clone(),
                    Entry {
                        timestamp: now,
                        ok: outcome.ok,
                        message: outcome.message.clone(),
                    },
                );
            }
            results.insert(key, outcome);
        }
    }
    if let Some(path) = cache_file.as_ref() {
        if !offline {
            cachefile::save(path, &cache);
        }
    }

    let mut issues: Vec<(String, usize, String, String)> = Vec::new();
    let mut blocked: Vec<(String, usize, String, String)> = Vec::new();
    for occurrence in occurrences {
        let key = normalize_url(&occurrence.url);
        let failure = match results.get(&key) {
            Some(outcome) if outcome.ok => None,
            Some(outcome) => Some((outcome.message.clone(), outcome.blocked)),
            None => Some(("check did not complete".to_string(), false)),
        };
        let Some((message, is_blocked)) = failure else {
            continue;
        };
        if is_blocked {
            blocked.push((occurrence.rel, occurrence.line, occurrence.url, message));
        } else {
            issues.push((occurrence.rel, occurrence.line, occurrence.url, message));
        }
    }

    println!("URLs checked: {}", unique.len());
    println!("URL issues: {}", issues.len());
    for (rel, lno, url, message) in &issues {
        println!("  [url]    {}:{} -> {} ({})", rel, lno, url, message);
    }
    if !blocked.is_empty() {
        println!("Blocked URLs: {}", blocked.len());
        for (rel, lno, url, message) in &blocked {
            println!("  [url]    {}:{} -> {} ({})", rel, lno, url, message);
        }
    }
    if issues.is_empty() {
        0
    } else {
        1
    }
}
