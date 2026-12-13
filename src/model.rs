use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

pub fn read_text(path: &Path) -> String {
    fs::read(path)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

pub fn write_text(path: &Path, text: &str) -> bool {
    fs::write(path, text).is_ok()
}

pub fn canonical(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

pub fn ancestors_inclusive(path: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut cur = Some(path.to_path_buf());
    while let Some(p) = cur {
        out.push(p.clone());
        cur = p.parent().map(|x| x.to_path_buf());
        if p.parent().is_none() {
            break;
        }
    }
    out
}

pub fn find_content_root(target: &Path) -> Option<PathBuf> {
    let cur = if target.is_dir() {
        target.to_path_buf()
    } else {
        target.parent()?.to_path_buf()
    };
    let direct = cur.join("content");
    if direct.is_dir() {
        return Some(canonical(&direct));
    }
    for anc in ancestors_inclusive(&cur) {
        if anc.file_name().map(|n| n == "content").unwrap_or(false) {
            return Some(anc);
        }
    }
    None
}

pub fn find_defs_root(target: &Path) -> Option<PathBuf> {
    let cur = if target.is_dir() {
        target.to_path_buf()
    } else {
        target.parent()?.to_path_buf()
    };
    let direct = cur.join("content").join("defs");
    if direct.is_dir() {
        return Some(canonical(&direct));
    }
    let local = cur.join("defs");
    if local.is_dir() {
        return Some(canonical(&local));
    }
    for anc in ancestors_inclusive(&cur) {
        if anc.file_name().map(|n| n == "defs").unwrap_or(false) {
            return Some(anc);
        }
    }
    None
}

pub fn find_catalog_root(target: &Path) -> PathBuf {
    find_defs_root(target)
        .or_else(|| find_content_root(target))
        .unwrap_or_else(|| {
            if target.is_dir() {
                target.to_path_buf()
            } else {
                target.parent().unwrap_or(target).to_path_buf()
            }
        })
}

pub fn walk_wikis(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn rec(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = rd.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                rec(&path, out);
            } else if path.extension().map(|e| e == "wiki").unwrap_or(false) {
                out.push(path);
            }
        }
    }
    if root.is_file() {
        if root.extension().map(|e| e == "wiki").unwrap_or(false) {
            out.push(root.to_path_buf());
        }
    } else {
        rec(root, &mut out);
        out.sort();
    }
    out
}

pub fn target_wikis(target: &Path, is_single_file: bool) -> Vec<PathBuf> {
    if is_single_file {
        if target.extension().map(|e| e == "wiki").unwrap_or(false) {
            vec![target.to_path_buf()]
        } else {
            Vec::new()
        }
    } else {
        walk_wikis(target)
    }
}

pub fn display_path(path: &Path, check_root: &Path, target: &Path, is_single_file: bool) -> String {
    if is_single_file && path == target {
        return path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
    }
    path.strip_prefix(check_root)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_string_lossy().into_owned())
}

pub fn is_skipped_doc(path: &Path, is_single_file: bool) -> bool {
    if is_single_file {
        return false;
    }
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name == "index.wiki" || name.contains("readme")
}

fn base_char(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'Á' | 'À' | 'Â' | 'Ã' | 'Ä' | 'Å' | 'Ā' | 'Ă' | 'Ą' => 'A',
        'ç' | 'ć' | 'č' => 'c',
        'Ç' | 'Ć' | 'Č' => 'C',
        'ď' | 'đ' => 'd',
        'Ď' | 'Đ' => 'D',
        'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'É' | 'È' | 'Ê' | 'Ë' | 'Ē' | 'Ė' | 'Ę' | 'Ě' => 'E',
        'ğ' | 'ģ' => 'g',
        'Ğ' | 'Ģ' => 'G',
        'í' | 'ì' | 'î' | 'ï' | 'ī' | 'į' => 'i',
        'Í' | 'Ì' | 'Î' | 'Ï' | 'Ī' | 'Į' => 'I',
        'ł' | 'ĺ' | 'ľ' => 'l',
        'Ł' | 'Ĺ' | 'Ľ' => 'L',
        'ñ' | 'ń' | 'ň' => 'n',
        'Ñ' | 'Ń' | 'Ň' => 'N',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ō' | 'ő' => 'o',
        'Ó' | 'Ò' | 'Ô' | 'Õ' | 'Ö' | 'Ō' | 'Ő' => 'O',
        'ř' => 'r',
        'Ř' => 'R',
        'ś' | 'š' | 'ş' => 's',
        'Ś' | 'Š' | 'Ş' => 'S',
        'ť' | 'ţ' => 't',
        'Ť' | 'Ţ' => 'T',
        'ú' | 'ù' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' => 'u',
        'Ú' | 'Ù' | 'Û' | 'Ü' | 'Ū' | 'Ů' | 'Ű' => 'U',
        'ŵ' => 'w',
        'Ŵ' => 'W',
        'ý' | 'ÿ' => 'y',
        'Ý' | 'Ÿ' => 'Y',
        'ź' | 'ż' | 'ž' => 'z',
        'Ź' | 'Ż' | 'Ž' => 'Z',
        'œ' => 'o',
        'Œ' => 'O',
        _ => c,
    }
}

