use crate::model::*;
use std::collections::{HashMap, HashSet};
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

fn def_key(block: &[Line<'_>]) -> Option<(String, String)> {
    let ctx = field_match(block, "__context__", false)?.value;
    let term = field_match(block, "term", false)?.value;
    Some((norm_ctx(&ctx), norm_slug(&term)))
}

fn is_field_line(rest: &str) -> bool {
    let bytes = rest.as_bytes();
    let mut i = 0usize;
    while i < bytes.len()
        && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'-')
    {
        i += 1;
    }
    if i == 0 {
        return false;
    }
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    i < bytes.len() && bytes[i] == b':'
}

fn list_marker_before_block(line: &str) -> Option<String> {
    let m = marker_line(line);
    let rest = m.rest;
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
            return None;
        }
    }
    let tail = rest[i..].trim_start();
    let after = tail.strip_prefix("{{")?;
    let end = after.find("}}")?;
    if !after[end + 2..].trim().is_empty() {
        return None;
    }
    let inner = after[..end].trim();
    inner
        .strip_prefix("block.")
        .map(|s| s.to_string())
        .filter(|s| {
            !s.is_empty()
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        })
}

fn parse_node(rest: &str) -> Option<(String, i64, i64, String)> {
    let body = rest.strip_prefix("node:")?;
    let parts: Vec<&str> = body.split(',').map(|p| p.trim()).collect();
    if parts.len() < 3 {
        return None;
    }
    if parts[0].is_empty()
        || !parts[0]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    {
        return None;
    }
    let x = parts[1].parse::<i64>().ok()?;
    let y = parts[2].parse::<i64>().ok()?;
    let tail = if parts.len() > 3 {
        parts[3..].join(", ")
    } else {
        String::new()
    };
    Some((parts[0].to_string(), x, y, tail))
}

fn parse_arrow(rest: &str) -> Option<(String, String, String)> {
    let body = rest.strip_prefix("arrow:")?;
    let parts: Vec<&str> = body.split(',').map(|p| p.trim()).collect();
    if parts.len() < 3 {
        return None;
    }
    for p in &parts[..3] {
        if p.is_empty()
            || !p
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return None;
        }
    }
    Some((
        parts[0].to_string(),
        parts[1].to_string(),
        parts[2].to_string(),
    ))
}

fn is_subscript_index_char(c: u8) -> bool {
    c.is_ascii_digit() || matches!(c, b'n' | b'i' | b'j' | b'k' | b'm')
}

fn mask_non_notation_spans(line: &str) -> String {
    let mut bytes = line.as_bytes().to_vec();
    let mut mask = |start: usize, end: usize| {
        for b in bytes.iter_mut().take(end).skip(start) {
            *b = b' ';
        }
    };
    let mut pos = 0usize;
    while let Some(rel) = line[pos..].find("{{page:") {
        let start = pos + rel;
        if let Some(end_rel) = line[start..].find("}}") {
            let end = start + end_rel + 2;
            mask(start, end);
            pos = end;
        } else {
            break;
        }
    }
    let mut pos = 0usize;
    while let Some(rel) = line[pos..].find("http") {
        let start = pos + rel;
        let mut end = start;
        while end < line.len() {
            let c = line.as_bytes()[end];
            if c.is_ascii_whitespace() || matches!(c, b')' | b']' | b'}' | b'"') {
                break;
            }
            end += 1;
        }
        mask(start, end);
        pos = end;
    }
    String::from_utf8(bytes).unwrap_or_else(|_| line.to_string())
}

