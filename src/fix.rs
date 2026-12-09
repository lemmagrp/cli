use crate::model::*;
use std::fs;
use std::path::{Path, PathBuf};

fn list_dirs(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn rec(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(rd) = fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            let path = entry.path();
            if path.is_dir() {
                out.push(path.clone());
                rec(&path, out);
            }
        }
    }
    out.push(root.to_path_buf());
    rec(root, &mut out);
    out.sort();
    out
}

fn has_directory_content(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else {
        return false;
    };
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() {
            return true;
        }
        if path.is_file()
            && path.extension().map(|e| e == "wiki").unwrap_or(false)
            && path.file_name().map(|n| n != "index.wiki").unwrap_or(true)
        {
            return true;
        }
    }
    false
}

fn leading_number_prefix(name: &str) -> Option<String> {
    let bytes = name.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i < bytes.len() && bytes[i] == b'.' {
        Some(name[..i].to_string())
    } else {
        None
    }
}

fn replace_line_spans<F>(text: &str, spans: &[BlockSpan], mut f: F) -> String
where
    F: FnMut(&[Line<'_>]) -> String,
{
    let ls = lines(text);
    let mut out: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut s = 0usize;
    while i < ls.len() {
        if s < spans.len() && spans[s].start_line == i {
            let block = &ls[spans[s].start_line..=spans[s].end_line];
            out.push(f(block));
            i = spans[s].end_line + 1;
            s += 1;
        } else {
            out.push(ls[i].text.to_string());
            i += 1;
        }
    }
    let mut result = out.join("\n");
    if text.ends_with('\n') {
        result.push('\n');
    }
    result
}

fn replace_field_value(line: &str, key: &str, value: &str) -> String {
    let m = marker_line(line);
    let rest = m.rest;
    let Some(after) = rest.strip_prefix(key) else {
        return line.to_string();
    };
    let Some(after_colon) = after.strip_prefix(':') else {
        return line.to_string();
    };
    let value_start = line.len() - after_colon.len();
    let trimmed = after_colon.trim_start();
    let lead = after_colon.len() - trimmed.len();
    let start = value_start + lead;
    let end = start + trimmed.find(char::is_whitespace).unwrap_or(trimmed.len());
    format!("{}{}{}", &line[..start], value, &line[end..])
}

fn set_globals_weight_000(block: &[Line<'_>]) -> String {
    let mut out: Vec<String> = block.iter().map(|l| l.text.to_string()).collect();
    let mut found = false;
    for line in out.iter_mut() {
        let m = marker_line(line);
        if m.prefix_count == 1 && m.rest.starts_with("weight:") {
            *line = replace_field_value(line, "weight", "000");
            found = true;
            break;
        }
    }
    if !found && out.len() >= 2 {
        out.insert(out.len() - 1, ":: weight: 000".to_string());
    }
    out.join("\n")
}

fn set_globals_weight_existing(block: &[Line<'_>], expected: &str) -> String {
    let mut out: Vec<String> = block.iter().map(|l| l.text.to_string()).collect();
    for line in out.iter_mut() {
        let m = marker_line(line);
        if m.prefix_count == 1 && m.rest.starts_with("weight:") {
            *line = replace_field_value(line, "weight", expected);
            break;
        }
    }
    out.join("\n")
}

pub fn fix_index(target: &Path) -> i32 {
    let target = canonical(target);
    let is_single_file = target.is_file();
    let base_dir = if is_single_file {
        target.parent().unwrap_or(&target).to_path_buf()
    } else {
        target.clone()
    };
    let content_root = find_content_root(&target);
    let defs_root = find_defs_root(&target);

    let dirs_to_fix: Vec<PathBuf> = if is_single_file {
        if target
            .file_name()
            .map(|n| n == "index.wiki")
            .unwrap_or(false)
        {
            vec![target.parent().unwrap_or(&target).to_path_buf()]
        } else {
            Vec::new()
        }
    } else {
        list_dirs(&base_dir)
    };

    let mut created_count = 0usize;
    let mut updated_count = 0usize;

    for sub in dirs_to_fix {
        if !has_directory_content(&sub) {
            continue;
        }
        let idx_path = sub.join("index.wiki");
        let exp_root = expected_index_root(
            &sub,
            content_root.as_deref(),
            defs_root.as_deref(),
            &base_dir,
        );
        let name = sub
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let topic = {
            let c = clean_label(&name);
            if c.is_empty() {
                name
            } else {
                c
            }
        };

        if !idx_path.exists() {
            let content = format!(
                "{{{{ block.globals }}}}\n:: title: home\n:: weight: 000\n:: template: defs\n{{{{ block.end }}}}\n\n\nAqui você encontra definições ligadas a _{}_.\n\n# índice\n\n- __total:__ `{{{{ count.block.def root={} }}}}`\n\n{{{{ list.block.def root={} }}}}\n",
                topic, exp_root, exp_root
            );
            if write_text(&idx_path, &content) {
                created_count += 1;
            }
            continue;
        }

        let raw = read_text(&idx_path);
        let mut updated = replace_root_directives(&raw, "count.block.def", &exp_root);
        updated = replace_root_directives(&updated, "list.block.def", &exp_root);

        if find_globals_blocks(&updated).is_empty() {
            let header = "{{ block.globals }}\n:: title: home\n:: weight: 000\n:: template: defs\n{{ block.end }}\n\n\n";
            updated = format!("{}{}", header, updated.trim_start_matches('\n'));
        }

        let spans = find_globals_blocks(&updated);
        if !spans.is_empty() {
            updated = replace_line_spans(&updated, &spans, set_globals_weight_000);
        }

        if updated != raw && write_text(&idx_path, &updated) {
            updated_count += 1;
        }
    }

    println!(
        "Index fix: created {} index.wiki file(s), updated {} index.wiki file(s).",
        created_count, updated_count
    );
    0
}

fn fix_def_context(block: &[Line<'_>], exp_ctx: &str) -> (String, usize) {
    let mut lines_out: Vec<String> = block.iter().map(|l| l.text.to_string()).collect();
    let mut fixes = 0usize;
    let mut found = false;
    for line in lines_out.iter_mut() {
        let m = marker_line(line);
        if m.prefix_count == 1 && m.rest.starts_with("__context__:") {
            found = true;
            if norm_ctx(
                &field_match_text(line, "__context__", false)
                    .map(|f| f.value)
                    .unwrap_or_default(),
            ) != exp_ctx
            {
                *line = replace_field_value(line, "__context__", exp_ctx);
                fixes += 1;
            }
        }
    }
    if !found {
        if lines_out.is_empty() {
            lines_out.push("{{ block.def }}".to_string());
        }
        lines_out.insert(1, format!(":: __context__: {}", exp_ctx));
        fixes += 1;
    }
    for line in lines_out.iter_mut() {
        let m = marker_line(line);
        if m.prefix_count >= 2 && m.rest.starts_with("__context__:") {
            let current = m
                .rest
                .strip_prefix("__context__:")
                .map(|s| s.trim())
                .unwrap_or("");
            if norm_ctx(current) != exp_ctx {
                *line = replace_field_value(line, "__context__", exp_ctx);
                fixes += 1;
            }
        }
    }
    (lines_out.join("\n"), fixes)
}

pub fn fix_syntax(target: &Path) -> i32 {
    let target = canonical(target);
    let is_single_file = target.is_file();
    let wikis = target_wikis(&target, is_single_file);
    let defs_root = find_defs_root(&target);

    let mut modified_files = 0usize;
    let mut fixes_applied = 0usize;

    for wf in wikis {
        let raw = read_text(&wf);
        let mut out_lines: Vec<String> = Vec::new();
        let mut stack: Vec<(String, String)> = Vec::new();
        let mut fixes_here = 0usize;

        for line in raw.lines() {
            let line = line.trim_end().to_string();
            if let Some(tag) = parse_block_tag(&line, true) {
                let indent = ":: ".repeat(tag.prefix_count);
                if tag.name == "end" {
                    if let Some((_, open_indent)) = stack.pop() {
                        let fixed = format!("{}{{{{ block.end }}}}", open_indent);
                        if fixed != line {
                            fixes_here += 1;
                        }
                        out_lines.push(fixed);
                    } else {
                        fixes_here += 1;
                    }
                } else {
                    let fixed = format!("{}{{{{ block.{} }}}}", indent, tag.name);
                    if fixed != line {
                        fixes_here += 1;
                    }
                    stack.push((tag.name, indent));
                    out_lines.push(fixed);
                }
            } else {
                out_lines.push(line);
            }
        }
        while let Some((_, open_indent)) = stack.pop() {
            out_lines.push(format!("{}{{{{ block.end }}}}", open_indent));
            fixes_here += 1;
        }

        let mut updated = format!("{}\n", out_lines.join("\n"));

        let num_prefix = leading_number_prefix(
            wf.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
                .as_str(),
        );
        if wf.file_name().map(|n| n == "index.wiki").unwrap_or(false) {
            let spans = find_globals_blocks(&updated);
            if !spans.is_empty() {
                let before = updated.clone();
                updated = replace_line_spans(&updated, &spans, set_globals_weight_000);
                if updated != before {
                    fixes_here += 1;
                }
            }
        } else if let Some(expected) = num_prefix {
            let spans = find_globals_blocks(&updated);
            if !spans.is_empty() {
                let before = updated.clone();
                updated = replace_line_spans(&updated, &spans, |block| {
                    set_globals_weight_existing(block, &expected)
                });
                if updated != before {
                    fixes_here += 1;
                }
            }
        }

        let exp_ctx = expected_ctx_for_file(&wf, defs_root.as_deref());
        if let Some(exp_ctx) = exp_ctx {
            let spans = find_def_blocks(&updated);
            if !spans.is_empty() {
                let mut total = 0usize;
                updated = replace_line_spans(&updated, &spans, |block| {
                    let (text, n) = fix_def_context(block, &exp_ctx);
                    total += n;
                    text
                });
                fixes_here += total;
            }
        }

        fixes_applied += fixes_here;
        if updated != raw {
            if write_text(&wf, &updated) {
                modified_files += 1;
            }
        }
    }

    println!(
        "Syntax fix: applied {} structural adjustment(s) across {} file(s).",
        fixes_applied, modified_files
    );
    0
}

fn protect_nested_blocks(block_lines: &[Line<'_>]) -> (Vec<String>, Vec<String>) {
    let mut out = Vec::new();
    let mut protected = Vec::new();
    let mut i = 0usize;
    while i < block_lines.len() {
        let m = marker_line(block_lines[i].text);
        if m.prefix_count > 0
            && (is_braced_block(m.rest, "code") || is_braced_block(m.rest, "diagram"))
        {
            let mut j = i + 1;
            while j < block_lines.len() {
                let m2 = marker_line(block_lines[j].text);
                if m2.prefix_count > 0 && is_braced_end(m2.rest) {
                    let text = block_lines[i..=j]
                        .iter()
                        .map(|l| l.text)
                        .collect::<Vec<_>>()
                        .join("\n");
                    protected.push(text);
                    out.push(format!("__LEMMA_PROT_{}__", protected.len() - 1));
                    i = j + 1;
                    break;
                }
                j += 1;
            }
            if j >= block_lines.len() {
                out.push(block_lines[i].text.to_string());
                i += 1;
            }
        } else {
            out.push(block_lines[i].text.to_string());
            i += 1;
        }
    }
    (out, protected)
}

pub fn fix_code(target: &Path, max_len: usize) -> i32 {
    let target = canonical(target);
    let is_single_file = target.is_file();
    let wikis = target_wikis(&target, is_single_file);

    let mut modified_files = 0usize;
    let mut extracted_count = 0usize;

    for wf in wikis {
        if !is_single_file && is_skipped_doc(&wf, is_single_file) {
            continue;
        }
        let raw = read_text(&wf);
        let mut changed = false;
        let mut extracted_here = 0usize;
        let spans = find_def_blocks(&raw);
        if spans.is_empty() {
            continue;
        }
        let updated = replace_line_spans(&raw, &spans, |block| {
            if block.len() < 2 {
                return block.iter().map(|l| l.text).collect::<Vec<_>>().join("\n");
            }
            let open = block[0].text.to_string();
            let close = block[block.len() - 1].text.to_string();
            let inner = &block[1..block.len() - 1];
            let (protected_lines, protected) = protect_nested_blocks(inner);
            let mut out_lines: Vec<String> = Vec::new();
            for line in protected_lines {
                if let Some(expr) = standalone_inline_expr(&line) {
                    if expr.chars().count() > max_len {
                        out_lines.push(":: {{ block.code }}".to_string());
                        out_lines.push(format!(":: {}", expr));
                        out_lines.push(":: {{ block.end }}".to_string());
                        extracted_here += 1;
                        changed = true;
                        continue;
                    }
                }
                out_lines.push(line);
            }
            let mut body = out_lines.join("\n");
            for (idx, p) in protected.iter().enumerate() {
                body = body.replace(&format!("__LEMMA_PROT_{}__", idx), p);
            }
            if body.is_empty() {
                format!("{}\n{}", open, close)
            } else {
                format!("{}\n{}\n{}", open, body, close)
            }
        });
        if changed && updated != raw {
            if write_text(&wf, &updated) {
                modified_files += 1;
                extracted_count += extracted_here;
            }
        }
    }

    if extracted_count > 0 {
        println!(
            "Deterministic code fix: converted {} standalone expression(s) > {} chars in {} file(s).",
            extracted_count, max_len, modified_files
        );
    }
    0
}

fn body_lines(block: &[Line<'_>]) -> Vec<String> {
    block.iter().map(|l| l.text.to_string()).collect()
}

fn shift_node_line(line: &str, dx: i64, dy: i64) -> String {
    let m = marker_line(line);
    let rest = m.rest;
    let Some(body) = rest.strip_prefix("node:") else {
        return line.to_string();
    };
    let parts: Vec<&str> = body.split(',').collect();
    if parts.len() < 3 {
        return line.to_string();
    }
    let x = parts[1].trim().parse::<i64>().ok();
    let y = parts[2].trim().parse::<i64>().ok();
    let (Some(x), Some(y)) = (x, y) else {
        return line.to_string();
    };
    let rebuilt_parts: Vec<String> = parts
        .iter()
        .enumerate()
        .map(|(idx, p)| {
            if idx == 1 {
                format!(" {}", x + dx)
            } else if idx == 2 {
                format!(" {}", y + dy)
            } else {
                p.to_string()
            }
        })
        .collect();
    let prefix = &line[..line.len() - rest.len()];
    format!("{}node:{}", prefix, rebuilt_parts.join(","))
}

fn has_field(block: &[Line<'_>], key: &str) -> bool {
    field_match(block, key, true).is_some()
}

pub fn fix_diagram(target: &Path) -> i32 {
    let target = canonical(target);
    let is_single_file = target.is_file();
    let wikis = target_wikis(&target, is_single_file);

    let mut fixed_blocks = 0usize;
    let mut modified_files = 0usize;

    for wf in wikis {
        if !is_single_file && is_skipped_doc(&wf, is_single_file) {
            continue;
        }
        let raw = read_text(&wf);
        let def_spans = find_def_blocks(&raw);
        if def_spans.is_empty() {
            continue;
        }
        let mut file_fixed = 0usize;
        let updated = replace_line_spans(&raw, &def_spans, |block| {
            let block_lines = body_lines(block);
            if block_lines.len() < 2 {
                return block_lines.join("\n");
            }
            let parent_ctx = field_match(block, "__context__", false)
                .map(|f| f.value)
                .unwrap_or_else(|| "geral".to_string());
            let parent_term = field_match(block, "term", false)
                .map(|f| f.value)
                .unwrap_or_else(|| "definicao".to_string());

            let def_text = block_lines.join("\n");
            let dspans = find_marked_blocks(&def_text, "diagram");
            if dspans.is_empty() {
                return def_text;
            }
            let dlines = lines(&def_text);
            let mut diag_idx = 0usize;
            let mut pieces: Vec<String> = Vec::new();
            let mut cursor = 0usize;
            for span in dspans {
                while cursor < span.start_line {
                    pieces.push(dlines[cursor].text.to_string());
                    cursor += 1;
                }
                diag_idx += 1;
                let open_line = dlines[span.start_line].text;
                let close_line = dlines[span.end_line].text;
                let m = marker_line(open_line);
                let prefix = &open_line[..open_line.len() - m.rest.len()];
                let body_slice = &dlines[span.start_line + 1..span.end_line];
                let mut body: Vec<String> = body_slice.iter().map(|l| l.text.to_string()).collect();

                let has_ctx = has_field(body_slice, "__context__");
                let has_id = has_field(body_slice, "__id__");
                let has_cap = has_field(body_slice, "caption");
                let mut header: Vec<String> = Vec::new();
                if !has_ctx {
                    header.push(format!("{}__context__: {}", prefix, parent_ctx));
                }
                if !has_id {
                    let suffix = if diag_idx > 1 {
                        format!("-{}", diag_idx)
                    } else {
                        String::new()
                    };
                    header.push(format!(
                        "{}__id__: diag-{}{}",
                        prefix,
                        norm_slug(&parent_term),
                        suffix
                    ));
                }
                let had_header = !header.is_empty();
                if had_header {
                    header.extend(body);
                    body = header;
                }

                let mut min_x = i64::MAX;
                let mut min_y = i64::MAX;
                for line in &body {
                    let m = marker_line(line);
                    if m.prefix_count == 0 {
                        continue;
                    }
                    let Some(rest) = m.rest.strip_prefix("node:") else {
                        continue;
                    };
                    let parts: Vec<&str> = rest.split(',').map(|p| p.trim()).collect();
                    if parts.len() >= 3 {
                        if let (Ok(x), Ok(y)) = (parts[1].parse::<i64>(), parts[2].parse::<i64>()) {
                            min_x = min_x.min(x);
                            min_y = min_y.min(y);
                        }
                    }
                }
                let (dx, dy) = if min_x == i64::MAX {
                    (0, 0)
                } else {
                    (
                        if min_x < 0 { -min_x } else { 0 },
                        if min_y < 0 { -min_y } else { 0 },
                    )
                };
                if dx != 0 || dy != 0 {
                    for line in body.iter_mut() {
                        let m = marker_line(line);
                        if m.prefix_count > 0 && m.rest.starts_with("node:") {
                            *line = shift_node_line(line, dx, dy);
                        }
                    }
                }

                let mut changed_here = had_header || dx != 0 || dy != 0;
                if !has_cap {
                    body.push(format!(
                        "{}caption: Diagrama associado a {}.",
                        prefix, parent_term
                    ));
                    changed_here = true;
                }
                if changed_here {
                    file_fixed += 1;
                }
                pieces.push(open_line.to_string());
                pieces.extend(body);
                pieces.push(close_line.to_string());
                cursor = span.end_line + 1;
            }
            while cursor < dlines.len() {
                pieces.push(dlines[cursor].text.to_string());
                cursor += 1;
            }
            pieces.join("\n")
        });
        if file_fixed > 0 && updated != raw {
            if write_text(&wf, &updated) {
                fixed_blocks += file_fixed;
                modified_files += 1;
            }
        }
    }

    if fixed_blocks > 0 {
        println!(
            "Auto-repaired metadata/coordinates in {} diagram block(s) across {} file(s).",
            fixed_blocks, modified_files
        );
    }
    0
}