pub fn strip_accents(s: &str) -> String {
    s.chars()
        .filter_map(|c| {
            let u = c as u32;
            if (0x0300..=0x036f).contains(&u) {
                None
            } else {
                Some(base_char(c))
            }
        })
        .collect()
}

pub fn clean_num_prefix(name: &str) -> String {
    let bytes = name.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i < bytes.len() && bytes[i] == b'.' {
        name[i + 1..].to_string()
    } else {
        name.to_string()
    }
}

pub fn norm_ctx(ctx: &str) -> String {
    let s = strip_accents(ctx.trim());
    s.split('/')
        .map(|part| part.trim().split_whitespace().collect::<Vec<_>>().join("-"))
        .collect::<Vec<_>>()
        .join("/")
}

pub fn norm_slug(term: &str) -> String {
    let s = strip_accents(term.trim());
    let mut out = String::with_capacity(s.len());
    let mut prev_dash = false;
    for c in s.chars() {
        if matches!(c, '(' | ')' | ',' | '`' | '\'') {
            continue;
        }
        if c.is_whitespace() || c == '-' {
            if !prev_dash {
                out.push('-');
                prev_dash = true;
            }
        } else {
            out.push(c);
            prev_dash = false;
        }
    }
    out.trim_matches('-').to_string()
}

pub fn clean_label(name: &str) -> String {
    clean_num_prefix(name.trim())
        .replace('-', " ")
        .replace('_', " ")
        .trim()
        .to_string()
}

pub fn expected_ctx_for_file(wf: &Path, defs_root: Option<&Path>) -> Option<String> {
    let root = defs_root?;
    let rel = wf.strip_prefix(root).ok()?;
    let name = wf
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if name == "index.wiki" || name.contains("readme") {
        return None;
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(parent) = rel.parent() {
        for part in parent.components() {
            let s = part.as_os_str().to_string_lossy();
            if !s.is_empty() && s != "." {
                parts.push(clean_num_prefix(&s));
            }
        }
    }
    let stem = wf
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    parts.push(clean_num_prefix(&stem));
    let joined = parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("/");
    Some(norm_ctx(&joined))
}

pub fn expected_index_root(
    sub: &Path,
    content_root: Option<&Path>,
    defs_root: Option<&Path>,
    check_root: &Path,
) -> String {
    if let Some(root) = content_root {
        if sub == root || sub.starts_with(root) {
            let rel = sub.strip_prefix(root).unwrap_or(Path::new(""));
            let rel = rel.to_string_lossy();
            return if rel.is_empty() || rel == "." {
                "/".to_string()
            } else {
                format!("/{}", rel)
            };
        }
    }
    if let Some(root) = defs_root {
        if sub == root || sub.starts_with(root) {
            let rel = sub.strip_prefix(root).unwrap_or(Path::new(""));
            let rel = rel.to_string_lossy();
            return if rel.is_empty() || rel == "." {
                "/defs".to_string()
            } else {
                format!("/defs/{}", rel)
            };
        }
    }
    let rel = sub.strip_prefix(check_root).unwrap_or(Path::new(""));
    let rel = rel.to_string_lossy();
    if rel.is_empty() || rel == "." {
        "/".to_string()
    } else {
        format!("/{}", rel)
    }
}

#[derive(Clone, Copy)]
pub struct Line<'a> {
    pub text: &'a str,
}

pub fn lines(text: &str) -> Vec<Line<'_>> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let mut end = i;
            if end > start && bytes[end - 1] == b'\r' {
                end -= 1;
            }
            out.push(Line {
                text: &text[start..end],
            });
            start = i + 1;
        }
        i += 1;
    }
    if start < text.len() {
        let mut end = text.len();
        if end > start && bytes[end - 1] == b'\r' {
            end -= 1;
        }
        out.push(Line {
            text: &text[start..end],
        });
    }
    out
}