fn subscript_tokens_in_line(line: &str) -> Vec<String> {
    let masked = mask_non_notation_spans(line);
    let bytes = masked.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if matches!(bytes[i], b'<' | b'>') {
            let mut j = i + 1;
            if j < bytes.len() && bytes[j] == b'=' {
                j += 1;
            }
            if j < bytes.len() && bytes[j] == b'_' {
                out.push(format!("relational subscript '{}'", &masked[i..=j]));
            }
        }
        if bytes[i] == b'_' && i > 0 && bytes[i - 1].is_ascii_alphanumeric() {
            let mut j = i + 1;
            let start = j;
            while j < bytes.len() && is_subscript_index_char(bytes[j]) {
                j += 1;
            }
            if j > start
                && j - start <= 2
                && (j == bytes.len()
                    || !(bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_'))
            {
                out.push(format!("family subscript '{}'", &masked[i - 1..j]));
            }
        }
        i += 1;
    }
    out
}

fn idea_has_connector(value: &str) -> bool {
    value.contains("tal que")
        || value.contains("tais que")
        || value.contains(" se ")
        || value.contains(" se:")
        || value.contains(" se,")
        || value.contains("cuj")
        || value.contains("para o qual")
        || value.contains("para os quais")
        || value.contains("para as quais")
}

fn field_line_index(block: &[Line<'_>], key: &str) -> Option<usize> {
    block.iter().position(|line| {
        let m = marker_line(line.text);
        m.prefix_count == 1
            && m.rest
                .strip_prefix(key)
                .map(|after| after.starts_with(':'))
                .unwrap_or(false)
    })
}

fn enumerated_items_after(block: &[Line<'_>], idea_idx: usize) -> usize {
    let mut end = block.len();
    for (idx, line) in block.iter().enumerate().skip(idea_idx + 1) {
        let m = marker_line(line.text);
        if m.prefix_count == 1 && is_field_line(m.rest) {
            end = idx;
            break;
        }
    }
    let mut count = 0usize;
    for line in block.iter().take(end).skip(idea_idx + 1) {
        let m = marker_line(line.text);
        if m.prefix_count != 1 {
            continue;
        }
        let rest = m.rest.trim_start();
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i > 0 && i < bytes.len() && bytes[i] == b'.' {
            count += 1;
        }
    }
    count
}

fn has_multi_existential(body: &str) -> bool {
    let trimmed = body.trim_start();
    if !(trimmed.starts_with("para tod") || trimmed.starts_with("existe")) {
        return false;
    }
    let Some(pos) = trimmed.find("existe") else {
        return false;
    };
    let tail = &trimmed[pos..];
    if tail.starts_with("existem ") {
        return tail.contains(" e ");
    }
    tail.contains(" um ") && (tail.contains(" e um ") || tail.contains(" e uma "))
}

fn containing_link(s: &str, pos: usize) -> Option<&str> {
    let open = s[..pos].rfind("{{")?;
    let inner = &s[open + 2..];
    let close = inner.find("}}")?;
    if open + 2 + close < pos {
        return None;
    }
    Some(&inner[..close])
}

const LINKED_TERMS: &[&str] = &[
    "família", "diferencial", "objeto", "morfismo", "componente", "subobjeto",
    "sequência", "tripla", "coleção", "categoria", "functor", "produto",
    "coproduto", "identidade", "composição", "núcleo", "imagem", "conúcleo",
    "coimagem", "relação", "conjunto", "classe", "estrutura", "operação",
    "elemento", "entidade", "número", "função", "aplicação", "domínio",
    "codomínio", "isomorfismo", "equivalência", "ordem", "subcoleção",
    "índice", "termo", "tupla", "par", "grafo", "diagrama", "propriedade",
    "tipo", "teoria",
];

// These nouns always denote a defined concept (a restriction or a reduct), so every
// occurrence must be linked, regardless of whether a formula follows it.
const ALWAYS_LINKED_REFS: &[&str] = &["restrição", "restrições", "reduto", "redutos"];

// Verbs are followed by their object, so they need a different heuristic than nouns.
const VERB_LINKED_TERMS: &[&str] = &["vincula", "vinculam"];

const ARTICLE_WORDS: &[&str] = &[
    "o", "a", "os", "as", "um", "uma", "uns", "umas", "do", "da", "dos",
    "das", "no", "na", "nos", "nas", "ao", "aos", "pelo", "pela", "pelos",
    "pelas", "num", "numa",
];

fn field_name(rest: &str) -> Option<&str> {
    let colon = rest.find(':')?;
    Some(&rest[..colon])
}

fn mask_markup(s: &str) -> String {
    let mut bytes = s.as_bytes().to_vec();
    let mut in_code = false;
    for i in 0..bytes.len() {
        if bytes[i] == b'`' {
            in_code = !in_code;
            bytes[i] = b' ';
        } else if in_code {
            bytes[i] = b' ';
        }
    }
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        if bytes[i] == b'{' && bytes[i + 1] == b'{' {
            let mut j = i + 2;
            while j + 1 < bytes.len() {
                if bytes[j] == b'}' && bytes[j + 1] == b'}' {
                    for b in &mut bytes[i..=j + 1] {
                        *b = b' ';
                    }
                    i = j + 2;
                    break;
                }
                j += 1;
            }
            if i < j {
                i = j;
            }
        } else {
            i += 1;
        }
    }
    String::from_utf8(bytes).unwrap_or_else(|_| s.to_string())
}

fn inside_emphasis(s: &str, pos: usize) -> bool {
    let before = &s[..pos];
    let Some(_open) = before.rfind('_') else {
        return false;
    };
    let after = &s[pos..];
    after.find('_').is_some()
}

fn term_link_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut active = "";
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count == 0 {
            continue;
        }
        if is_field_line(m.rest) {
            active = field_name(m.rest).unwrap_or("");
            if active != "idea" && active != "given" && active != "with" && active != "details" {
                continue;
            }
        } else if active != "idea" && active != "given" && active != "with" && active != "details" {
            continue;
        }

        let s = line.text;
        let masked = mask_markup(s);
        for term in LINKED_TERMS {
            let mut search = 0usize;
            while let Some(rel) = s[search..].find(term) {
                let pos = search + rel;
                search = pos + term.len();
                if pos > 0 {
                    let prev = s[..pos].chars().last().unwrap();
                    if prev.is_alphanumeric() || prev == '_' {
                        continue;
                    }
                }
                if pos + term.len() < s.len() {
                    let next = s[pos + term.len()..].chars().next().unwrap();
                    if next.is_alphanumeric() || next == '_' {
                        continue;
                    }
                }
                if containing_link(s, pos).is_some() || inside_emphasis(&masked, pos) {
                    continue;
                }
                let before = &s[..pos];
                let prev = before
                    .split(|c: char| !c.is_alphabetic())
                    .filter(|w| !w.is_empty())
                    .last()
                    .unwrap_or("")
                    .to_lowercase();
                if !ARTICLE_WORDS.contains(&prev.as_str()) {
                    continue;
                }
                let after = &s[pos + term.len()..];
                if let Some(tick) = after.find('`') {
                    if tick <= 80 {
                        out.push((
                            idx,
                            format!(
                                "unlinked term '{}' before a formula; link it to its definition",
                                term
                            ),
                        ));
                    }
                }
            }
        }

        for term in ALWAYS_LINKED_REFS {
            let mut search = 0usize;
            while let Some(rel) = s[search..].find(term) {
                let pos = search + rel;
                search = pos + term.len();
                if pos > 0 {
                    let prev = s[..pos].chars().last().unwrap();
                    if prev.is_alphanumeric() || prev == '_' {
                        continue;
                    }
                }
                if pos + term.len() < s.len() {
                    let next = s[pos + term.len()..].chars().next().unwrap();
                    if next.is_alphanumeric() || next == '_' {
                        continue;
                    }
                }
                if containing_link(s, pos).is_some() || inside_emphasis(&masked, pos) {
                    continue;
                }
                if masked.as_bytes().get(pos) == Some(&b' ')
                    && s.as_bytes().get(pos) != Some(&b' ')
                {
                    continue;
                }
                out.push((
                    idx,
                    format!(
                        "unlinked term '{}'; link it to its definition",
                        term
                    ),
                ));
            }
        }

        for term in VERB_LINKED_TERMS {
            let mut search = 0usize;
            while let Some(rel) = s[search..].find(term) {
                let pos = search + rel;
                search = pos + term.len();
                if pos > 0 {
                    let prev = s[..pos].chars().last().unwrap();
                    if prev.is_alphanumeric() || prev == '_' {
                        continue;
                    }
                }
                if pos + term.len() < s.len() {
                    let next = s[pos + term.len()..].chars().next().unwrap();
                    if next.is_alphanumeric() || next == '_' {
                        continue;
                    }
                }
                if containing_link(s, pos).is_some() || inside_emphasis(&masked, pos) {
                    continue;
                }
                let after = &s[pos + term.len()..];
                let rest = after.trim_start();
                let first_end = rest
                    .find(|c: char| !c.is_alphabetic())
                    .unwrap_or(rest.len());
                if first_end == 0 {
                    continue;
                }
                let first = rest[..first_end].to_lowercase();
                if !ARTICLE_WORDS.contains(&first.as_str()) {
                    continue;
                }
                let tail = &rest[first_end..];
                let has_object = tail.find("{{def:").map(|p| p <= 80).unwrap_or(false)
                    || tail.find('`').map(|p| p <= 80).unwrap_or(false);
                if has_object {
                    out.push((
                        idx,
                        format!(
                            "unlinked term '{}' used transitively; link it to its definition",
                            term
                        ),
                    ));
                }
            }
        }
    }
    out
}

