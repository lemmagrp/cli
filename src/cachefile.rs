use crate::model::find_content_root;
use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Entry {
    pub timestamp: u64,
    pub ok: bool,
    pub message: String,
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

pub fn env_truthy(name: &str) -> bool {
    env::var(name)
        .map(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "yes" | "on"
            )
        })
        .unwrap_or(false)
}

pub fn default_path(target: &Path, filename: &str) -> PathBuf {
    if let Ok(cache_dir) = env::var("LEMMA_CACHE_DIR") {
        if !cache_dir.trim().is_empty() {
            return PathBuf::from(cache_dir).join(filename);
        }
    }
    if let Ok(home) = env::var("HOME") {
        if !home.trim().is_empty() {
            return PathBuf::from(home)
                .join(".lemma")
                .join("cache")
                .join(filename);
        }
    }
    if let Some(content_root) = find_content_root(target) {
        if let Some(root) = content_root.parent() {
            return root.join(".cache").join(filename);
        }
    }
    if target.is_dir() {
        target.join(".cache").join(filename)
    } else {
        target
            .parent()
            .unwrap_or(target)
            .join(".cache")
            .join(filename)
    }
}

pub fn load(path: &Path, ttl: u64) -> HashMap<String, Entry> {
    let mut out = HashMap::new();
    let Ok(text) = fs::read_to_string(path) else {
        return out;
    };
    let now = now_secs();
    for line in text.lines() {
        let parts: Vec<&str> = line.splitn(4, '\t').collect();
        if parts.len() < 4 {
            continue;
        }
        let Ok(timestamp) = parts[0].parse::<u64>() else {
            continue;
        };
        if now.saturating_sub(timestamp) > ttl {
            continue;
        }
        out.insert(
            parts[1].to_string(),
            Entry {
                timestamp,
                ok: parts[2] == "1",
                message: parts[3].to_string(),
            },
        );
    }
    out
}

pub fn save(path: &Path, cache: &HashMap<String, Entry>) {
    if let Some(parent) = path.parent() {
        if fs::create_dir_all(parent).is_err() {
            return;
        }
    }
    let mut entries: Vec<_> = cache.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    let mut text = String::new();
    for (key, entry) in entries {
        let message = entry.message.replace(['\t', '\n', '\r'], " ");
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\n",
            entry.timestamp,
            key,
            if entry.ok { "1" } else { "0" },
            message
        ));
    }
    let _ = fs::write(path, text);
}