pub fn line_no(text: &str, offset: usize) -> usize {
    text.as_bytes()[..offset.min(text.len())]
        .iter()
        .filter(|b| **b == b'\n')
        .count()
        + 1
}

#[derive(Clone, Debug)]
pub struct BlockSpan {
    pub start_line: usize,
    pub end_line: usize,
}

pub fn block_text<'a>(all: &[Line<'a>], span: &BlockSpan) -> String {
    let mut out = String::new();
    for (idx, line) in all
        .iter()
        .enumerate()
        .skip(span.start_line)
        .take(span.end_line - span.start_line + 1)
    {
        if idx > span.start_line {
            out.push('\n');
        }
        out.push_str(line.text);
    }
    out
}

pub fn is_braced_block(line: &str, name: &str) -> bool {
    let t = line.trim();
    let Some(rest) = t.strip_prefix("{{") else {
        return false;
    };
    let Some(end) = rest.find("}}") else {
        return false;
    };
    if !rest[end + 2..].trim().is_empty() {
        return false;
    }
    let inner = rest[..end].trim();
    let Some(block) = inner.strip_prefix("block.") else {
        return false;
    };
    let first = block.split(char::is_whitespace).next().unwrap_or(block);
    block == name || (first == name && block.len() > first.len())
}

pub fn is_braced_end(line: &str) -> bool {
    is_braced_block(line, "end")
}

pub fn find_blocks(text: &str, name: &str) -> Vec<BlockSpan> {
    let all = lines(text);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < all.len() {
        if is_braced_block(all[i].text, name) {
            let mut j = i + 1;
            while j < all.len() {
                if is_braced_end(all[j].text) {
                    out.push(BlockSpan {
                        start_line: i,
                        end_line: j,
                    });
                    i = j;
                    break;
                }
                j += 1;
            }
        }
        i += 1;
    }
    out
}

pub fn find_globals_blocks(text: &str) -> Vec<BlockSpan> {
    find_blocks(text, "globals")
}

pub fn find_def_blocks(text: &str) -> Vec<BlockSpan> {
    find_blocks(text, "def")
}

pub struct MarkerLine<'a> {
    pub prefix_count: usize,
    pub rest: &'a str,
}

pub fn marker_line(line: &str) -> MarkerLine<'_> {
    let mut rest = line;
    let mut count = 0usize;
    loop {
        if let Some(after) = rest.strip_prefix("::") {
            count += 1;
            rest = after.trim_start();
        } else {
            break;
        }
    }
    MarkerLine {
        prefix_count: count,
        rest,
    }
}

pub fn is_marked_block(line: &str, name: &str) -> bool {
    let m = marker_line(line);
    m.prefix_count > 0 && is_braced_block(m.rest, name)
}

pub fn find_marked_blocks(text: &str, name: &str) -> Vec<BlockSpan> {
    let all = lines(text);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < all.len() {
        if is_marked_block(all[i].text, name) {
            let mut j = i + 1;
            while j < all.len() {
                let m = marker_line(all[j].text);
                if m.prefix_count > 0 && is_braced_end(m.rest) {
                    out.push(BlockSpan {
                        start_line: i,
                        end_line: j,
                    });
                    i = j;
                    break;
                }
                j += 1;
            }
        }
        i += 1;
    }
    out
}

pub fn find_optional_marked_blocks(text: &str, name: &str) -> Vec<BlockSpan> {
    let all = lines(text);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < all.len() {
        let m = marker_line(all[i].text);
        if is_braced_block(m.rest, name) {
            let mut j = i + 1;
            while j < all.len() {
                let m2 = marker_line(all[j].text);
                if is_braced_end(m2.rest) {
                    out.push(BlockSpan {
                        start_line: i,
                        end_line: j,
                    });
                    i = j;
                    break;
                }
                j += 1;
            }
        }
        i += 1;
    }
    out
}

pub struct BlockTag {
    pub prefix_count: usize,
    pub name: String,
}

fn parse_block_payload(rest: &str) -> Option<String> {
    let rest = rest.trim_start();
    let after = rest.strip_prefix("{{")?;
    let end = after.find("}}")?;
    if !after[end + 2..].trim().is_empty() {
        return None;
    }
    let inner = after[..end].trim();
    let rest = inner.strip_prefix("block.")?;
    let name = rest.split(char::is_whitespace).next().unwrap_or(rest);
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    Some(name.to_string())
}