fn uniqueness_up_to_issue(s: &str) -> Option<String> {
    let has_relation_phrase = s.contains("a menos de");
    if !has_relation_phrase {
        return None;
    }
    let mut has_uniqueness_word = false;
    for word in ["único", "única", "únicos", "únicas"] {
        let mut search = 0usize;
        while let Some(rel) = s[search..].find(word) {
            has_uniqueness_word = true;
            let pos = search + rel;
            let linked_to_uniqueness = containing_link(s, pos)
                .map(|link| link.contains("geral/relacao/unicidade."))
                .unwrap_or(false);
            if !linked_to_uniqueness {
                return Some(format!(
                    "'{}' in a uniqueness-up-to phrase is not linked to the definition of uniqueness",
                    word
                ));
            }
            search = pos + word.len();
        }
    }
    if has_uniqueness_word {
        let pos = s.find("a menos de").unwrap();
        let relation = &s[pos + "a menos de".len()..];
        if !relation.contains("{{def:") {
            return Some(
                "the relation after 'a menos de' is not linked to its definition".to_string(),
            );
        }
    }
    None
}

fn item_body(rest: &str) -> &str {
    let bytes = rest.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i < bytes.len() && bytes[i] == b'.' {
        rest[i + 1..].trim_start()
    } else {
        rest
    }
}

fn item_indent(line: &str) -> Option<usize> {
    let t = line.trim_start();
    let after = t.strip_prefix("::")?;
    Some(after.chars().take_while(|c| *c == ' ').count())
}

fn is_universal_item(body: &str) -> bool {
    let lower = body.to_lowercase();
    ["para todo ", "para toda ", "para todos ", "para todas "]
        .iter()
        .any(|p| lower.starts_with(p))
}