pub fn parse_block_tag(line: &str, allow_list_marker: bool) -> Option<BlockTag> {
    let m = marker_line(line);
    let mut rest = m.rest;
    if allow_list_marker {
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        if i < bytes.len() && (bytes[i] == b'-' || bytes[i] == b'*') {
            i += 1;
        } else {
            while i < bytes.len() && bytes[i].is_ascii_digit() {
                i += 1;
            }
            if i > 0 && i < bytes.len() && bytes[i] == b'.' {
                i += 1;
            } else {
                i = 0;
            }
        }
        if i > 0 {
            rest = rest[i..].trim_start();
        }
    }
    let name = parse_block_payload(rest)?;
    Some(BlockTag {
        prefix_count: m.prefix_count,
        name,
    })
}

pub struct FieldMatch {
    pub value: String,
    pub line_idx: usize,
}

pub fn field_match(
    block_lines: &[Line<'_>],
    key: &str,
    allow_multi_prefix: bool,
) -> Option<FieldMatch> {
    for (idx, line) in block_lines.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count == 0 {
            continue;
        }
        if !allow_multi_prefix && m.prefix_count != 1 {
            continue;
        }
        let rest = m.rest;
        if let Some(after) = rest.strip_prefix(key) {
            if let Some(value) = after.strip_prefix(':') {
                let value = value.trim();
                if !value.is_empty() {
                    return Some(FieldMatch {
                        value: value.to_string(),
                        line_idx: idx,
                    });
                }
            }
        }
    }
    None
}

pub fn field_match_text(text: &str, key: &str, allow_multi_prefix: bool) -> Option<FieldMatch> {
    let ls = lines(text);
    field_match(&ls, key, allow_multi_prefix)
}

pub struct RootDirective {
    pub value_start: usize,
    pub value_end: usize,
    pub value: String,
    pub line: usize,
}

pub fn find_root_directives(text: &str, name: &str) -> Vec<RootDirective> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    while let Some(rel) = text[pos..].find("{{") {
        let start = pos + rel;
        let after = start + 2;
        let Some(rel_end) = text[after..].find("}}") else {
            break;
        };
        let end = after + rel_end;
        let inner = text[after..end].trim();
        if let Some(rest) = inner.strip_prefix(name) {
            if rest.starts_with(char::is_whitespace) {
                let rest = rest.trim_start();
                if let Some(after_root) = rest.strip_prefix("root=") {
                    let value_len = after_root
                        .find(|c: char| c.is_whitespace() || c == '}')
                        .unwrap_or(after_root.len());
                    let value = &after_root[..value_len];
                    if !value.is_empty() {
                        let inner_offset = text[after..end].find(inner).unwrap_or(0);
                        let root_offset = after + inner_offset + (inner.len() - rest.len()) + 5;
                        out.push(RootDirective {
                            value_start: root_offset,
                            value_end: root_offset + value.len(),
                            value: value.to_string(),
                            line: line_no(text, start),
                        });
                        pos = end + 2;
                        continue;
                    }
                }
            }
        }
        pos = end + 2;
    }
    out
}

pub fn replace_root_directives(text: &str, name: &str, new_root: &str) -> String {
    let dirs = find_root_directives(text, name);
    if dirs.is_empty() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    for d in dirs {
        out.push_str(&text[last..d.value_start]);
        out.push_str(new_root);
        last = d.value_end;
    }
    out.push_str(&text[last..]);
    out
}

pub fn remove_inline_directives(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut pos = 0usize;
    while let Some(rel) = line[pos..].find("{{") {
        let start = pos + rel;
        let after = start + 2;
        let Some(rel_end) = line[after..].find("}}") else {
            break;
        };
        let inner = &line[after..after + rel_end];
        if inner.contains('}') {
            out.push_str(&line[pos..after]);
            pos = after;
            continue;
        }
        out.push_str(&line[pos..start]);
        pos = after + rel_end + 2;
    }
    out.push_str(&line[pos..]);
    out
}

pub fn inline_code(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '`' && (i == 0 || chars[i - 1] != '`') {
            let mut j = i + 1;
            while j < chars.len() && chars[j] != '`' {
                j += 1;
            }
            if j < chars.len() && (j + 1 == chars.len() || chars[j + 1] != '`') {
                if j > i + 1 {
                    out.push(chars[i + 1..j].iter().collect());
                    i = j + 1;
                    continue;
                }
            }
        }
        i += 1;
    }
    out
}