fn universal_item_issues(block: &[Line<'_>], idx: usize) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let m = marker_line(block[idx].text);
    let body = item_body(m.rest);
    let payload = body.trim_end();
    let issue = |msg: &str, at: usize| (at, msg.to_string());

    if payload.ends_with(':') {
        let parent_indent = item_indent(block[idx].text).unwrap_or(0);
        let mut j = idx + 1;
        while j < block.len() && block[j].text.trim().is_empty() {
            j += 1;
        }
        if j < block.len() {
            let m2 = marker_line(block[j].text);
            let child_indent = item_indent(block[j].text).unwrap_or(0);
            let starts_item = m2
                .rest
                .trim_start()
                .chars()
                .next()
                .map(|c| c.is_ascii_digit())
                .unwrap_or(false);
            if starts_item && child_indent > parent_indent {
                return out;
            }
        }
        return vec![issue(
            "universal item ends with ':' without a nested subitem; nest the continuation as a subitem",
            idx,
        )];
    }

    if body.contains(':') {
        out.push((
            idx,
            format!(
                "universal item continues on the same line after ':'; put the continuation in a subitem"
            ),
        ));
        return out;
    }
    if let Some(comma) = body.find(", ") {
        let tail = &body[comma + 2..];
        let first = tail
            .split(|c: char| !c.is_alphabetic())
            .next()
            .unwrap_or("")
            .to_lowercase();
        if ARTICLE_WORDS.contains(&first.as_str()) {
            out.push((
                idx,
                "universal item continues on the same line after the comma; put the continuation in a subitem"
                    .to_string(),
            ));
        }
    } else if !payload.contains(',') && !payload.contains("{{def:") && !payload.contains('`') {
        out.push((
            idx,
            "universal item has no nested subitem; end it with ':' and nest the continuation".to_string(),
        ));
    }
    out
}

fn skill_block_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (idx, line) in block.iter().enumerate() {
        let s = line.text;
        let trimmed = s.trim_start();
        if trimmed.starts_with(":: term:") || trimmed.starts_with(":: ::") {
            continue;
        }
        for phrase in [
            "vista como",
            "expressando que",
            "as igualdades exibidas valem",
            "a primeira igualdade exibida",
            "a segunda igualdade exibida",
            "com o mesmo domínio",
            "com domínio igual",
            "a composição de",
            "identificam-se entre si",
        ] {
            if s.contains(phrase) {
                out.push((
                    idx,
                    format!("imprecise phrase '{}'; state the condition explicitly", phrase),
                ));
            }
        }
        let m = marker_line(s);
        if has_multi_existential(item_body(m.rest)) {
            out.push((
                idx,
                "multiple existential entities in one item; split into separate items or preliminary definitions"
                    .to_string(),
            ));
        }
        if let Some(issue) = uniqueness_up_to_issue(s) {
            out.push((idx, issue));
        }
    }
    // Universal items in `idea:` behave like a `for` loop: the continuation is a subitem.
    let mut in_idea = false;
    let mut code_depth = 0usize;
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
            code_depth = m.prefix_count;
            continue;
        }
        if code_depth > 0 {
            if m.prefix_count == code_depth && is_braced_end(m.rest) {
                code_depth = 0;
            }
            continue;
        }
        if m.prefix_count == 1 && is_field_line(m.rest) {
            let name = field_name(m.rest).unwrap_or("");
            in_idea = name == "idea";
            continue;
        }
        if !in_idea || m.prefix_count == 0 {
            continue;
        }
        let body = item_body(m.rest);
        if is_universal_item(body) {
            out.extend(universal_item_issues(block, idx));
        }
    }
    for i in 0..block.len() {
        let m = marker_line(block[i].text);
        let body = item_body(m.rest);
        if m.prefix_count == 1
            && body.starts_with("para tod")
            && body.trim_end().ends_with(':')
        {
            let parent_indent = item_indent(block[i].text).unwrap_or(0);
            let mut j = i + 1;
            while j < block.len() && block[j].text.trim().is_empty() {
                j += 1;
            }
            if j < block.len() {
                let m2 = marker_line(block[j].text);
                let child_indent = item_indent(block[j].text).unwrap_or(0);
                if item_body(m2.rest).starts_with("existe") && child_indent <= parent_indent {
                    out.push((
                        j,
                        "existential item follows a universal item at the same list level; nest it as a subitem".to_string(),
                    ));
                }
            }
        }
    }
    let idea = field_match(block, "idea", false);
    if let Some(idea) = idea.as_ref() {
        let value = idea.value.trim();
        let mut idea_end = block.len();
        for (idx, line) in block.iter().enumerate().skip(idea.line_idx + 1) {
            let m = marker_line(line.text);
            if m.prefix_count == 1 && is_field_line(m.rest) {
                idea_end = idx;
                break;
            }
        }
        let mut idea_text = String::new();
        for line in block.iter().take(idea_end).skip(idea.line_idx) {
            idea_text.push_str(line.text);
            idea_text.push(' ');
        }
        if value.starts_with("O mesmo que ") {
            // synonym block
        } else if value.starts_with("Diz-se que ") {
            if !idea_text.contains(" se") {
                out.push((
                    idea.line_idx,
                    "idea 'Diz-se que ...' without 'se'".to_string(),
                ));
            }
        } else if enumerated_items_after(block, idea.line_idx) > 0
            && !idea_has_connector(&idea_text)
        {
            out.push((
                idea.line_idx,
                "idea with enumerated items but without 'tal que'/'se'".to_string(),
            ));
        }
    }

    let specs = [
        ("given", 0usize),
        ("with", 1),
        ("idea", 2),
        ("diagrams", 3),
        ("notation", 4),
        ("details", 5),
    ];
    let mut found: Vec<(usize, usize, &str)> = Vec::new();
    for (name, rank) in specs {
        if let Some(idx) = field_line_index(block, name) {
            found.push((idx, rank, name));
        }
    }
    found.sort_by_key(|x| x.0);
    for pair in found.windows(2) {
        if pair[0].1 > pair[1].1 {
            out.push((
                pair[1].0,
                format!(
                    "field '{}:' appears after '{}:'",
                    pair[1].2, pair[0].2
                ),
            ));
        }
    }

    if let Some(notation_idx) = field_line_index(block, "notation") {
        let mut has_code = false;
        for line in block.iter().skip(notation_idx + 1) {
            if line.text.trim().is_empty() {
                continue;
            }
            let m = marker_line(line.text);
            has_code = m.prefix_count > 0 && is_braced_block(m.rest, "code");
            break;
        }
        if !has_code {
            out.push((
                notation_idx,
                "notation: is not followed by a block.code".to_string(),
            ));
        }
    }

    out
}

fn code_body(line: &str) -> &str {
    let mut rest = line;
    loop {
        let t = rest.trim_start();
        if let Some(after) = t.strip_prefix("::") {
            rest = after;
        } else {
            break;
        }
    }
    rest.strip_prefix(' ').unwrap_or(rest)
}

fn is_code_continuation(body: &str) -> bool {
    if body.starts_with(' ') || body.starts_with('\t') {
        return true;
    }
    let t = body.trim_start();
    [
        "==", "=", "+", "-", "*", "/", "<<", ">>", "|", "&", ",", ")", "]", "}",
        "and ", "or ", "then ", "else ", "is ", "in ", ".", ":=", "<=", ">=", "<",
        ">",
    ]
    .iter()
    .any(|p| t.starts_with(p))
}

fn style_block_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();

    let mut field = String::new();
    let mut in_code = false;
    let mut code_start = 0usize;
    let mut code_count = 0usize;
    let mut code_line = vec![false; block.len()];
    let mut code_starts: Vec<usize> = Vec::new();

    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
            in_code = true;
            code_start = idx;
            code_count = 0;
            code_starts.push(idx);
            code_line[idx] = true;
            continue;
        }
        if in_code {
            code_line[idx] = true;
            if m.prefix_count > 0 && is_braced_end(m.rest) {
                in_code = false;
                if (field == "given" || field == "idea") && code_count > 1 {
                    out.push((
                        code_start,
                        format!(
                            "block.code in '{}' has {} expressions; keep one expression per block",
                            field, code_count
                        ),
                    ));
                }
                continue;
            }
            if !is_code_continuation(code_body(line.text))
                && !code_body(line.text).trim().is_empty()
            {
                code_count += 1;
            }
            continue;
        }
        if m.prefix_count == 1 && is_field_line(m.rest) {
            field = field_name(m.rest).unwrap_or("").to_string();
        }
    }

    for (idx, line) in block.iter().enumerate() {
        if code_line[idx] {
            continue;
        }
        let s = line.text;
        let trimmed = s.trim_end();
        if trimmed.ends_with("com:") {
            let pos = trimmed.len() - 4;
            let before_ok = pos == 0
                || trimmed[..pos]
                    .chars()
                    .last()
                    .map(|c| c.is_whitespace())
                    .unwrap_or(false);
            if before_ok {
                out.push((
                    idx,
                    "clause ends with 'com'; use 'tal que'".to_string(),
                ));
            }
        }
        let mut search = 0usize;
        let lower = s.to_lowercase();
        while let Some(rel) = lower[search..].find("exibid") {
            let pos = search + rel;
            search = pos + 6;
            let next_alpha = s[pos + 6..]
                .chars()
                .next()
                .map(|c| c.is_alphabetic())
                .unwrap_or(false);
            let prev_alpha = s[..pos]
                .chars()
                .last()
                .map(|c| c.is_alphabetic())
                .unwrap_or(false);
            if !next_alpha || prev_alpha {
                continue;
            }
            let word = s[..pos]
                .split(|c: char| !c.is_alphabetic())
                .filter(|w| !w.is_empty())
                .last()
                .unwrap_or("")
                .to_lowercase();
            if word == "diagrama" {
                continue;
            }
            if code_starts
                .iter()
                .any(|&c| c > idx && c <= idx + 2)
            {
                out.push((
                    idx,
                    "anaphoric reference to a code block; use {{expr:expressao-N:...}}".to_string(),
                ));
                break;
            }
        }
    }

    out
}

fn idea_code_block_equalities(def_lines: &[Line<'_>], def_start_line: usize) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut idea_start = None;
    for (idx, line) in def_lines.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count == 1 && m.rest.starts_with("idea:") {
            idea_start = Some(idx);
            break;
        }
    }
    let Some(mut i) = idea_start else {
        return out;
    };
    let mut idea_end = def_lines.len();
    for (idx, line) in def_lines.iter().enumerate().skip(i + 1) {
        let m = marker_line(line.text);
        if m.prefix_count == 1 && is_field_line(m.rest) {
            idea_end = idx;
            break;
        }
    }
    while i < idea_end {
        let m = marker_line(def_lines[i].text);
        if !(m.prefix_count > 0 && is_braced_block(m.rest, "code")) {
            i += 1;
            continue;
        }
        let start = i;
        let mut j = i + 1;
        let mut equalities = 0usize;
        while j < idea_end {
            let m2 = marker_line(def_lines[j].text);
            if m2.prefix_count > 0 && is_braced_end(m2.rest) {
                break;
            }
            let s = def_lines[j].text;
            if s.matches("<<").count() >= 2 && (s.contains("==") || s.contains(" is ")) {
                equalities += 1;
            }
            j += 1;
        }
        if equalities >= 2 {
            out.push((
                def_start_line + start + 1,
                format!("block.code with {} two-sided composition equalities", equalities),
            ));
        }
        i = j + 1;
    }
    out
}