pub fn standalone_inline_expr(line: &str) -> Option<String> {
    let m = marker_line(line);
    if m.prefix_count != 1 {
        return None;
    }
    let rest = m.rest;
    let after = rest.strip_prefix('`')?;
    let end = after.find('`')?;
    let content = &after[..end];
    if content.is_empty() || content.contains('\n') {
        return None;
    }
    let tail = after[end + 1..].trim();
    if tail == "." || tail.is_empty() {
        Some(content.to_string())
    } else {
        None
    }
}

pub fn remove_nested_code_blocks(text: &str) -> String {
    let ls = lines(text);
    let mut out: Vec<&str> = Vec::with_capacity(ls.len());
    let mut i = 0usize;
    while i < ls.len() {
        let m = marker_line(ls[i].text);
        if m.prefix_count > 0
            && (is_braced_block(m.rest, "code") || is_braced_block(m.rest, "diagram"))
        {
            let mut j = i + 1;
            while j < ls.len() {
                let m2 = marker_line(ls[j].text);
                if m2.prefix_count > 0 && is_braced_end(m2.rest) {
                    out.push("");
                    i = j + 1;
                    break;
                }
                j += 1;
            }
            if j >= ls.len() {
                out.push(ls[i].text);
                i += 1;
            }
        } else {
            out.push(ls[i].text);
            i += 1;
        }
    }
    out.join("\n")
}

pub fn split_top_level_clauses(expr: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut buf = String::new();
    let mut depth = 0i32;
    for ch in expr.chars() {
        if ch == '(' || ch == '[' || ch == '{' {
            depth += 1;
            buf.push(ch);
        } else if ch == ')' || ch == ']' || ch == '}' {
            depth = (depth - 1).max(0);
            buf.push(ch);
        } else if (ch == ',' || ch == ';') && depth == 0 {
            let clause = buf.trim();
            if !clause.is_empty() {
                parts.push(clause.to_string());
            }
            buf.clear();
        } else {
            buf.push(ch);
        }
    }
    let tail = buf.trim();
    if !tail.is_empty() {
        parts.push(tail.to_string());
    }
    parts
}

fn has_word(s: &str, word: &str) -> bool {
    let bytes = s.as_bytes();
    let wb = word.as_bytes();
    if wb.is_empty() {
        return false;
    }
    let mut i = 0usize;
    while i + wb.len() <= bytes.len() {
        if &bytes[i..i + wb.len()] == wb {
            let before_ok =
                i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
            let after_ok = i + wb.len() == bytes.len()
                || !(bytes[i + wb.len()].is_ascii_alphanumeric() || bytes[i + wb.len()] == b'_');
            if before_ok && after_ok {
                return true;
            }
        }
        i += 1;
    }
    false
}

pub fn has_prop_diagram_pattern(s: &str) -> bool {
    if s.contains("<<") && (s.contains("==") || has_word(s, "is")) {
        if s.contains('(') && s.contains(')') {
            return true;
        }
    }
    if let Some(pos) = s.find("|->") {
        let before = s[..pos].trim_end();
        let after = s[pos + 3..].trim_start();
        if !before.is_empty()
            && before
                .chars()
                .last()
                .map(|c| c.is_ascii_alphanumeric() || c == '_' || c == ']' || c == '[')
                .unwrap_or(false)
            && !after.is_empty()
        {
            return true;
        }
    }
    for word in [
        "prod",
        "coprod",
        "pair",
        "copair",
        "ncurry",
        "nuncurry",
        "curry",
        "uncurry",
        "flatten",
        "unflatten",
        "coflatten",
        "uncoflatten",
        "quot_mor",
        "eval_path",
    ] {
        let mut start = 0usize;
        while let Some(rel) = s[start..].find(word) {
            let pos = start + rel;
            let before_ok = pos == 0
                || !(s.as_bytes()[pos - 1].is_ascii_alphanumeric()
                    || s.as_bytes()[pos - 1] == b'_');
            let after = pos + word.len();
            let after_ok = after == s.len()
                || !(s.as_bytes()[after].is_ascii_alphanumeric() || s.as_bytes()[after] == b'_');
            if before_ok && after_ok {
                if let Some(rest) = s[after..].trim_start().strip_prefix('[') {
                    if let Some(end) = rest.find(']') {
                        let tail = rest[end + 1..].trim_start();
                        if tail.starts_with("<<")
                            || tail.starts_with("==")
                            || tail.starts_with("is ")
                            || tail == "is"
                        {
                            return true;
                        }
                    }
                }
            }
            start = pos + word.len();
        }
    }
    false
}

pub fn unique_sorted(values: &HashSet<String>) -> Vec<String> {
    let mut v: Vec<String> = values.iter().cloned().collect();
    v.sort();
    v
}