pub fn run(mode: &str, target: &Path, max_len: usize) -> i32 {
    let target = canonical(target);
    let is_single_file = target.is_file();
    let check_root = if is_single_file {
        target.parent().unwrap_or(&target).to_path_buf()
    } else {
        target.clone()
    };
    let content_root = find_content_root(&target);
    let defs_root = find_defs_root(&target);
    let wikis = target_wikis(&target, is_single_file);

    let mut broken_refs: Vec<(String, usize, String, String)> = Vec::new();
    let mut index_issues: Vec<(String, usize, String)> = Vec::new();
    let mut syntax_issues: Vec<(String, usize, String)> = Vec::new();
    let mut long_inline_exprs: Vec<(String, usize, usize, String)> = Vec::new();
    let mut diagram_issues: Vec<(String, usize, String)> = Vec::new();
    let mut diagram_candidates: Vec<(String, usize, String)> = Vec::new();
    let mut skill_issues: Vec<(String, usize, String)> = Vec::new();
    let mut term_issues: Vec<(String, usize, String)> = Vec::new();

    println!("Check mode: {} | Target: {}", mode, target.display());

    if mode == "links" || mode == "all" {
        let mut defs_set: HashSet<(String, String)> = HashSet::new();
        let mut diags_set: HashSet<(String, String)> = HashSet::new();
        let catalog_dir = if is_single_file {
            find_catalog_root(&target)
        } else {
            check_root.clone()
        };

        for wf in walk_wikis(&catalog_dir) {
            let txt = read_text(&wf);
            let ls = lines(&txt);
            for span in find_def_blocks(&txt) {
                let block = &ls[span.start_line..=span.end_line];
                if let Some(key) = def_key(block) {
                    defs_set.insert(key);
                }
            }
            for span in find_optional_marked_blocks(&txt, "diagram") {
                let block = &ls[span.start_line..=span.end_line];
                let Some(ctx) = field_match(block, "__context__", true) else {
                    continue;
                };
                let Some(id) = field_match(block, "__id__", true) else {
                    continue;
                };
                diags_set.insert((norm_ctx(&ctx.value), norm_slug(&id.value)));
            }
        }

        for wf in &wikis {
            let rel = display_path(wf, &check_root, &target, is_single_file);
            let txt = read_text(wf);
            let mut expr_ids: HashSet<String> = HashSet::new();
            {
                let ls = lines(&txt);
                for line in &ls {
                    let mut pos = 0usize;
                    while let Some(rel_pos) = line.text[pos..].find("{{") {
                        let start = pos + rel_pos;
                        let after = start + 2;
                        let Some(rel_end) = line.text[after..].find("}}") else {
                            break;
                        };
                        let inner = line.text[after..after + rel_end].trim();
                        if let Some(args) = inner.strip_prefix("block.code") {
                            if let Some(id_pos) = args.find("id=") {
                                let rest = args[id_pos + 3..].trim_start_matches(['"', '\'']);
                                let end = rest
                                    .find(|c: char| {
                                        !(c.is_ascii_alphanumeric()
                                            || matches!(c, '_' | '-' | '.'))
                                    })
                                    .unwrap_or(rest.len());
                                let id = rest[..end].trim();
                                if !id.is_empty() {
                                    expr_ids.insert(id.to_string());
                                }
                            }
                        }
                        pos = after + rel_end + 2;
                    }
                }
            }
            for (idx, line) in lines(&txt).iter().enumerate() {
                let mut pos = 0usize;
                while let Some(rel_pos) = line.text[pos..].find("{{") {
                    let start = pos + rel_pos;
                    let after = start + 2;
                    let Some(rel_end) = line.text[after..].find("}}") else {
                        break;
                    };
                    let end = after + rel_end;
                    let inner = &line.text[after..end];
                    if let Some(rest) = inner.strip_prefix("expr:") {
                        let target_id = rest.split(':').next().unwrap_or("").trim();
                        if !target_id.is_empty() && !expr_ids.contains(target_id) {
                            broken_refs.push((
                                rel.clone(),
                                idx + 1,
                                "expr".to_string(),
                                target_id.to_string(),
                            ));
                        }
                    }
                    let kind = if inner.starts_with("def:") {
                        Some("def")
                    } else if inner.starts_with("diagram:") {
                        Some("diagram")
                    } else {
                        None
                    };
                    if let Some(kind) = kind {
                        let rest = &inner[kind.len() + 1..];
                        if let Some(colon) = rest.find(':') {
                            let target_ref = rest[..colon].trim();
                            if !target_ref.contains('.') {
                                broken_refs.push((
                                    rel.clone(),
                                    idx + 1,
                                    kind.to_string(),
                                    target_ref.to_string(),
                                ));
                            } else if let Some(dot) = target_ref.find('.') {
                                let c = &target_ref[..dot];
                                let s = &target_ref[dot + 1..];
                                let key = (norm_ctx(c), norm_slug(s));
                                if (kind == "def" && !defs_set.contains(&key))
                                    || (kind == "diagram" && !diags_set.contains(&key))
                                {
                                    broken_refs.push((
                                        rel.clone(),
                                        idx + 1,
                                        kind.to_string(),
                                        target_ref.to_string(),
                                    ));
                                }
                            }
                        }
                    }
                    pos = end + 2;
                }
            }
        }

        println!("Broken references: {}", broken_refs.len());
        for (rel, lno, kind, tgt) in &broken_refs {
            println!(
                "  [ref]    {}:{} -> {}{}:{}:...{}",
                rel, lno, "{{", kind, tgt, "}}"
            );
        }
    }

    if mode == "index" || mode == "all" {
        let dirs_to_scan: Vec<PathBuf> = if is_single_file {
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
            list_dirs(&check_root)
        };

        for sub in dirs_to_scan {
            if !has_directory_content(&sub) {
                continue;
            }
            let idx_file = sub.join("index.wiki");
            let disp = display_path(&idx_file, &check_root, &target, is_single_file);
            if !idx_file.exists() {
                index_issues.push((disp, 0, "missing index.wiki".to_string()));
                continue;
            }
            let idx_txt = read_text(&idx_file);
            if find_globals_blocks(&idx_txt).is_empty() {
                index_issues.push((disp.clone(), 1, "missing {{ block.globals }}".to_string()));
            }
            let in_defs = defs_root
                .as_ref()
                .map(|r| sub == *r || sub.starts_with(r))
                .unwrap_or(false);
            let exp_root = expected_index_root(
                &sub,
                content_root.as_deref(),
                defs_root.as_deref(),
                &check_root,
            );
            let count_matches = find_root_directives(&idx_txt, "count.block.def");
            let list_matches = find_root_directives(&idx_txt, "list.block.def");
            if in_defs {
                if count_matches.is_empty() {
                    index_issues.push((
                        disp.clone(),
                        1,
                        format!("missing count.block.def (expected root={})", exp_root),
                    ));
                }
                if list_matches.is_empty() {
                    index_issues.push((
                        disp.clone(),
                        1,
                        format!("missing list.block.def (expected root={})", exp_root),
                    ));
                }
            }
            for m in count_matches.iter().chain(list_matches.iter()) {
                if m.value != exp_root {
                    index_issues.push((
                        disp.clone(),
                        m.line,
                        format!("stale root='{}' (expected '{}')", m.value, exp_root),
                    ));
                }
            }
        }

        println!("Index issues: {}", index_issues.len());
        for (disp, lno, msg) in &index_issues {
            let loc = if *lno > 0 {
                format!("{}:{}", disp, lno)
            } else {
                disp.clone()
            };
            println!("  [index]  {} -> {}", loc, msg);
        }
    }

    if mode == "syntax" || mode == "all" {
        let mut seen_defs: HashMap<(String, String), (String, usize)> = HashMap::new();

        for wf in &wikis {
            let rel = display_path(wf, &check_root, &target, is_single_file);
            let raw = read_text(wf);
            let ls = lines(&raw);

            let mut stack: Vec<(String, usize, usize)> = Vec::new();
            for (idx, line) in ls.iter().enumerate() {
                if let Some(name) = list_marker_before_block(line.text) {
                    syntax_issues.push((
                        rel.clone(),
                        idx + 1,
                        format!(
                            "invalid list marker before {{{{ block.{} }}}} (use ':: ' without '1.' or '-')",
                            name
                        ),
                    ));
                    continue;
                }
                let Some(tag) = parse_block_tag(line.text, false) else {
                    continue;
                };
                if tag.name == "end" {
                    if stack.is_empty() {
                        syntax_issues.push((
                            rel.clone(),
                            idx + 1,
                            "unmatched {{ block.end }}".to_string(),
                        ));
                    } else {
                        let (open_type, open_indent, open_lno) = stack.pop().unwrap();
                        if open_indent != tag.prefix_count {
                            syntax_issues.push((
                                rel.clone(),
                                idx + 1,
                                format!(
                                    "indentation mismatch on {{ block.end }} for block.{} opened at line {}",
                                    open_type, open_lno
                                ),
                            ));
                        }
                    }
                } else {
                    stack.push((tag.name, tag.prefix_count, idx + 1));
                }
            }
            for (open_type, _, open_lno) in stack {
                syntax_issues.push((
                    rel.clone(),
                    open_lno,
                    format!("unclosed {{{{ block.{} }}}}", open_type),
                ));
            }

            let num_prefix = leading_number_prefix(
                wf.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
                    .as_str(),
            );
            let globals = find_globals_blocks(&raw);
            if wf.file_name().map(|n| n == "index.wiki").unwrap_or(false) {
                if let Some(span) = globals.first() {
                    let block = &ls[span.start_line..=span.end_line];
                    match field_match(block, "weight", false) {
                        None => syntax_issues.push((
                            rel.clone(),
                            span.start_line + 1,
                            "missing :: weight: 000 in index.wiki block.globals".to_string(),
                        )),
                        Some(w) if w.value != "000" => syntax_issues.push((
                            rel.clone(),
                            span.start_line + w.line_idx + 1,
                            format!("index.wiki weight is '{}' (expected '000')", w.value),
                        )),
                        _ => {}
                    }
                }
            } else if let (Some(expected), Some(span)) = (num_prefix, globals.first()) {
                let block = &ls[span.start_line..=span.end_line];
                if let Some(w) = field_match(block, "weight", false) {
                    if w.value != expected {
                        syntax_issues.push((
                            rel.clone(),
                            span.start_line + w.line_idx + 1,
                            format!(
                                "weight '{}' does not match filename prefix '{}'",
                                w.value, expected
                            ),
                        ));
                    }
                }
            }

            let exp_ctx = expected_ctx_for_file(wf, defs_root.as_deref());
            for span in find_def_blocks(&raw) {
                let block = &ls[span.start_line..=span.end_line];
                let ctx = field_match(block, "__context__", false);
                let term = field_match(block, "term", false);
                let idea = field_match(block, "idea", false);
                let b_lno = span.start_line + 1;
                if ctx.is_none() {
                    syntax_issues.push((
                        rel.clone(),
                        b_lno,
                        "block.def missing :: __context__:".to_string(),
                    ));
                }
                if term.is_none() {
                    syntax_issues.push((
                        rel.clone(),
                        b_lno,
                        "block.def missing :: term:".to_string(),
                    ));
                }
                if idea.is_none() {
                    syntax_issues.push((
                        rel.clone(),
                        b_lno,
                        "block.def missing :: idea:".to_string(),
                    ));
                }
                if let (Some(ctx), Some(exp)) = (ctx.as_ref(), exp_ctx.as_ref()) {
                    let actual = norm_ctx(&ctx.value);
                    if &actual != exp {
                        syntax_issues.push((
                            rel.clone(),
                            span.start_line + ctx.line_idx + 1,
                            format!(
                                "__context__ '{}' mismatches file path (expected '{}')",
                                ctx.value, exp
                            ),
                        ));
                    }
                }
                if let (Some(ctx), Some(term)) = (ctx.as_ref(), term.as_ref()) {
                    let key = (norm_ctx(&ctx.value), norm_slug(&term.value));
                    if let Some((prev_rel, prev_lno)) = seen_defs.get(&key) {
                        syntax_issues.push((
                            rel.clone(),
                            b_lno,
                            format!(
                                "duplicate definition '{}.{}' (first at {}:{})",
                                key.0, key.1, prev_rel, prev_lno
                            ),
                        ));
                    } else {
                        seen_defs.insert(key, (rel.clone(), b_lno));
                    }
                }
            }
        }

        println!("Syntax issues: {}", syntax_issues.len());
        for (rel, lno, msg) in &syntax_issues {
            println!("  [syntax] {}:{} -> {}", rel, lno, msg);
        }
    }

    if mode == "skill" || mode == "all" {
        for wf in &wikis {
            if is_skipped_doc(wf, is_single_file) {
                continue;
            }
            let rel = display_path(wf, &check_root, &target, is_single_file);
            let raw = read_text(wf);
            let ls = lines(&raw);

            for (idx, line) in ls.iter().enumerate() {
                for token in subscript_tokens_in_line(line.text) {
                    skill_issues.push((
                        rel.clone(),
                        idx + 1,
                        format!("{} (use brackets or remove the subscript)", token),
                    ));
                }
            }

            for span in find_def_blocks(&raw) {
                let block = &ls[span.start_line..=span.end_line];
                for (idx, msg) in skill_block_issues(block) {
                    skill_issues.push((
                        rel.clone(),
                        span.start_line + idx + 1,
                        msg,
                    ));
                }
                for (idx, msg) in style_block_issues(block) {
                    skill_issues.push((
                        rel.clone(),
                        span.start_line + idx + 1,
                        msg,
                    ));
                }
            }
        }

        println!("Skill issues: {}", skill_issues.len());
        for (rel, lno, msg) in &skill_issues {
            println!("  [skill] {}:{} -> {}", rel, lno, msg);
        }
    }

    if mode == "terms" || mode == "all" {
        for wf in &wikis {
            if is_skipped_doc(wf, is_single_file) {
                continue;
            }
            let rel = display_path(wf, &check_root, &target, is_single_file);
            let raw = read_text(wf);
            let ls = lines(&raw);
            for span in find_def_blocks(&raw) {
                let block = &ls[span.start_line..=span.end_line];
                for (idx, msg) in term_link_issues(block) {
                    term_issues.push((
                        rel.clone(),
                        span.start_line + idx + 1,
                        msg,
                    ));
                }
            }
        }

        println!("Term link issues: {}", term_issues.len());
        for (rel, lno, msg) in &term_issues {
            println!("  [term] {}:{} -> {}", rel, lno, msg);
        }
    }

    if mode == "code" || mode == "all" {
        for wf in &wikis {
            if is_skipped_doc(wf, is_single_file) {
                continue;
            }
            let rel = display_path(wf, &check_root, &target, is_single_file);
            let raw = read_text(wf);
            let ls = lines(&raw);
            for span in find_def_blocks(&raw) {
                let block = block_text(&ls, &span);
                let b_start_line = span.start_line + 1;
                let b_no_blocks = remove_nested_code_blocks(&block);
                for (offset, bline) in b_no_blocks.lines().enumerate() {
                    let cleaned = remove_inline_directives(bline);
                    for expr in inline_code(&cleaned) {
                        let length = expr.chars().count();
                        if length > max_len {
                            long_inline_exprs.push((
                                rel.clone(),
                                b_start_line + offset,
                                length,
                                expr,
                            ));
                        }
                    }
                }
            }
        }

        println!(
            "Inline expressions > {} chars in definitions: {}",
            max_len,
            long_inline_exprs.len()
        );
        for (rel, lno, length, expr) in &long_inline_exprs {
            println!("  [inline] {}:{} (len={}): `{}`", rel, lno, length, expr);
        }
    }

    if mode == "diagram" || mode == "all" {
        let mut seen_candidates: HashSet<(String, usize, String)> = HashSet::new();

        for wf in &wikis {
            if is_skipped_doc(wf, is_single_file) {
                continue;
            }
            let rel = display_path(wf, &check_root, &target, is_single_file);
            let txt = read_text(wf);
            let ls = lines(&txt);
            for span in find_def_blocks(&txt) {
                let def_str = block_text(&ls, &span);
                let def_start_line = span.start_line + 1;
                let has_diag = def_str.contains(":: {{ block.diagram }}");
                let def_lines = lines(&def_str);

                for dspan in find_optional_marked_blocks(&def_str, "diagram") {
                    let lno = def_start_line + dspan.start_line;
                    let dblock = &def_lines[dspan.start_line..=dspan.end_line];
                    let mc = field_match(dblock, "__context__", true);
                    let mi = field_match(dblock, "__id__", true);
                    let mcap = field_match(dblock, "caption", true);
                    if mc.is_none() {
                        diagram_issues.push((rel.clone(), lno, "missing __context__".to_string()));
                    }
                    if mi.is_none() {
                        diagram_issues.push((rel.clone(), lno, "missing __id__".to_string()));
                    }
                    if mcap.is_none() {
                        diagram_issues.push((rel.clone(), lno, "missing caption".to_string()));
                    }

                    let mut node_ids: HashSet<String> = HashSet::new();
                    let mut negative = false;
                    for line in dblock {
                        let m = marker_line(line.text);
                        if m.prefix_count == 0 {
                            continue;
                        }
                        if let Some((id, x, y, _)) = parse_node(m.rest) {
                            node_ids.insert(id.clone());
                            if x < 0 || y < 0 {
                                negative = true;
                            }
                        }
                    }
                    if negative {
                        for line in dblock {
                            let m = marker_line(line.text);
                            if let Some((id, _, _, _)) = parse_node(m.rest) {
                                diagram_issues.push((
                                    rel.clone(),
                                    lno,
                                    format!("negative coordinate on node '{}'", id),
                                ));
                                break;
                            }
                        }
                    }

                    for line in dblock {
                        let m = marker_line(line.text);
                        if m.prefix_count == 0 {
                            continue;
                        }
                        if let Some((_, src, dst)) = parse_arrow(m.rest) {
                            if !node_ids.contains(&src) || !node_ids.contains(&dst) {
                                diagram_issues.push((
                                    rel.clone(),
                                    lno,
                                    format!("arrow references unknown node ({} -> {})", src, dst),
                                ));
                            }
                            if !m.rest.contains("label=") {
                                diagram_issues.push((
                                    rel.clone(),
                                    lno,
                                    format!("arrow ({} -> {}) without label", src, dst),
                                ));
                            }
                        }
                    }
                }

                if !has_diag {
                    for (lno, msg) in idea_code_block_equalities(&def_lines, def_start_line) {
                        diagram_candidates.push((rel.clone(), lno, msg));
                    }
                }

                if has_diag {
                    continue;
                }

                let b_no_blocks = remove_nested_code_blocks(&def_str);
                let mut in_relevant = false;
                for (offset, bline) in b_no_blocks.lines().enumerate() {
                    let stripped = bline.trim();
                    let m = marker_line(stripped);
                    let mut rest_line = "";
                    if m.prefix_count == 1
                        && (m.rest.starts_with("idea:") || m.rest.starts_with("details:"))
                    {
                        in_relevant = true;
                        let key = if m.rest.starts_with("idea:") {
                            "idea:"
                        } else {
                            "details:"
                        };
                        rest_line = m.rest[key.len()..].trim_start();
                    } else if m.prefix_count > 0 && is_field_line(m.rest) {
                        in_relevant = false;
                    } else {
                        rest_line = bline;
                    }
                    if !in_relevant {
                        continue;
                    }
                    let cleaned = remove_inline_directives(rest_line);
                    for expr in inline_code(&cleaned) {
                        let raw_expr = expr.trim();
                        if raw_expr.chars().count() < 10 {
                            continue;
                        }
                        for clause in split_top_level_clauses(raw_expr) {
                            let cand = clause.trim_end_matches('.');
                            if cand.chars().count() >= 10 && has_prop_diagram_pattern(cand) {
                                let abs_lno = def_start_line + offset;
                                let key = (rel.clone(), abs_lno, cand.to_string());
                                if seen_candidates.insert(key) {
                                    diagram_candidates.push((
                                        rel.clone(),
                                        abs_lno,
                                        cand.to_string(),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }

        println!("Diagrams needing fixes: {}", diagram_issues.len());
        for (rel, lno, issue) in &diagram_issues {
            println!("  [diag-fix]  {}:{} -> {}", rel, lno, issue);
        }
        println!(
            "Expressions needing diagrams: {}",
            diagram_candidates.len()
        );
        for (rel, lno, expr) in &diagram_candidates {
            println!("  [diag-missing] {}:{}: `{}`", rel, lno, expr);
        }
    }

    let issues = !broken_refs.is_empty()
        || !index_issues.is_empty()
        || !syntax_issues.is_empty()
        || !skill_issues.is_empty()
        || !term_issues.is_empty()
        || !long_inline_exprs.is_empty()
        || !diagram_issues.is_empty()
        || !diagram_candidates.is_empty();
    if issues {
        1
    } else {
        0
    }
}
