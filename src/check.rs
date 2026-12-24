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

fn visible_text_for_expression_check(s: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let mut in_code = false;
    while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        if c == '`' {
            in_code = !in_code;
            i += 1;
            continue;
        }
        if in_code {
            i += c.len_utf8();
            continue;
        }
        if c == '{' && s[i..].starts_with("{{") {
            if let Some(end_rel) = s[i + 2..].find("}}") {
                let inner = &s[i + 2..i + 2 + end_rel];
                if let Some(label) = inner.rsplit(':').next() {
                    out.push_str(label);
                }
                i = i + 2 + end_rel + 2;
                continue;
            }
        }
        out.push(c);
        i += c.len_utf8();
    }
    out
}

fn expression_only_issue(body: &str) -> Option<String> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return None;
    }
    let has_code = trimmed.contains('`');
    let has_link = trimmed.contains("{{def:") || trimmed.contains("{{page:");
    if !has_code && !has_link {
        return None;
    }
    let visible = visible_text_for_expression_check(trimmed);
    if visible.chars().any(|c| c.is_alphabetic()) {
        return None;
    }
    let has_math = [
        "==", "<<", ">>", "<=", ">=", "->", ":=", " is ", " in ", "=", "+", "-", "*", "/",
    ]
    .iter()
    .any(|op| trimmed.contains(op));
    if has_code && has_math {
        Some(
            "expression-only item; describe it in natural language and link the terms involved"
                .to_string(),
        )
    } else {
        None
    }
}

fn is_connector_body(body: &str) -> bool {
    let lower = body.trim().to_lowercase();
    [
        "se:",
        "então:",
        "tal que:",
        "tais que:",
        "de modo que:",
        "equivalentemente:",
        "onde:",
        "isto é:",
        "para o qual:",
        "para os quais:",
        "para as quais:",
        "cujo:",
        "cuja:",
        "cujos:",
        "cujas:",
    ]
    .iter()
    .any(|suffix| lower.ends_with(suffix))
}

fn expression_only_idea_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut in_idea = false;
    let mut in_code = false;
    let mut stack: Vec<(usize, bool)> = Vec::new();
    let idea_connector = field_match(block, "idea", false)
        .map(|field| is_connector_body(&field.value))
        .unwrap_or(false);

    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count == 0 {
            continue;
        }
        if in_code {
            if is_braced_end(m.rest) {
                in_code = false;
            }
            continue;
        }
        if is_braced_block(m.rest, "code") {
            in_code = true;
            continue;
        }
        if is_field_line(m.rest) {
            let name = field_name(m.rest).unwrap_or("");
            in_idea = name == "idea";
            stack.clear();
            continue;
        }
        if !in_idea || !is_list_item_rest(m.rest) {
            continue;
        }

        let body = item_body(m.rest);
        let indent = item_indent(line.text).unwrap_or(0);
        while stack.last().map(|(i, _)| *i >= indent).unwrap_or(false) {
            stack.pop();
        }
        let parent_connector = stack
            .last()
            .map(|(_, connector)| *connector)
            .unwrap_or(idea_connector);
        if !parent_connector {
            if let Some(msg) = expression_only_issue(body) {
                out.push((idx, msg));
            }
        }
        stack.push((indent, is_connector_body(body)));
    }
    out
}

struct TermIndexEntry {
    term: String,
    context: String,
    reference: String,
}

struct TermIndex {
    entries: Vec<TermIndexEntry>,
    alias_targets: HashMap<String, String>,
}

impl TermIndex {
    fn entry_for_reference(&self, reference: &str) -> Option<&TermIndexEntry> {
        self.entries.iter().find(|e| e.reference == reference)
    }

    fn resolves_to(&self, reference: &str, target: &str) -> bool {
        let mut current = reference;
        for _ in 0..8 {
            if current == target {
                return true;
            }
            match self.alias_targets.get(current) {
                Some(next) if next != current => current = next.as_str(),
                _ => return false,
            }
        }
        false
    }

    fn nearest_reference(&self, term: &str, current_ctx: &str) -> Option<&str> {
        let mut best: Option<(&TermIndexEntry, usize)> = None;
        for entry in &self.entries {
            if entry.term != term {
                continue;
            }
            let score = common_context_prefix(&entry.context, current_ctx);
            if best.map(|(_, s)| score > s).unwrap_or(true) {
                best = Some((entry, score));
            }
        }
        best.map(|(entry, _)| entry.reference.as_str())
    }
}

fn common_context_prefix(a: &str, b: &str) -> usize {
    let mut n = 0usize;
    for (ca, cb) in a.chars().zip(b.chars()) {
        if ca != cb {
            break;
        }
        n += 1;
    }
    n
}

fn build_term_index(wikis: &[PathBuf]) -> TermIndex {
    let mut entries = Vec::new();
    let mut alias_targets = HashMap::new();
    for wf in wikis {
        let raw = read_text(wf);
        let ls = lines(&raw);
        for span in find_def_blocks(&raw) {
            let block = &ls[span.start_line..=span.end_line];
            let Some(term) = field_match(block, "term", false) else {
                continue;
            };
            let Some(ctx) = field_match(block, "__context__", false) else {
                continue;
            };
            let term_lower = term.value.trim().to_lowercase();
            if term_lower.is_empty() {
                continue;
            }
            let context = norm_ctx(&ctx.value);
            let reference = format!("{}.{}", context, norm_slug(&term.value));
            if let Some(idea) = field_match(block, "idea", false) {
                let lower = idea.value.trim().to_lowercase();
                if lower.starts_with("o mesmo que") {
                    if let Some(start) = idea.value.find("{{def:") {
                        let rest = &idea.value[start + 6..];
                        if let Some(end) = rest.find("}}") {
                            let inner = &rest[..end];
                            if let Some((target, _)) = inner.split_once(':') {
                                let target = target.trim().to_string();
                                if !target.is_empty() {
                                    alias_targets.insert(reference.clone(), target);
                                }
                            }
                        }
                    }
                }
            }
            entries.push(TermIndexEntry {
                term: term_lower,
                reference,
                context,
            });
        }
    }
    TermIndex { entries, alias_targets }
}

fn visible_segments(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut i = 0usize;
    while i < s.len() {
        let c = s[i..].chars().next().unwrap();
        if c == '{' && s[i..].starts_with("{{") {
            if let Some(end_rel) = s[i + 2..].find("}}") {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
                i = i + 2 + end_rel + 2;
                continue;
            }
        }
        if c == '[' {
            if let Some(close_rel) = s[i + 1..].find(']') {
                let close = i + 1 + close_rel;
                if s[close + 1..].starts_with('(') {
                    if let Some(end_rel) = s[close + 2..].find(')') {
                        if !current.is_empty() {
                            out.push(std::mem::take(&mut current));
                        }
                        i = close + 2 + end_rel + 1;
                        continue;
                    }
                }
            }
        }
        if c == '`' {
            if !current.is_empty() {
                out.push(std::mem::take(&mut current));
            }
            if let Some(end_rel) = s[i + 1..].find('`') {
                i = i + 1 + end_rel + 1;
            } else {
                i += 1;
            }
            continue;
        }
        if c == '_' || c == '*' {
            if let Some(end_rel) = s[i + 1..].find(c) {
                if !current.is_empty() {
                    out.push(std::mem::take(&mut current));
                }
                i = i + 1 + end_rel + 1;
                continue;
            }
        }
        current.push(c);
        i += c.len_utf8();
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn is_word_boundary(s: &str, pos: usize, len: usize) -> bool {
    let before = s[..pos].chars().last();
    let after = s[pos + len..].chars().next();
    let ok_before = before
        .map(|c| !c.is_alphanumeric() && c != '_')
        .unwrap_or(true);
    let ok_after = after
        .map(|c| !c.is_alphanumeric() && c != '_')
        .unwrap_or(true);
    ok_before && ok_after
}

fn idea_word_allowed(word: &str) -> bool {
    const ALLOWED: &[&str] = &[
        "para", "todo", "toda", "todos", "todas", "existe", "existem", "e", "ou", "se",
        "tal", "que", "um", "uma", "uns", "umas", "o", "a", "os", "as", "sobre", "pelos",
        "pelas", "de", "do", "da", "dos", "das", "em", "no", "na", "nos", "nas", "por",
        "pelo", "pela", "com", "sem", "sob", "entre", "até", "desde", "contra", "perante",
        "após", "ante", "trás", "mas", "porém", "contudo", "todavia", "entretanto",
        "portanto", "logo", "pois", "como", "quando", "enquanto", "porque", "embora",
        "caso", "algum", "alguma", "alguns", "algumas", "nenhum", "nenhuma", "cada",
        "outro", "outra", "outros", "outras", "mesmo", "mesma", "mesmos", "mesmas",
        "qualquer", "quaisquer", "muito", "muita", "muitos", "muitas", "pouco", "pouca",
        "poucos", "poucas", "mais", "menos", "tanto", "tanta", "tantos", "tantas",
        "qual", "quais", "cujo", "cuja", "cujos", "cujas", "este", "esta", "estes",
        "estas", "esse", "essa", "esses", "essas", "aquele", "aquela", "aqueles",
        "aquelas", "isto", "isso", "aquilo", "ele", "ela", "eles", "elas", "eu", "tu",
        "nós", "vós", "me", "te", "lhe", "lhes", "nos", "vos", "é", "são", "está",
        "estão", "era", "eram", "foi", "foram", "ser", "estar", "ter", "tem", "têm",
        "havia", "há", "pode", "podem", "deve", "devem", "faz", "fazem", "não", "sim",
        "também", "apenas", "somente", "só", "já", "ainda", "onde", "assim", "então",
        "aqui", "ali", "lá", "bem", "mal", "sempre", "nunca", "jamais", "talvez",
        "quase", "aproximadamente", "seja", "sejam", "diz-se", "dizem-se", "chamado",
        "chamada", "chamados", "chamadas", "sendo", "tendo", "havendo", "à", "ao",
        "aos", "às", "dois", "duas", "três", "quatro", "cinco", "seis", "sete",
        "oito", "nove", "dez", "tais", "demais", "ambos", "ambas", "exceto",
        "salvo", "conforme", "segundo", "respectivamente", "além", "sua", "seu",
        "suas", "seus", "primeiro", "primeira", "segundo", "segunda", "terceiro",
        "terceira", "nem", "tampouco", "zero", "onze", "doze", "vinte", "cem", "mil", "jacobi",
        "leibniz", "lie", "hochschild", "harrison", "chevalley-eilenberg",
        "gerstenhaber", "poisson", "koszul", "gauss", "riemann", "weyl",
        "clifford", "grassmann", "jordan", "malcev", "novikov", "zinbiel",
        "dendriforme", "pre-lie", "batalin-vilkovisky", "bv",
    ];
    let w = word.to_lowercase();
    if ALLOWED.contains(&w.as_str()) {
        return true;
    }
    if w.contains('-') {
        return w.split('-').all(|part| ALLOWED.contains(&part));
    }
    false
}

fn checked_field_spans(block: &[Line<'_>]) -> Vec<(String, usize, usize)> {
    const CHECKED: &[&str] = &["idea", "given", "with"];
    let mut out = Vec::new();
    let mut current: Option<(String, usize)> = None;
    let mut in_code = false;
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
            in_code = true;
            continue;
        }
        if in_code {
            if m.prefix_count > 0 && is_braced_end(m.rest) {
                in_code = false;
            }
            continue;
        }
        if m.prefix_count == 1 && is_field_line(m.rest) {
            if let Some((name, start)) = current.take() {
                out.push((name, start, idx));
            }
            if let Some(name) = field_name(m.rest) {
                if CHECKED.contains(&name) {
                    current = Some((name.to_string(), idx));
                }
            }
        }
    }
    if let Some((name, start)) = current {
        out.push((name, start, block.len()));
    }
    out
}

fn checked_field_text<'a>(line: &'a Line<'a>, field: &str, first: bool) -> &'a str {
    let m = marker_line(line.text);
    if first {
        let prefix = format!("{}:", field);
        m.rest.strip_prefix(prefix.as_str()).unwrap_or(m.rest)
    } else if m.prefix_count > 0 {
        m.rest
    } else {
        line.text.trim_start()
    }
}

fn idea_vocabulary_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (field, start, end) in checked_field_spans(block) {
        let mut in_code = false;
        for (idx, line) in block.iter().enumerate().take(end).skip(start) {
            let m = marker_line(line.text);
            if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
                in_code = true;
                continue;
            }
            if in_code {
                if m.prefix_count > 0 && is_braced_end(m.rest) {
                    in_code = false;
                }
                continue;
            }
            let text = checked_field_text(line, &field, idx == start);
            let mut seen: HashSet<String> = HashSet::new();
            for segment in visible_segments(text) {
                let mut word = String::new();
                for c in segment.chars().chain(std::iter::once(' ')) {
                    if c.is_alphabetic() || c == '-' {
                        word.push(c);
                    } else if !word.is_empty() {
                        let w = word.to_lowercase();
                        if w.chars().count() <= 1 || w.chars().all(|c| c == '-') {
                            word.clear();
                            continue;
                        }
                        if !idea_word_allowed(&w) && seen.insert(w.clone()) {
                            out.push((
                                idx,
                                format!(
                                    "word '{}' in {} is not linked; link it to a definition or remove it",
                                    w, field
                                ),
                            ));
                        }
                        word.clear();
                    }
                }
            }
        }
    }
    out
}

fn link_word_similar(a: &str, b: &str) -> bool {
    let a = strip_accents(a).to_lowercase();
    let b = strip_accents(b).to_lowercase();
    if a == b {
        return true;
    }
    let light_stem = |w: &str| -> String {
        const SUFFIXES: &[&str] = &[
            "mente", "oes", "aes", "ais", "eis", "ois", "ns", "es", "as", "os",
            "em", "am", "ar", "er", "ir",
        ];
        for suf in SUFFIXES {
            let allowed = if matches!(*suf, "em" | "am" | "ar" | "er" | "ir") {
                w.len() <= 5 && w.len() >= suf.len() + 2
            } else {
                w.len() > suf.len() + 2
            };
            if allowed && w.ends_with(suf) {
                return w[..w.len() - suf.len()].to_string();
            }
        }
        w.to_string()
    };
    let deriv_stem = |w: &str| -> Option<(String, &'static str)> {
        const SUFFIXES: &[&str] = &[
            "bilidades", "bilidade", "ibilidades", "ibilidade", "idades", "idade",
            "dades", "dade", "coes", "cao", "mentos", "mento", "ancias", "ancia",
            "encias", "encia", "agens", "agem", "turas", "tura", "soes", "sao",
            "adores", "adoras", "ador", "adora", "ores", "oras", "or", "ora",
            "ivos", "ivo", "ivas", "iva", "iveis", "ivel", "aveis", "avel",
            "antes", "ante", "entes", "ente",
        ];
        for suf in SUFFIXES {
            if w.len() > suf.len() + 2 && w.ends_with(suf) {
                return Some((w[..w.len() - suf.len()].to_string(), *suf));
            }
        }
        None
    };
    let common_prefix = |x: &str, y: &str| -> usize {
        x.chars().zip(y.chars()).take_while(|(c1, c2)| c1 == c2).count()
    };
    let plural_norm = |w: &str| -> String {
        if w.ends_with("oes") {
            format!("{}ao", &w[..w.len() - 3])
        } else if w.ends_with("aes") {
            format!("{}ao", &w[..w.len() - 3])
        } else if w.ends_with("ais") {
            format!("{}al", &w[..w.len() - 3])
        } else if w.ends_with("eis") && w.len() > 4 {
            format!("{}el", &w[..w.len() - 3])
        } else if w.ends_with("ns") {
            format!("{}m", &w[..w.len() - 2])
        } else if w.ends_with('s') && w.len() > 2 {
            w[..w.len() - 1].to_string()
        } else {
            w.to_string()
        }
    };
    let pa = plural_norm(&a);
    let pb = plural_norm(&b);
    if pa == pb {
        return true;
    }
    if let Some((base, _)) = deriv_stem(&a) {
        if plural_norm(&base) == pb {
            return true;
        }
    }
    if let Some((base, _)) = deriv_stem(&b) {
        if plural_norm(&base) == pa {
            return true;
        }
    }
    if a.len() == b.len() && a.len() > 1 {
        let (ca, cb) = (a.chars().last().unwrap(), b.chars().last().unwrap());
        if (&a[..a.len() - ca.len_utf8()] == &b[..b.len() - cb.len_utf8()])
            && matches!((ca, cb), ('a', 'o') | ('o', 'a'))
        {
            return true;
        }
    }
    let la = light_stem(&a);
    let lb = light_stem(&b);
    if la == lb && la.len() >= 3 {
        return true;
    }
    let da = deriv_stem(&a);
    let db = deriv_stem(&b);
    let suffix_group = |suf: &str| -> String {
        match suf {
            "bilidades" | "bilidade" | "ibilidades" | "ibilidade" | "aveis" | "avel"
            | "iveis" | "ivel" => "ability".to_string(),
            "idades" | "idade" | "dades" | "dade" => "ness".to_string(),
            "coes" | "cao" => "action".to_string(),
            "mentos" | "mento" => "ment".to_string(),
            other => other.to_string(),
        }
    };
    match (&da, &db) {
        (Some((ba, sa)), Some((bb, sb))) => {
            if sa != sb && suffix_group(sa) != suffix_group(sb) {
                return false;
            }
            let xa = light_stem(ba);
            let xb = light_stem(bb);
            if xa == xb && xa.len() >= 3 {
                return true;
            }
            let cp = common_prefix(&xa, &xb);
            let min_len = xa.len().min(xb.len());
            if (min_len >= 6 && cp >= 4 || cp >= 5) && cp * 10 >= min_len * 8 {
                return true;
            }
        }
        (Some((base, _)), None) | (None, Some((base, _))) => {
            let derived_base = base;
            let other = if da.is_some() { &lb } else { &la };
            let xa = light_stem(derived_base);
            let mut xb = light_stem(other);
            if xa == xb && xa.len() >= 3 {
                return true;
            }
            if xb.len() >= 4 && xb.ends_with('e') {
                xb.pop();
                if xa == xb && xa.len() >= 3 {
                    return true;
                }
            }
            let cp = common_prefix(&xa, &xb);
            let min_len = xa.len().min(xb.len());
            if min_len >= 6 && cp >= 4 && cp * 10 >= min_len * 8 {
                return true;
            }
        }
        (None, None) => {}
    }
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    if short.len() >= 4 && long.starts_with(short.as_str()) {
        let extra = &long[short.len()..];
        return matches!(extra, "s" | "es" | "as" | "os" | "a" | "o" | "e" | "ns" | "oes" | "aes" | "ais" | "eis");
    }
    false
}

fn link_tokens(s: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "a", "o", "as", "os", "um", "uma", "uns", "umas", "de", "da", "do",
        "das", "dos", "em", "no", "na", "nos", "nas", "ao", "aos", "por",
        "pelo", "pela", "pelos", "pelas", "para", "sobre", "com", "sem", "e",
        "ou", "que", "se", "enquanto",
    ];
    let normalized = strip_accents(s).to_lowercase();
    let mut out = Vec::new();
    let mut word = String::new();
    for c in normalized.chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() {
            word.push(c);
        } else if !word.is_empty() {
            if !STOP.contains(&word.as_str()) {
                out.push(std::mem::take(&mut word));
            } else {
                word.clear();
            }
        }
    }
    out
}

fn concept_name_similar(label: &str, term: &str) -> bool {
    let ln = strip_accents(label.trim()).to_lowercase();
    let tn = strip_accents(term.trim()).to_lowercase();
    if ln == tn {
        return true;
    }
    let lt = link_tokens(label);
    let tt = link_tokens(term);
    if lt.is_empty() || tt.is_empty() {
        return link_word_similar(label, term);
    }
    if lt.iter().all(|lw| tt.iter().any(|tw| link_word_similar(lw, tw))) {
        return true;
    }
    if tt.len() == 1 && lt.iter().any(|lw| link_word_similar(lw, &tt[0])) {
        return true;
    }
    false
}

fn idea_link_semantic_issues(block: &[Line<'_>], index: &TermIndex) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let own_ref = def_key(block).map(|(ctx, slug)| format!("{}.{}", ctx, slug));
    let mut in_code = false;
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
            in_code = true;
            continue;
        }
        if in_code {
            if m.prefix_count > 0 && is_braced_end(m.rest) {
                in_code = false;
            }
            continue;
        }
        let text = line.text;
        let mut search = 0usize;
        while let Some(rel) = text[search..].find("{{def:") {
            let start = search + rel;
            let rest = &text[start + 6..];
            let Some(end_rel) = rest.find("}}") else {
                break;
            };
            let inner = &rest[..end_rel];
            search = start + 6 + end_rel + 2;
            let Some((reference, label)) = inner.split_once(':') else {
                continue;
            };
            let reference = reference.trim();
            let label = label.trim();
            if let Some(own) = own_ref.as_deref() {
                if reference == own {
                    out.push((
                        idx,
                        format!(
                            "self-reference: link '{}' points to the concept being defined ({})",
                            label, reference
                        ),
                    ));
                }
            }
            if let Some(entry) = index.entry_for_reference(reference) {
                let norm_label = label
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ")
                    .to_lowercase();
                let norm_term = entry
                    .term
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                let exact_same_ctx: Vec<&TermIndexEntry> = index
                    .entries
                    .iter()
                    .filter(|e| {
                        e.context == entry.context
                            && e.term.split_whitespace().collect::<Vec<_>>().join(" ")
                                == norm_label
                    })
                    .collect();
                let mismatch = if !exact_same_ctx.is_empty() {
                    norm_label != norm_term
                        && !exact_same_ctx
                            .iter()
                            .any(|e| index.resolves_to(&e.reference, reference))
                } else {
                    let exact_alias_matches = index.entries.iter().any(|e| {
                        e.term.split_whitespace().collect::<Vec<_>>().join(" ") == norm_label
                            && index.resolves_to(&e.reference, reference)
                    });
                    !exact_alias_matches && !concept_name_similar(label, &entry.term)
                };
                if mismatch {
                    out.push((
                        idx,
                        format!(
                            "link label '{}' points to concept '{}' ({})",
                            label, entry.term, reference
                        ),
                    ));
                }
            }
        }
    }
    out
}

fn idea_reference_issues(block: &[Line<'_>], index: &TermIndex) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let current_ctx = field_match(block, "__context__", false)
        .map(|f| norm_ctx(&f.value))
        .unwrap_or_default();
    let own_term = field_match(block, "term", false)
        .map(|f| f.value.trim().to_lowercase())
        .unwrap_or_default();

    for (field, start, end) in checked_field_spans(block) {
        let mut in_code = false;
        for (idx, line) in block.iter().enumerate().take(end).skip(start) {
            let m = marker_line(line.text);
            if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
                in_code = true;
                continue;
            }
            if in_code {
                if m.prefix_count > 0 && is_braced_end(m.rest) {
                    in_code = false;
                }
                continue;
            }
            let text = checked_field_text(line, &field, idx == start);

            let mut seen: HashSet<String> = HashSet::new();
            for segment in visible_segments(text) {
                let lower = segment.to_lowercase();
                for entry in &index.entries {
                    if entry.term == own_term || seen.contains(&entry.term) {
                        continue;
                    }
                    let mut search = 0usize;
                    while let Some(rel) = lower[search..].find(&entry.term) {
                        let pos = search + rel;
                        search = pos + entry.term.len();
                        if is_word_boundary(&lower, pos, entry.term.len()) {
                            let reference = index
                                .nearest_reference(&entry.term, &current_ctx)
                                .unwrap_or(&entry.reference);
                            seen.insert(entry.term.clone());
                            out.push((
                                idx,
                                format!(
                                    "unlinked referenciable term '{}' in {}; link it to {{{{def:{}}}}}",
                                    entry.term, field, reference
                                ),
                            ));
                            break;
                        }
                    }
                }
            }
        }
    }
    out
}

fn term_link_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = expression_only_idea_issues(block);
    let own_term = field_match(block, "term", false)
        .map(|f| f.value.trim().to_lowercase())
        .unwrap_or_default();
    let occurs_in_own = |term: &str| -> bool {
        let t = term.to_lowercase();
        t == own_term
            || own_term
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|w| w == t)
            || {
                let cp = t.chars().zip(own_term.chars()).take_while(|(a, b)| a == b).count();
                cp >= 5
            }
    };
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
            if occurs_in_own(term) {
                continue;
            }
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
            if occurs_in_own(term) {
                continue;
            }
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

        for term in ["satisfazem", "satisfaz", "valem", "vale"] {
            if occurs_in_own(term) {
                continue;
            }
            let mut search = 0usize;
            while let Some(rel) = masked[search..].find(term) {
                let pos = search + rel;
                search = pos + term.len();
                if pos > 0 {
                    let prev = masked[..pos].chars().last().unwrap();
                    if prev.is_alphanumeric() || prev == '_' {
                        continue;
                    }
                }
                if pos + term.len() < masked.len() {
                    let next = masked[pos + term.len()..].chars().next().unwrap();
                    if next.is_alphanumeric() || next == '_' {
                        continue;
                    }
                }
                if containing_link(s, pos).is_some() {
                    continue;
                }
                out.push((
                    idx,
                    format!("unlinked term '{}'; link it to its definition", term),
                ));
            }
        }

        for term in ["satisfazem", "satisfaz", "valem", "vale"] {
            if occurs_in_own(term) {
                continue;
            }
            let mut search = 0usize;
            while let Some(rel) = masked[search..].find(term) {
                let pos = search + rel;
                search = pos + term.len();
                if pos > 0 {
                    let prev = masked[..pos].chars().last().unwrap();
                    if prev.is_alphanumeric() || prev == '_' {
                        continue;
                    }
                }
                if pos + term.len() < masked.len() {
                    let next = masked[pos + term.len()..].chars().next().unwrap();
                    if next.is_alphanumeric() || next == '_' {
                        continue;
                    }
                }
                if containing_link(s, pos).is_some() {
                    continue;
                }
                out.push((
                    idx,
                    format!("unlinked term '{}'; link it to its definition", term),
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

fn top_level_comma_positions(s: &str) -> Vec<usize> {
    let masked = mask_markup(s);
    let bytes = masked.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0i32;
    for (i, b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => out.push(i),
            _ => {}
        }
    }
    out
}

fn quantifier_declaration(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    let mut core = t;
    for marker in [" com ", " tal que "] {
        if let Some(pos) = lower.find(marker) {
            core = &t[..pos];
            break;
        }
    }
    if clause_like(core) {
        return false;
    }
    let core = core.trim_start();
    let lower_core = core.to_ascii_lowercase();
    if ["um ", "uma ", "uns ", "umas ", "todo ", "toda ", "todos ", "todas "]
        .iter()
        .any(|p| lower_core.starts_with(p))
    {
        return true;
    }
    let rest = if let Some(after) = core.strip_prefix('`') {
        after.find('`').map(|i| &after[i + 1..])
    } else if core.starts_with('(') {
        core.find(')').map(|i| &core[i + 1..])
    } else {
        None
    };
    if let Some(rest) = rest {
        let r = rest.trim_start().to_ascii_lowercase();
        return r.is_empty()
            || r.starts_with(',')
            || ["em ", "no ", "na ", "nos ", "nas ", "que ", "com "]
                .iter()
                .any(|p| r.starts_with(p));
    }
    false
}

fn universal_continuation_issue(child: &str) -> Option<&'static str> {
    for pos in top_level_comma_positions(child) {
        let left = &child[..pos];
        let right = &child[pos + 1..];
        if quantifier_declaration(left) {
            if quantifier_declaration(right) {
                return Some(
                    "universal item has quantified declarations in its nested subitem; include them in the universal header before ':'",
                );
            }
            return Some(
                "universal item starts its nested subitem with quantified variables; include them in the universal header before ':'",
            );
        }
    }
    if quantifier_declaration(child) {
        return Some(
            "universal item's nested subitem is a quantified declaration; include it in the universal header before ':'",
        );
    }
    None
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
                let child_body = item_body(m2.rest);
                if let Some(msg) = universal_continuation_issue(child_body) {
                    out.push((j, msg.to_string()));
                }
                return out;
            }
        }
        return vec![issue(
            "universal item ends with ':' without a nested subitem; nest the continuation as a subitem",
            idx,
        )];
    }

    if mask_markup(body).contains(':') {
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

fn is_list_item_rest(rest: &str) -> bool {
    let rest = rest.trim_start();
    let bytes = rest.as_bytes();
    if bytes.first().map(|b| *b == b'-' || *b == b'*').unwrap_or(false) {
        return true;
    }
    let mut i = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    i > 0 && i < bytes.len() && bytes[i] == b'.'
}

fn has_nested_subitem(block: &[Line<'_>], idx: usize) -> bool {
    let m = marker_line(block[idx].text);
    if m.prefix_count == 0 {
        return false;
    }
    let parent_is_field = m.prefix_count == 1 && is_field_line(m.rest);
    let parent_prefix = m.prefix_count;
    let parent_indent = item_indent(block[idx].text).unwrap_or(0);

    let mut j = idx + 1;
    while j < block.len() && block[j].text.trim().is_empty() {
        j += 1;
    }
    if j >= block.len() {
        return false;
    }
    let m2 = marker_line(block[j].text);
    if m2.prefix_count == 0 || !is_list_item_rest(m2.rest) {
        return false;
    }
    let child_indent = item_indent(block[j].text).unwrap_or(0);
    if parent_is_field {
        m2.prefix_count > parent_prefix
            || (m2.prefix_count == parent_prefix && child_indent >= parent_indent)
    } else {
        child_indent > parent_indent
    }
}

fn standalone_se_position(masked: &str) -> Option<usize> {
    let bytes = masked.as_bytes();
    let mut i = 0usize;
    while i + 1 < bytes.len() {
        let is_se = (bytes[i] == b's' || bytes[i] == b'S')
            && (bytes[i + 1] == b'e' || bytes[i + 1] == b'E');
        if !is_se {
            i += 1;
            continue;
        }
        let before_ok = if i == 0 {
            true
        } else {
            let c = masked[..i].chars().last().unwrap();
            !(c.is_alphanumeric() || c == '_' || c == '-')
        };
        let after_ok = if i + 2 >= masked.len() {
            true
        } else {
            let c = masked[i + 2..].chars().next().unwrap();
            !(c.is_alphanumeric() || c == '_' || c == '-')
        };
        let prev_word = masked[..i]
            .split(|c: char| !c.is_alphabetic())
            .filter(|w| !w.is_empty())
            .last()
            .unwrap_or("")
            .to_lowercase();
        let pronoun_context = [
            "não", "já", "também", "só", "que", "quando", "se", "sempre", "nunca",
            "jamais", "ainda", "me", "te", "lhe", "nos", "vos", "lhes", "onde", "como",
        ]
        .contains(&prev_word.as_str());
        if before_ok && after_ok && !pronoun_context {
            return Some(i);
        }
        i += 2;
    }
    None
}

fn strip_equivalence_connector(tail: &str) -> &str {
    let mut t = tail.trim_start();
    if let Some(rest) = t.strip_prefix(',') {
        t = rest.trim_start();
    }
    if let Some(rest) = t.strip_prefix("e somente se") {
        t = rest.trim_start();
        if let Some(rest) = t.strip_prefix(',') {
            t = rest.trim_start();
        }
    }
    t
}

fn only_parenthetical_then_colon(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('(') else {
        return false;
    };
    let Some(close) = rest.find(')') else {
        return false;
    };
    rest[close + 1..].trim() == ":"
}

enum ConditionalTail {
    Proper,
    MissingColon,
    Inline,
}

fn classify_conditional_tail(tail: &str) -> ConditionalTail {
    let t = strip_equivalence_connector(tail).trim();
    if t == ":" || (t.ends_with(", então:") && t.len() > ", então:".len()) {
        return ConditionalTail::Proper;
    }
    if only_parenthetical_then_colon(t) {
        return ConditionalTail::Proper;
    }
    if t.is_empty() || t == "." {
        return ConditionalTail::MissingColon;
    }
    ConditionalTail::Inline
}

fn predicate_word(word: &str) -> bool {
    const PREDICATES: &[&str] = &[
        "é", "são", "está", "estão", "era", "eram", "foi", "foram", "tem", "têm",
        "há", "havia", "pertence", "pertencem", "satisfaz", "satisfazem", "vale",
        "valem", "denota", "denotam", "define", "definem", "existe", "existem",
        "ocorre", "ocorrem", "forma", "formam", "dá", "dão", "pode", "podem",
        "deve", "devem", "faz", "fazem", "obtém", "obtêm", "identifica",
        "identificam", "compõe", "compõem", "representa", "representam",
        "contém", "contêm", "recebe", "recebem", "admite", "admitem", "possui",
        "possuem", "chama", "chamam", "considera", "consideram", "torna",
        "tornam", "resulta", "resultam", "consiste", "consistem", "equivale",
        "equivalem", "implica", "implicam", "in", "is", "and", "or", "==",
        "!=", "<", ">", "<=", ">=", "~",
    ];
    PREDICATES.contains(&word)
}

fn flow_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut i = 0usize;
    let mut in_code = false;
    while i < s.len() {
        if s[i..].starts_with("{{") {
            if let Some(end_rel) = s[i + 2..].find("}}") {
                let inner = &s[i + 2..i + 2 + end_rel];
                let label = inner.rsplit(':').next().unwrap_or(inner);
                out.push_str(label);
                i += 2 + end_rel + 2;
                continue;
            }
        }
        let c = s[i..].chars().next().unwrap();
        if c == '`' {
            in_code = !in_code;
            out.push(' ');
        } else if in_code {
            out.push(' ');
        } else {
            out.push(c);
        }
        i += c.len_utf8();
    }
    out
}

fn clause_like(s: &str) -> bool {
    let text = flow_text(s);
    let lower = text.to_ascii_lowercase();
    let words: Vec<&str> = lower
        .split(|c: char| {
            !(c.is_alphanumeric()
                || c == '_'
                || c == '='
                || c == '<'
                || c == '>'
                || c == '!'
                || c == '~')
        })
        .filter(|w| !w.is_empty())
        .collect();
    if words.len() < 2 {
        return false;
    }
    words.iter().any(|w| predicate_word(w))
}

fn top_level_connectors(masked: &str) -> Vec<(usize, usize)> {
    let lower = masked.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut i = 0usize;
    while i < bytes.len() {
        match bytes[i] {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            if i + 2 < bytes.len()
                && bytes[i] == b' '
                && bytes[i + 1] == b'e'
                && bytes[i + 2] == b' '
            {
                out.push((i, i + 3));
                i += 3;
                continue;
            }
            if i + 3 < bytes.len()
                && bytes[i] == b' '
                && bytes[i + 1] == b'o'
                && bytes[i + 2] == b'u'
                && bytes[i + 3] == b' '
            {
                out.push((i, i + 4));
                i += 4;
                continue;
            }
        }
        i += 1;
    }
    out
}

fn strip_subordinate_tail(s: &str) -> &str {
    let mut t = s;
    for marker in [
        ", quando ",
        ", sempre que ",
        ", caso ",
        ", isto é, ",
        ", isto é ",
    ] {
        if let Some(pos) = t.find(marker) {
            t = &t[..pos];
        }
    }
    t
}

fn starts_with_subordinator(s: &str) -> bool {
    let lower = s.trim_start().to_ascii_lowercase();
    ["quando ", "sempre que ", "caso ", "onde "]
        .iter()
        .any(|p| lower.starts_with(p))
}

fn starts_gapped_complement(s: &str) -> bool {
    let lower = s.trim_start().to_ascii_lowercase();
    let rest = lower
        .strip_prefix("não ")
        .or_else(|| lower.strip_prefix("nao "))
        .unwrap_or(&lower);
    let first = rest.split_whitespace().next().unwrap_or("");
    matches!(
        first,
        "a" | "o"
            | "as"
            | "os"
            | "um"
            | "uma"
            | "uns"
            | "umas"
            | "com"
            | "em"
            | "no"
            | "na"
            | "nos"
            | "nas"
            | "ao"
            | "aos"
            | "pelo"
            | "pela"
            | "pelos"
            | "pelas"
            | "de"
            | "do"
            | "da"
            | "dos"
            | "das"
    )
}

fn has_gapped_sentence_connector(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let Some(pos) = lower
        .find(", isto é, ")
        .or_else(|| lower.find(", isto é "))
    else {
        return false;
    };
    let main = &s[..pos];
    let tail = &s[pos..];
    let tail_connectors = top_level_connectors(&mask_markup(tail));
    if tail_connectors.is_empty() {
        return false;
    }
    let masked = mask_markup(main);
    for (start, end) in top_level_connectors(&masked) {
        let left = &main[..start];
        let right = &main[end..];
        if starts_with_subordinator(left) {
            continue;
        }
        if !clause_like(left) || clause_like(right) || !starts_gapped_complement(right) {
            continue;
        }
        let word = main[start..end].trim().to_ascii_lowercase();
        if tail_connectors
            .iter()
            .any(|(ts, te)| tail[*ts..*te].trim().to_ascii_lowercase() == word)
        {
            return true;
        }
    }
    false
}

fn has_conjunction_before_formula(s: &str) -> bool {
    let masked = mask_markup(s);
    for (_start, end) in top_level_connectors(&masked) {
        let right = s[end..].trim_start();
        if right.starts_with("`(") || right.starts_with('(') {
            return true;
        }
    }
    false
}

fn has_binary_sentence_connector(s: &str) -> bool {
    if has_gapped_sentence_connector(s) {
        return true;
    }
    let sentence = strip_subordinate_tail(s);
    let masked = mask_markup(sentence);
    for (start, end) in top_level_connectors(&masked) {
        let left = &sentence[..start];
        let right = &sentence[end..];
        if starts_with_subordinator(left) || masked[..start].contains(',') {
            continue;
        }
        if clause_like(left) && clause_like(right) {
            return true;
        }
    }
    false
}

fn definition_flow_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut field = "";
    let mut in_code = false;
    let mut code_prefix = 0usize;

    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
            in_code = true;
            code_prefix = m.prefix_count;
            continue;
        }
        if in_code {
            if m.prefix_count == code_prefix && is_braced_end(m.rest) {
                in_code = false;
            }
            continue;
        }
        if m.prefix_count == 0 {
            continue;
        }
        if m.prefix_count == 1 && is_field_line(m.rest) {
            field = field_name(m.rest).unwrap_or("");
            if !matches!(field, "given" | "with" | "idea") {
                continue;
            }
            let body = m.rest[field.len() + 1..].trim_start();
            if body.is_empty() {
                continue;
            }
            out.extend(flow_line_issues(block, idx, body));
            continue;
        }
        if !matches!(field, "given" | "with" | "idea") {
            continue;
        }
        let body = item_body(m.rest);
        if body.is_empty() {
            continue;
        }
        out.extend(flow_line_issues(block, idx, body));
    }
    out
}

fn flow_line_issues(
    block: &[Line<'_>],
    idx: usize,
    body: &str,
) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let masked = mask_markup(body);
    if let Some(pos) = standalone_se_position(&masked) {
        let tail = &body[pos + 2..];
        match classify_conditional_tail(tail) {
            ConditionalTail::Proper => {
                if !has_nested_subitem(block, idx) {
                    out.push((
                        idx,
                        "sentence ending with 'se:' without a nested subitem; nest the condition as a subitem"
                            .to_string(),
                    ));
                }
            }
            ConditionalTail::MissingColon => {
                let msg = if has_nested_subitem(block, idx) {
                    "sentence with 'se' is followed by a nested subitem but does not end with ':'"
                } else {
                    "sentence with 'se' does not end with ':' and has no nested subitem; end it with ':' and nest the condition"
                };
                out.push((idx, msg.to_string()));
            }
            ConditionalTail::Inline => out.push((
                idx,
                "sentence with 'se' continues on the same line; end it with ':' and put the condition in a subitem"
                    .to_string(),
            )),
        }
        return out;
    }

    if has_binary_sentence_connector(body) && !has_nested_subitem(block, idx) {
        out.push((
            idx,
            "sentence is a conjunction or disjunction of two sentences; split it into subitems"
                .to_string(),
        ));
    }
    out
}

fn se_then_split_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count == 0 {
            continue;
        }
        let line_body = item_body(m.rest).trim();
        if line_body.starts_with("se ") && line_body.ends_with(", então:") {
            out.push((
                idx,
                "single-condition 'se ... então' should use separate 'se:' and 'então:' items with enumerated subitems"
                    .to_string(),
            ));
            continue;
        }
        if line_body != "se:" {
            continue;
        }
        let parent_indent = item_indent(line.text).unwrap_or(0);
        let mut j = idx + 1;
        while j < block.len() && block[j].text.trim().is_empty() {
            j += 1;
        }
        if j >= block.len() {
            continue;
        }
        let child_indent = item_indent(block[j].text).unwrap_or(0);
        if child_indent <= parent_indent {
            continue;
        }

        let mut child_count = 0usize;
        let mut k = j;
        while k < block.len() {
            if block[k].text.trim().is_empty() {
                k += 1;
                continue;
            }
            let ind = item_indent(block[k].text).unwrap_or(0);
            if ind < parent_indent {
                break;
            }
            if ind == parent_indent {
                break;
            }
            if ind == child_indent {
                let m2 = marker_line(block[k].text);
                let starts_item = m2
                    .rest
                    .trim_start()
                    .chars()
                    .next()
                    .map(|c| c.is_ascii_digit() || c == '-' || c == '*')
                    .unwrap_or(false);
                if starts_item {
                    child_count += 1;
                }
            }
            k += 1;
        }
        let child_marker = marker_line(block[j].text).rest.trim_start();
        let child_is_ordered = child_marker
            .chars()
            .next()
            .map(|c| c.is_ascii_digit())
            .unwrap_or(false);
        let child_text = if child_is_ordered {
            item_body(child_marker)
        } else {
            child_marker.trim_start_matches(['-', '*']).trim_start()
        };
        if child_count == 1 {
            if has_binary_sentence_connector(child_text)
                || has_conjunction_before_formula(child_text)
            {
                out.push((
                    j,
                    "single-condition 'se:' item contains a conjunction; split the conditions into ordered subitems"
                        .to_string(),
                ));
            }
        }
        let child_body = item_body(marker_line(block[j].text).rest);
        let has_inline_then = child_body.contains(", então");
        let mut has_nested_consequence = false;
        let mut t = j + 1;
        while t < block.len() {
            if block[t].text.trim().is_empty() {
                t += 1;
                continue;
            }
            let ind = item_indent(block[t].text).unwrap_or(0);
            if ind <= parent_indent {
                break;
            }
            if ind > child_indent {
                has_nested_consequence = true;
            }
            t += 1;
        }
        let sibling_then_body = if t < block.len()
            && item_indent(block[t].text) == Some(parent_indent)
        {
            Some(item_body(marker_line(block[t].text).rest).trim().to_string())
        } else {
            None
        };
        let sibling_then = sibling_then_body
            .as_deref()
            .map(|b| b.starts_with("então "))
            .unwrap_or(false);

        if child_count == 1
            && (has_inline_then
                || sibling_then
                || (child_body.trim_end().ends_with(':') && has_nested_consequence))
        {
            out.push((
                idx,
                "single-condition 'se:' item should use separate 'se:' and 'então:' items with enumerated subitems"
                    .to_string(),
            ));
        } else if child_count > 1 && sibling_then {
            out.push((
                idx,
                "multi-condition 'se:' item should put 'então' on its own item ending with ':' and nest the consequence"
                    .to_string(),
            ));
        }

    }
    out
}

fn valendo_split_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count == 0 || !item_body(m.rest).trim_start().starts_with("valendo ") {
            continue;
        }
        let mut prev = idx;
        while prev > 0 {
            prev -= 1;
            if !block[prev].text.trim().is_empty() {
                break;
            }
        }
        if prev == idx {
            continue;
        }
        let pm = marker_line(block[prev].text);
        if pm.prefix_count == 0
            || item_indent(block[prev].text) != item_indent(line.text)
            || !item_body(pm.rest).trim_end().ends_with(':')
        {
            continue;
        }
        out.push((
            idx,
            "'valendo' continuation is split into its own item; merge it into the previous condition with ', isto é,'"
                .to_string(),
        ));
    }
    out
}

fn with_symbol_link_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut field = "";
    let mut in_code = false;
    let mut code_prefix = 0usize;
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
            in_code = true;
            code_prefix = m.prefix_count;
            continue;
        }
        if in_code {
            if m.prefix_count == code_prefix && is_braced_end(m.rest) {
                in_code = false;
            }
            continue;
        }
        if m.prefix_count == 1 && is_field_line(m.rest) {
            field = field_name(m.rest).unwrap_or("");
            continue;
        }
        if field != "with" || m.prefix_count != 1 {
            continue;
        }
        let body = item_body(m.rest);
        if body.contains(":=") && !body.contains("{{def:") {
            out.push((
                idx,
                "with symbol assignment is orphaned; add a link to the definition of the symbol/operation used"
                    .to_string(),
            ));
        }
    }
    out
}

fn uniqueness_phrase_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut in_code = false;
    let mut code_prefix = 0usize;
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
            in_code = true;
            code_prefix = m.prefix_count;
            continue;
        }
        if in_code {
            if m.prefix_count == code_prefix && is_braced_end(m.rest) {
                in_code = false;
            }
            continue;
        }
        let s = line.text;
        let lower = s.to_lowercase();
        for (needle, word_offset) in [
            ("existe um único ", "existe um ".len()),
            ("existe uma única ", "existe uma ".len()),
        ] {
            let Some(pos) = lower.find(needle) else {
                continue;
            };
            let word_pos = pos + word_offset;
            let linked = containing_link(s, word_pos).is_some();
            let has_relation = s[pos..].contains(" a menos de {{def:");
            if !linked || !has_relation {
                out.push((
                    idx,
                    "phrase 'existe um único' must link 'único' and the uniqueness relation with 'a menos de ...'"
                        .to_string(),
                ));
                break;
            }
        }
    }
    out
}

fn index_intro_concept(sub: &Path, raw: &str) -> String {
    if let Some(span) = find_globals_blocks(raw).first() {
        let ls = lines(raw);
        let block = &ls[span.start_line..=span.end_line];
        if let Some(title) = field_match(block, "title", false) {
            let t = title.value.trim();
            if !t.is_empty() && t != "home" {
                return t.to_string();
            }
        }
    }
    let name = sub
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let slug = clean_num_prefix(&name);
    slug.replace('-', " ")
}

fn index_intro_preposition(concept: &str) -> &'static str {
    let c = strip_accents(&concept.to_lowercase());
    let c = c.trim();
    let singular_s = [
        "cosmos", "topos", "caos", "onus", "virus", "corpus", "status", "habitus",
        "plus", "minus", "pais",
    ];
    if c.ends_with('s') && !singular_s.contains(&c) {
        return "de";
    }
    let masc_a = [
        "sistema", "tema", "problema", "esquema", "teorema", "lema", "axioma",
        "diagrama", "programa", "mapa", "dia", "planeta", "clima", "poema",
        "paradigma", "dilema", "sintoma", "trauma", "sofisma", "estigma",
        "emblema", "panorama", "cometa",
    ];
    if masc_a.contains(&c) {
        return "do";
    }
    if c.ends_with('a')
        || c.ends_with("gem")
        || c.ends_with("dade")
        || c.ends_with("tude")
        || c.ends_with("ice")
        || c.ends_with("ise")
        || c.ends_with("ao")
    {
        return "da";
    }
    "do"
}

fn index_intro_issue(raw: &str, sub: &Path) -> Option<(usize, String)> {
    let ls = lines(raw);
    let idx_line = ls.iter().position(|l| {
        let t = l.text.trim_start();
        t.starts_with('#')
            && strip_accents(t.trim_start_matches('#').trim()).to_lowercase() == "indice"
    })?;
    let globals = find_globals_blocks(raw);
    let in_globals = |i: usize| -> bool {
        globals
            .iter()
            .any(|sp| i >= sp.start_line && i <= sp.end_line)
    };
    let mut prose = Vec::new();
    let mut first_line = idx_line + 1;
    for i in 0..idx_line {
        if in_globals(i) {
            continue;
        }
        let t = ls[i].text.trim();
        if t.is_empty() || t.starts_with("#!") {
            continue;
        }
        if first_line == idx_line + 1 {
            first_line = i + 1;
        }
        prose.push(t);
    }
    let concept = index_intro_concept(sub, raw);
    let prep = index_intro_preposition(&concept);
    let expected_plain = format!(
        "Aqui você encontra definições ligadas ao conceito {} {}",
        prep, concept
    );
    let norm = |s: &str| -> String {
        let lower = strip_accents(s).to_lowercase();
        let cleaned: String = lower
            .chars()
            .filter(|c| *c != '_' && *c != '*' && *c != '`')
            .collect();
        cleaned
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .trim_end_matches('.')
            .to_string()
    };
    if norm(&prose.join(" ")) != norm(&expected_plain) {
        return Some((
            first_line,
            format!(
                "text before '# índice' must be 'Aqui você encontra definições ligadas ao conceito {} {}'",
                prep, concept
            ),
        ));
    }
    None
}

fn conditional_list_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count == 0 {
            continue;
        }
        let body = item_body(m.rest).trim();
        if body != "se:" && body != "então:" {
            continue;
        }
        let parent_indent = item_indent(line.text).unwrap_or(0);
        let mut j = idx + 1;
        while j < block.len() && block[j].text.trim().is_empty() {
            j += 1;
        }
        if j >= block.len() {
            continue;
        }
        let child_indent = item_indent(block[j].text).unwrap_or(0);
        if child_indent <= parent_indent {
            continue;
        }
        let mut k = j;
        while k < block.len() {
            if block[k].text.trim().is_empty() {
                k += 1;
                continue;
            }
            let mk = marker_line(block[k].text);
            if mk.prefix_count == 0 {
                break;
            }
            let ind = item_indent(block[k].text).unwrap_or(0);
            if ind <= parent_indent {
                break;
            }
            if ind == child_indent {
                let rest = mk.rest.trim_start();
                if rest.starts_with("- ") || rest.starts_with("* ") {
                    out.push((
                        k,
                        format!(
                            "items after '{}' must use an enumerated list ('1.', '2.', ...), not an unordered bullet",
                            body
                        ),
                    ));
                }
            }
            k += 1;
        }
    }
    out
}

fn entity_gender_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let singular: &[(&str, &str)] = &[
        ("o", "a"), ("um", "uma"), ("todo", "toda"), ("do", "da"),
        ("no", "na"), ("ao", "à"), ("pelo", "pela"), ("algum", "alguma"),
        ("nenhum", "nenhuma"), ("outro", "outra"), ("este", "esta"),
        ("esse", "essa"), ("aquele", "aquela"), ("deste", "desta"),
        ("desse", "dessa"), ("daquele", "daquela"), ("neste", "nesta"),
        ("nesse", "nessa"), ("naquele", "naquela"),
    ];
    let plural: &[(&str, &str)] = &[
        ("os", "as"), ("uns", "umas"), ("todos", "todas"), ("dos", "das"),
        ("nos", "nas"), ("aos", "às"), ("pelos", "pelas"), ("alguns", "algumas"),
        ("nenhuns", "nenhumas"), ("outros", "outras"), ("estes", "estas"),
        ("esses", "essas"), ("aqueles", "aquelas"), ("destes", "destas"),
        ("desses", "dessas"), ("daqueles", "daquelas"), ("nestes", "nestas"),
        ("nesses", "nessas"), ("naqueles", "naquelas"),
    ];
    for (idx, line) in block.iter().enumerate() {
        let visible = visible_text_for_expression_check(line.text).to_lowercase();
        let mut search = 0usize;
        while let Some(rel) = visible[search..].find("entidade") {
            let pos = search + rel;
            search = pos + "entidade".len();
            let before_ok = pos == 0
                || !visible[..pos]
                    .chars()
                    .last()
                    .map(|c| c.is_alphabetic() || c == '_')
                    .unwrap_or(false);
            if !before_ok {
                continue;
            }
            let plural_word = visible[search..].starts_with('s');
            let mut prefix = visible[..pos].trim_end();
            while let Some(c) = prefix.chars().last() {
                if !c.is_alphabetic() && !c.is_whitespace() && c != '_' {
                    prefix = prefix[..prefix.len() - c.len_utf8()].trim_end();
                } else {
                    break;
                }
            }
            let word: String = prefix
                .chars()
                .rev()
                .take_while(|c| c.is_alphabetic())
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            if word.is_empty() {
                continue;
            }
            let table = if plural_word { plural } else { singular };
            if let Some((_, fem)) = table.iter().find(|(masc, _)| *masc == word) {
                let noun = if plural_word { "entidades" } else { "entidade" };
                out.push((
                    idx,
                    format!(
                        "gender agreement: 'entidade' is feminine; use '{fem} {noun}' instead of '{word} {noun}'"
                    ),
                ));
            }
        }
    }
    out
}

fn expression_citation_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut in_code = false;
    for (idx, line) in block.iter().enumerate() {
        let m = marker_line(line.text);
        if m.prefix_count > 0 && is_braced_block(m.rest, "code") {
            in_code = true;
            continue;
        }
        if in_code {
            if m.prefix_count > 0 && is_braced_end(m.rest) {
                in_code = false;
            }
            continue;
        }
        let lower = line.text.to_lowercase();
        let mut search = 0usize;
        while let Some(rel) = lower[search..].find("](#expressao-") {
            let close = search + rel;
            let open = match lower[..close].rfind('[') {
                Some(p) => p,
                None => {
                    search = close + 1;
                    continue;
                }
            };
            let label = line.text[open + 1..close].trim().to_lowercase();
            let visible_prefix = visible_text_for_expression_check(&line.text[..open]);
            let vp = visible_prefix.trim_end().to_lowercase();
            if label == "expressão" && vp.ends_with(" a") {
                let before_a = vp[..vp.len() - 2].trim_end();
                let prev: String = before_a
                    .chars()
                    .rev()
                    .take_while(|c| c.is_alphabetic() || *c == '-' || *c == '_')
                    .collect::<String>()
                    .chars()
                    .rev()
                    .collect();
                let double_prep = matches!(
                    prev.as_str(),
                    "para"
                        | "sobre"
                        | "em"
                        | "de"
                        | "com"
                        | "sem"
                        | "entre"
                        | "até"
                        | "contra"
                        | "perante"
                        | "por"
                        | "a"
                        | "o"
                        | "as"
                        | "os"
                );
                let verb_like = matches!(
                    prev.as_str(),
                    "vale"
                        | "é"
                        | "são"
                        | "seja"
                        | "sendo"
                        | "era"
                        | "foi"
                        | "tem"
                        | "têm"
                        | "define"
                        | "definindo"
                        | "estabelecendo"
                        | "obtém"
                        | "obtendo"
                        | "formando"
                        | "escreve-se"
                        | "obtém-se"
                        | "tem-se"
                        | "denota-se"
                        | "define-se"
                        | "usa-se"
                        | "diz-se"
                        | "chama-se"
                        | "constituindo"
                        | "representando"
                        | "indicando"
                        | "mostrando"
                        | "usando"
                        | "aplicando"
                        | "tomando"
                        | "escolhendo"
                        | "fixando"
                        | "determinando"
                        | "produzindo"
                        | "gerando"
                        | "resultando"
                        | "chamando"
                        | "consistindo"
                        | "equivalendo"
                        | "correspondendo"
                        | "e"
                        | "ou"
                        | "que"
                        | "onde"
                        | "quando"
                        | "como"
                        | "se"
                        | "também"
                );
                if !prev.is_empty() && !double_prep && !verb_like {
                    if matches!(prev.as_str(), "relativa" | "referente" | "respeito") {
                        out.push((
                            idx,
                            format!(
                                "preposition agreement: use 'à [expressão]' instead of 'a [expressão]' after '{}'",
                                prev
                            ),
                        ));
                    } else {
                        out.push((
                            idx,
                            format!(
                                "preposition agreement: use 'na [expressão]' instead of 'a [expressão]' after '{}'",
                                prev
                            ),
                        ));
                    }
                }
            }
            let prefix = &lower[..open];
            let local = prefix;
            if let Some(pos) = local.rfind("isto é,") {
                let tail = &local[pos + "isto é,".len()..];
                if !tail.contains('.') && !tail.contains(';') {
                    let visible_tail = visible_text_for_expression_check(tail);
                    let trimmed = visible_tail.trim();
                    if !(trimmed == "vale a" || trimmed.starts_with("vale a "))
                        || label != "expressão"
                    {
                        out.push((
                            idx,
                            "expression citation after 'isto é,' must read 'isto é, vale a [expressão](#expressao-N)'"
                                .to_string(),
                        ));
                    }
                }
            }
            search = close + "](#expressao-".len();
        }
        let lower_line = line.text.to_lowercase();
        for phrase in ["isto é, a expressão", "isto é, vale a expressão"] {
            let mut psearch = 0usize;
            while let Some(rel) = lower_line[psearch..].find(phrase) {
                let pos = psearch + rel;
                let after = &lower_line[pos + phrase.len()..];
                psearch = pos + 1;
                if !after.starts_with("](#expressao-") {
                    out.push((
                        idx,
                        "expression citation after 'isto é,' must link 'expressão' to the corresponding expression and read 'isto é, vale a [expressão](#expressao-N)'"
                            .to_string(),
                    ));
                }
            }
        }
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
        let lower_value = value.to_ascii_lowercase();
        let starts_with_article = ["o ", "a ", "os ", "as ", "um ", "uma ", "uns ", "umas ", "dois ", "duas "]
            .iter()
            .any(|prefix| lower_value.starts_with(prefix));
        if !starts_with_article {
            out.push((
                idea.line_idx,
                "idea must start with an article (O/A/Um/Uma) and the defined concept".to_string(),
            ));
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

    out.extend(definition_flow_issues(block));
    out.extend(se_then_split_issues(block));
    out.extend(conditional_list_issues(block));
    out.extend(valendo_split_issues(block));
    out.extend(uniqueness_phrase_issues(block));
    out.extend(with_symbol_link_issues(block));
    out.extend(entity_gender_issues(block));
    out.extend(expression_citation_issues(block));
    out.extend(given_item_prefix_issues(block));

    out
}

fn given_item_prefix_issues(block: &[Line<'_>]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let Some(given_idx) = field_line_index(block, "given") else {
        return out;
    };
    let mut items: Vec<(usize, usize, &str)> = Vec::new();
    for (offset, line) in block.iter().enumerate().skip(given_idx + 1) {
        let m = marker_line(line.text);
        if m.prefix_count == 0 {
            continue;
        }
        if m.prefix_count == 1 && is_field_line(m.rest) {
            break;
        }
        let rest = m.rest;
        let bytes = rest.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == 0 || i >= bytes.len() || bytes[i] != b'.' {
            continue;
        }
        let indent = item_indent(line.text).unwrap_or(0);
        items.push((offset, indent, &rest[i + 1..].trim_start()));
    }
    let Some(min_indent) = items.iter().map(|(_, indent, _)| *indent).min() else {
        return out;
    };
    for (offset, indent, body) in items {
        if indent != min_indent {
            continue;
        }
        let lower = body.to_ascii_lowercase();
        if !(lower.starts_with("um ") || lower.starts_with("uma ")) {
            out.push((
                offset,
                "given item must start with 'um' or 'uma' and declare a single entity"
                    .to_string(),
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

fn simple_composition_equality(s: &str) -> bool {
    let t = s.trim();
    if !t.starts_with('(') || !t.contains("<<") {
        return false;
    }
    let split = t
        .find(" == ")
        .map(|p| (p, 4))
        .or_else(|| t.find(" is ").map(|p| (p, 4)));
    let Some((pos, len)) = split else {
        return false;
    };
    let left = t[..pos].trim();
    let right = t[pos + len..].trim();
    left.starts_with('(')
        && left.ends_with(')')
        && left.matches("<<").count() == 1
        && !right.is_empty()
        && !right
            .chars()
            .any(|c| c.is_whitespace() || c == '(' || c == ')')
}

fn idea_code_block_composition_candidates(
    def_lines: &[Line<'_>],
    def_start_line: usize,
) -> Vec<(usize, String)> {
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
        let mut j = i + 1;
        while j < idea_end {
            let m2 = marker_line(def_lines[j].text);
            if m2.prefix_count > 0 && is_braced_end(m2.rest) {
                break;
            }
            let content = code_body(def_lines[j].text);
            if simple_composition_equality(content) {
                out.push((def_start_line + j + 1, content.trim().to_string()));
            }
            j += 1;
        }
        i = j + 1;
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


struct PesquisaSection {
    name: String,
    heading_line: usize,
    start_line: usize,
    end_line: usize,
}

fn pesquisa_section_name(raw: &str) -> String {
    let lower = raw.trim().to_lowercase();
    let plain = strip_accents(&lower);
    plain
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn pesquisa_sections(ls: &[Line<'_>]) -> Vec<PesquisaSection> {
    let mut heads: Vec<(String, usize)> = Vec::new();
    for (idx, line) in ls.iter().enumerate() {
        let t = line.text.trim_start();
        if t.starts_with('#') && !t.starts_with("#!") {
            let rest = t.trim_start_matches('#').trim();
            let name = pesquisa_section_name(rest);
            if !name.is_empty() {
                heads.push((name, idx));
            }
        }
    }
    let mut out = Vec::new();
    for (i, (name, line_idx)) in heads.iter().enumerate() {
        let end_line = heads.get(i + 1).map(|(_, n)| *n).unwrap_or(ls.len());
        out.push(PesquisaSection {
            name: name.clone(),
            heading_line: *line_idx,
            start_line: *line_idx + 1,
            end_line,
        });
    }
    out
}

fn pesquisa_section<'a>(sections: &'a [PesquisaSection], name: &str) -> Option<&'a PesquisaSection> {
    sections.iter().find(|s| s.name == name)
}

fn pesquisa_expected_context(wf: &Path, content_root: Option<&Path>) -> Option<String> {
    let root = content_root?;
    let rel = wf.strip_prefix(root).ok()?;
    let mut comps = rel.components();
    let first = comps.next()?.as_os_str().to_string_lossy();
    if clean_num_prefix(&first) != "pesquisa" {
        return None;
    }
    let area = comps.next()?.as_os_str().to_string_lossy();
    let area = clean_num_prefix(&area).to_lowercase();
    Some(format!("pesquisa/{}", norm_ctx(&area).to_lowercase()))
}

fn pesquisa_context_matches(actual: &str, expected: &str) -> bool {
    let actual = norm_ctx(actual).to_lowercase();
    let expected = expected.to_lowercase();
    actual == expected || actual.starts_with(&format!("{}/", expected))
}

fn pesquisa_split_props(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in s.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            }
            cur.push(ch);
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            cur.push(ch);
        } else if ch == ',' {
            let t = cur.trim();
            if !t.is_empty() {
                out.push(t.to_string());
            }
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    let t = cur.trim();
    if !t.is_empty() {
        out.push(t.to_string());
    }
    out
}

fn pesquisa_strip_quotes(s: &str) -> &str {
    let t = s.trim();
    if t.len() >= 2 {
        let b = t.as_bytes();
        if (b[0] == b'"' && b[b.len() - 1] == b'"')
            || (b[0] == b'\'' && b[b.len() - 1] == b'\'')
        {
            return t[1..t.len() - 1].trim();
        }
    }
    t
}

fn pesquisa_parse_node(rest: &str) -> Result<(String, f64, f64), String> {
    let body = rest
        .strip_prefix("node:")
        .ok_or_else(|| "invalid node line".to_string())?;
    let tokens = pesquisa_split_props(body);
    if tokens.is_empty() {
        return Err("empty node declaration".to_string());
    }
    let id = pesquisa_strip_quotes(&tokens[0]).to_string();
    if id.is_empty() {
        return Err("node without identifier".to_string());
    }
    let mut x = 0.0f64;
    let mut y = 0.0f64;
    let mut x_set = false;
    let mut y_set = false;
    for tok in tokens.iter().skip(1) {
        if let Some((k, v)) = tok.split_once('=') {
            let key = k.trim();
            let val = pesquisa_strip_quotes(v);
            match key {
                "x" => {
                    x = val
                        .parse::<f64>()
                        .map_err(|_| format!("invalid x coordinate '{}' on node '{}'", val, id))?;
                    x_set = true;
                }
                "y" => {
                    y = val
                        .parse::<f64>()
                        .map_err(|_| format!("invalid y coordinate '{}' on node '{}'", val, id))?;
                    y_set = true;
                }
                _ => {}
            }
        } else {
            let clean = pesquisa_strip_quotes(tok);
            if let Ok(num) = clean.parse::<f64>() {
                if !x_set {
                    x = num;
                    x_set = true;
                } else if !y_set {
                    y = num;
                    y_set = true;
                }
            }
        }
    }
    Ok((id, x, y))
}

fn pesquisa_parse_arrow(rest: &str) -> Result<(String, String, String), String> {
    let (cmd, body) = if let Some(b) = rest.strip_prefix("2-arrow:") {
        ("2-arrow", b)
    } else if let Some(b) = rest.strip_prefix("arrow:") {
        ("arrow", b)
    } else {
        return Err("invalid arrow line".to_string());
    };
    let tokens = pesquisa_split_props(body);
    let mut positional: Vec<String> = Vec::new();
    let mut src = String::new();
    let mut tgt = String::new();
    let mut label = String::new();
    for tok in &tokens {
        if let Some((k, v)) = tok.split_once('=') {
            let key = k.trim();
            let val = pesquisa_strip_quotes(v);
            match key {
                "source" | "s" => src = val.to_string(),
                "target" | "t" => tgt = val.to_string(),
                "label" => {
                    let mut v = val;
                    if let Some(s) = v.strip_prefix('^') {
                        v = s;
                    } else if let Some(s) = v.strip_prefix('_') {
                        v = s;
                    }
                    label = pesquisa_strip_quotes(v).to_string();
                }
                _ => {}
            }
        } else {
            positional.push(pesquisa_strip_quotes(tok).to_string());
        }
    }
    if src.is_empty() || tgt.is_empty() {
        if positional.len() >= 3 {
            if src.is_empty() {
                src = positional[1].clone();
            }
            if tgt.is_empty() {
                tgt = positional[2].clone();
            }
        } else if positional.len() == 2 {
            if src.is_empty() {
                src = positional[0].clone();
            }
            if tgt.is_empty() {
                tgt = positional[1].clone();
            }
        }
    }
    if src.is_empty() || tgt.is_empty() {
        return Err(format!("{} without valid source/target", cmd));
    }
    if label.is_empty() {
        return Err(format!("arrow ({} -> {}) without label", src, tgt));
    }
    Ok((src, tgt, label))
}

fn pesquisa_tokens(s: &str) -> Vec<String> {
    const STOP: &[&str] = &[
        "a", "as", "o", "os", "um", "uma", "uns", "umas", "de", "da", "do",
        "das", "dos", "e", "em", "no", "na", "nos", "nas", "ao", "aos", "para",
        "por", "que", "se", "ou", "como", "entre", "sobre",
    ];
    let lower = strip_accents(&s.to_lowercase());
    let mut out = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut Vec<String>| {
        if cur.is_empty() {
            return;
        }
        let raw = std::mem::take(cur);
        if !STOP.contains(&raw.as_str()) {
            out.push(pesquisa_singularize(&raw));
        }
    };
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch);
        } else {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out
}

fn pesquisa_singularize(w: &str) -> String {
    if w.len() <= 3 {
        return w.to_string();
    }
    if let Some(stem) = w.strip_suffix("oes") {
        return format!("{}ao", stem);
    }
    if let Some(stem) = w.strip_suffix("aes") {
        return format!("{}ao", stem);
    }
    if let Some(stem) = w.strip_suffix("ais") {
        return format!("{}al", stem);
    }
    if let Some(stem) = w.strip_suffix("eis") {
        return format!("{}el", stem);
    }
    if let Some(stem) = w.strip_suffix("ois") {
        return format!("{}ol", stem);
    }
    if let Some(stem) = w.strip_suffix("uis") {
        return format!("{}ul", stem);
    }
    if let Some(stem) = w.strip_suffix("ns") {
        return format!("{}m", stem);
    }
    if w.ends_with('s') && !w.ends_with("ss") {
        return w[..w.len() - 1].to_string();
    }
    w.to_string()
}

fn pesquisa_visible_text(line: &str) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    let chars: Vec<char> = line.chars().collect();
    let mut in_code = false;
    let mut in_math = false;
    while i < chars.len() {
        let ch = chars[i];
        if ch == '`' {
            in_code = !in_code;
            i += 1;
            continue;
        }
        if in_code {
            i += 1;
            continue;
        }
        if ch == '$' {
            in_math = !in_math;
            i += 1;
            continue;
        }
        if in_math {
            i += 1;
            continue;
        }
        if i + 1 < chars.len() && ch == '{' && chars[i + 1] == '{' {
            let mut j = i + 2;
            while j + 1 < chars.len() {
                if chars[j] == '}' && chars[j + 1] == '}' {
                    j += 2;
                    break;
                }
                j += 1;
            }
            out.push(' ');
            i = j;
            continue;
        }
        if ch == '[' {
            if let Some(close_rel) = chars[i + 1..].iter().position(|&c| c == ']') {
                let close = i + 1 + close_rel;
                if close + 1 < chars.len() && chars[close + 1] == '(' {
                    if let Some(end_rel) = chars[close + 2..].iter().position(|&c| c == ')') {
                        out.push(' ');
                        i = close + 2 + end_rel + 1;
                        continue;
                    }
                }
            }
        }
        if ch == '_' || ch == '*' {
            out.push(' ');
            i += 1;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    out
}

fn pesquisa_block_ranges(raw: &str) -> Vec<BlockSpan> {
    let all = lines(raw);
    let mut out = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (idx, line) in all.iter().enumerate() {
        if let Some(tag) = parse_block_tag(line.text, false) {
            if tag.name == "end" {
                if let Some(start) = stack.pop() {
                    if stack.is_empty() {
                        out.push(BlockSpan { start_line: start, end_line: idx });
                    }
                }
            } else {
                stack.push(idx);
            }
        }
    }
    out
}

fn pesquisa_collect_def_links(raw: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    let mut pos = 0usize;
    while let Some(rel) = raw[pos..].find("{{") {
        let start = pos + rel;
        let after = start + 2;
        let Some(end_rel) = raw[after..].find("}}") else {
            break;
        };
        let inner = raw[after..after + end_rel].trim();
        if let Some(rest) = inner.strip_prefix("def:") {
            if let Some((target, _)) = rest.split_once(':') {
                let target = target.trim();
                if let Some((ctx, term)) = target.split_once('.') {
                    out.insert(format!(
                        "{}.{}",
                        norm_ctx(ctx).to_lowercase(),
                        norm_slug(term).to_lowercase()
                    ));
                } else {
                    out.insert(target.to_string());
                }
            }
        }
        pos = after + end_rel + 2;
    }
    out
}

fn pesquisa_missing_link_issues(
    wf: &Path,
    raw: &str,
    def_index: &TermIndex,
    rel: &str,
) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    const GENERIC_SINGLE: &[&str] = &[
        "aberto", "abstrata", "associativa", "axioma", "base", "cadeia", "caso",
        "categoria", "caminho", "classe", "classica", "combinador", "composicao",
        "comutativa", "conexao", "cone", "conjunto", "contexto", "continuo",
        "cobertura", "derivacao", "diagrama", "diferente", "direita", "discreto",
        "distributividade", "dominio", "dual", "elemento", "espaco", "estrutura",
        "estrita", "existencia", "extensao", "familia", "fechado", "finita",
        "finito", "fechada", "funcional", "funcao", "geral", "gramatica", "grau",
        "hipotese", "igual", "imagem", "infinita", "infinito", "interpretacao",
        "involucao", "isomorfismo", "iterada", "linguagem", "linear", "linha",
        "livre", "logica", "maior", "maximo", "medida", "menor", "minimo",
        "modelo", "modulo", "modo", "morfismo", "negativo", "nivel", "nucleo",
        "numero", "objeto", "operacao", "oposta", "ordem", "parte", "ponto",
        "positivo", "primeiro", "processo", "produto", "propriedade", "propria",
        "proprio", "prova", "quantidade", "relacao", "restricao", "resultado",
        "segundo", "sentido", "sequencia", "simples", "sistema", "soma",
        "subtracao", "tamanho", "teoria", "termo", "terceiro", "texto", "tipo",
        "todo", "triangulo", "trivial", "ultimo", "universal", "universo",
        "unitaria", "unitario", "valor", "variavel", "vazio", "esquerda",
    ];
    let page_links = pesquisa_collect_def_links(raw);
    let mut term_sequences: HashMap<Vec<String>, Vec<usize>> = HashMap::new();
    for (idx, entry) in def_index.entries.iter().enumerate() {
        let toks = pesquisa_tokens(&entry.term);
        if toks.is_empty() || toks.iter().all(|t| t.len() <= 1) {
            continue;
        }
        if toks.len() == 1 && GENERIC_SINGLE.contains(&toks[0].as_str()) {
            continue;
        }
        term_sequences.entry(toks).or_default().push(idx);
    }
    if term_sequences.is_empty() {
        return out;
    }
    let max_ngram = term_sequences.keys().map(|k| k.len()).max().unwrap_or(1);
    let mut reported: HashSet<Vec<String>> = HashSet::new();
    let all_lines = lines(raw);
    let blocks = pesquisa_block_ranges(raw);
    let in_block = |idx: usize| blocks.iter().any(|b| idx >= b.start_line && idx <= b.end_line);
    for (line_idx, line) in all_lines.iter().enumerate() {
        if in_block(line_idx) {
            continue;
        }
        let t = line.text.trim_start();
        if t.is_empty() || t.starts_with('#') || t.starts_with("::") || t.starts_with("{{") {
            continue;
        }
        let visible = pesquisa_visible_text(&line.text);
        let toks = pesquisa_tokens(&visible);
        if toks.is_empty() {
            continue;
        }
        for start in 0..toks.len() {
            for n in 1..=max_ngram {
                if start + n > toks.len() {
                    break;
                }
                let key = toks[start..start + n].to_vec();
                let Some(ids) = term_sequences.get(&key) else {
                    continue;
                };
                if reported.contains(&key) {
                    continue;
                }
                let linked = ids.iter().any(|&id| {
                    let entry = &def_index.entries[id];
                    page_links.iter().any(|l| {
                        l == &entry.reference
                            || def_index.resolves_to(l, &entry.reference)
                            || def_index.resolves_to(&entry.reference, l)
                    })
                });
                if linked {
                    continue;
                }
                let entry = &def_index.entries[ids[0]];
                reported.insert(key);
                out.push((
                    rel.to_string(),
                    line_idx + 1,
                    format!(
                        "unlinked concept '{}' (link it to {})",
                        entry.term, entry.reference
                    ),
                ));
            }
        }
    }
    let _ = wf;
    out
}

fn pesquisa_diagram_issues(
    raw: &str,
    rel: &str,
    expected_ctx: Option<&str>,
) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    let all = lines(raw);
    let mut seen_ids: HashSet<String> = HashSet::new();
    for span in find_blocks(raw, "diagram") {
        let block = &all[span.start_line..=span.end_line];
        let lno = span.start_line + 1;
        let ctx = field_match(block, "__context__", true);
        let id = field_match(block, "__id__", true);
        let cap = field_match(block, "caption", true);
        if ctx.is_none() {
            out.push((rel.to_string(), lno, "diagram missing __context__".to_string()));
        }
        if let (Some(c), Some(exp)) = (ctx.as_ref(), expected_ctx) {
            if !pesquisa_context_matches(&c.value, exp) {
                out.push((
                    rel.to_string(),
                    lno + c.line_idx,
                    format!(
                        "diagram __context__ '{}' mismatches page context (expected '{}')",
                        c.value, exp
                    ),
                ));
            }
        }
        if let Some(i) = id.as_ref() {
            let key = format!("{}:{}", ctx.as_ref().map(|c| c.value.as_str()).unwrap_or(""), i.value);
            if !seen_ids.insert(key) {
                out.push((
                    rel.to_string(),
                    lno + i.line_idx,
                    format!("duplicate diagram id '{}' on page", i.value),
                ));
            }
        } else {
            out.push((rel.to_string(), lno, "diagram missing __id__".to_string()));
        }
        if cap.is_none() {
            out.push((rel.to_string(), lno, "diagram missing caption".to_string()));
        }
        let mut node_ids: HashSet<String> = HashSet::new();
        for line in block {
            let m = marker_line(line.text);
            if m.prefix_count == 0 {
                continue;
            }
            if m.rest.starts_with("node:") {
                match pesquisa_parse_node(m.rest) {
                    Ok((nid, _, _)) => {
                        if !node_ids.insert(nid.clone()) {
                            out.push((
                                rel.to_string(),
                                lno,
                                format!("duplicate diagram node '{}'", nid),
                            ));
                        }
                    }
                    Err(msg) => out.push((rel.to_string(), lno, msg)),
                }
            }
        }
        for line in block {
            let m = marker_line(line.text);
            if m.prefix_count == 0 {
                continue;
            }
            if m.rest.starts_with("arrow:") || m.rest.starts_with("2-arrow:") {
                match pesquisa_parse_arrow(m.rest) {
                    Ok((src, tgt, _)) => {
                        if !node_ids.contains(&src) || !node_ids.contains(&tgt) {
                            out.push((
                                rel.to_string(),
                                lno,
                                format!(
                                    "arrow references unknown node ({} -> {})",
                                    src, tgt
                                ),
                            ));
                        }
                    }
                    Err(msg) => out.push((rel.to_string(), lno, msg)),
                }
            }
        }
    }
    out
}

fn pesquisa_ref_issues(
    raw: &str,
    rel: &str,
    section: Option<&PesquisaSection>,
    expected_ctx: Option<&str>,
) -> Vec<(String, usize, String)> {
    let mut out = Vec::new();
    let all = lines(raw);
    for span in find_blocks(raw, "ref") {
        if let Some(sec) = section {
            if span.start_line < sec.start_line || span.start_line >= sec.end_line {
                continue;
            }
        }
        let block = &all[span.start_line..=span.end_line];
        let lno = span.start_line + 1;
        let ctx = field_match(block, "__context__", true);
        let title = field_match(block, "ref", true).or_else(|| field_match(block, "title", true));
        let authors = field_match(block, "authors", true)
            .or_else(|| field_match(block, "author", true));
        let date = field_match(block, "date", true).or_else(|| field_match(block, "year", true));
        let desc = field_match(block, "desc", true).or_else(|| field_match(block, "abstract", true));
        let links = field_match(block, "links", true);
        if ctx.is_none() {
            out.push((rel.to_string(), lno, "block.ref missing __context__".to_string()));
        }
        if let (Some(c), Some(exp)) = (ctx.as_ref(), expected_ctx) {
            if !pesquisa_context_matches(&c.value, exp) {
                out.push((
                    rel.to_string(),
                    lno + c.line_idx,
                    format!(
                        "block.ref __context__ '{}' mismatches page context (expected '{}')",
                        c.value, exp
                    ),
                ));
            }
        }
        if title.is_none() {
            out.push((rel.to_string(), lno, "block.ref missing title (ref:)".to_string()));
        }
        if authors.is_none() {
            out.push((rel.to_string(), lno, "block.ref missing authors".to_string()));
        }
        if date.is_none() {
            out.push((rel.to_string(), lno, "block.ref missing year (date:)".to_string()));
        } else if let Some(d) = date.as_ref() {
            let has_year = d.value.chars().collect::<Vec<_>>().windows(4).any(|w| {
                w.iter().all(|c| c.is_ascii_digit())
            });
            if !has_year {
                out.push((
                    rel.to_string(),
                    lno + d.line_idx,
                    format!("block.ref date '{}' has no four-digit year", d.value),
                ));
            }
        }
        if desc.is_none() {
            out.push((rel.to_string(), lno, "block.ref missing abstract (desc:)".to_string()));
        }
        match links {
            None => out.push((rel.to_string(), lno, "block.ref missing links".to_string())),
            Some(l) => {
                if !l.value.contains("](") {
                    out.push((
                        rel.to_string(),
                        lno + l.line_idx,
                        "block.ref links has no [label](url) entry".to_string(),
                    ));
                }
            }
        }
    }
    out
}

fn pesquisa_defs_root(
    content_root: Option<&Path>,
    defs_root: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(r) = defs_root {
        return Some(r.to_path_buf());
    }
    let root = content_root?;
    let rd = fs::read_dir(root).ok()?;
    for entry in rd.flatten() {
        let path = entry.path();
        if path.is_dir() && clean_num_prefix(&entry.file_name().to_string_lossy()) == "defs" {
            return Some(path);
        }
    }
    None
}

fn pesquisa_pages_issues(
    wikis: &[PathBuf],
    is_single_file: bool,
    check_root: &Path,
    target: &Path,
    content_root: Option<&Path>,
    defs_root: Option<&Path>,
) -> (
    Vec<(String, usize, String)>,
    Vec<(String, usize, String)>,
    Vec<(String, usize, String)>,
    Vec<(String, usize, String)>,
    Vec<(String, usize, String)>,
) {
    let resolved_defs_root = pesquisa_defs_root(content_root, defs_root);
    let def_wikis = resolved_defs_root
        .as_deref()
        .map(walk_wikis)
        .unwrap_or_default();
    let def_index = build_term_index(&def_wikis);
    let mut link_issues = Vec::new();
    let mut section_issues = Vec::new();
    let mut block_issues = Vec::new();
    let mut ref_issues = Vec::new();
    let mut diagram_issues = Vec::new();
    let required = [
        ("apresentacao", "apresentação"),
        ("motivacao", "motivação"),
        ("intuicao", "intuição"),
        ("trabalhos", "trabalhos"),
    ];
    for wf in wikis {
        if is_skipped_doc(wf, is_single_file) {
            continue;
        }
        let rel = display_path(wf, check_root, target, is_single_file);
        let raw = read_text(wf);
        let ls = lines(&raw);
        let sections = pesquisa_sections(&ls);
        let mut last_pos: Option<(String, usize)> = None;
        for (name, label) in required {
            match pesquisa_section(&sections, name) {
                None => section_issues.push((
                    rel.clone(),
                    1,
                    format!("missing required section '# {}'", label),
                )),
                Some(sec) => {
                    if let Some((prev_name, prev_heading)) = last_pos.as_ref() {
                        if sec.heading_line < *prev_heading {
                            section_issues.push((
                                rel.clone(),
                                sec.heading_line + 1,
                                format!(
                                    "section '# {}' should appear after '# {}'",
                                    label, prev_name
                                ),
                            ));
                        }
                    }
                    last_pos = Some((label.to_string(), sec.heading_line));
                }
            }
        }
        let expected_ctx = pesquisa_expected_context(wf, content_root);
        if expected_ctx.is_none() && !is_single_file && content_root.is_some() {
            continue;
        }
        let pres = pesquisa_section(&sections, "apresentacao");
        let research_blocks = find_blocks(&raw, "research");
        let research_in_pres: Vec<BlockSpan> = research_blocks
            .iter()
            .filter(|b| {
                pres.map(|sec| b.start_line >= sec.start_line && b.start_line < sec.end_line)
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        if research_in_pres.is_empty() {
            block_issues.push((
                rel.clone(),
                pres.map(|s| s.heading_line + 1).unwrap_or(1),
                "missing {{ block.research }} inside '# apresentação'".to_string(),
            ));
        }
        for span in &research_in_pres {
            let block = &ls[span.start_line..=span.end_line];
            let lno = span.start_line + 1;
            let ctx = field_match(block, "__context__", true);
            let title = field_match(block, "title", true);
            let desc = field_match(block, "desc", true);
            if ctx.is_none() {
                block_issues.push((rel.clone(), lno, "block.research missing __context__".to_string()));
            }
            if let (Some(c), Some(exp)) = (ctx.as_ref(), expected_ctx.as_deref()) {
                if !pesquisa_context_matches(&c.value, exp) {
                    block_issues.push((
                        rel.clone(),
                        lno + c.line_idx,
                        format!(
                            "block.research __context__ '{}' mismatches page context (expected '{}')",
                            c.value, exp
                        ),
                    ));
                }
            }
            if title.is_none() {
                block_issues.push((rel.clone(), lno, "block.research missing title".to_string()));
            }
            if desc.is_none() {
                block_issues.push((rel.clone(), lno, "block.research missing desc".to_string()));
            }
            let has_papers_field = block.iter().any(|line| {
                let m = marker_line(line.text);
                m.prefix_count >= 1 && m.rest.trim_start().starts_with("papers:")
            });
            if has_papers_field {
                block_issues.push((
                    rel.clone(),
                    lno,
                    "block.research should not contain a papers: field (use # trabalhos with block.ref)".to_string(),
                ));
            }
        }
        let works = pesquisa_section(&sections, "trabalhos");
        ref_issues.extend(pesquisa_ref_issues(
            &raw,
            &rel,
            works,
            expected_ctx.as_deref(),
        ));
        diagram_issues.extend(pesquisa_diagram_issues(
            &raw,
            &rel,
            expected_ctx.as_deref(),
        ));
        link_issues.extend(pesquisa_missing_link_issues(
            wf,
            &raw,
            &def_index,
            &rel,
        ));
    }
    (link_issues, section_issues, block_issues, ref_issues, diagram_issues)
}

pub fn run(mode: &str, target: &Path, max_len: usize, offline: bool) -> i32 {
    let mode = if mode == "url" { "urls" } else { mode };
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
    if mode == "doi" {
        println!("Check mode: {} | Target: {}", mode, target.display());
        return crate::doi::run(&wikis, &check_root, &target, is_single_file, offline);
    }
    if mode == "urls" {
        println!("Check mode: {} | Target: {}", mode, target.display());
        return crate::urls::run(&wikis, &check_root, &target, is_single_file, offline);
    }
    let term_index = build_term_index(&wikis);

    let mut broken_refs: Vec<(String, usize, String, String)> = Vec::new();
    let mut index_issues: Vec<(String, usize, String)> = Vec::new();
    let mut syntax_issues: Vec<(String, usize, String)> = Vec::new();
    let mut long_inline_exprs: Vec<(String, usize, usize, String)> = Vec::new();
    let mut diagram_issues: Vec<(String, usize, String)> = Vec::new();
    let mut diagram_candidates: Vec<(String, usize, String)> = Vec::new();
    let mut skill_issues: Vec<(String, usize, String)> = Vec::new();
    let mut term_issues: Vec<(String, usize, String)> = Vec::new();
    let mut idea_vocab_issues: Vec<(String, usize, String)> = Vec::new();
    let mut idea_link_issues: Vec<(String, usize, String)> = Vec::new();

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
                .unwrap_or(false)
                || content_root
                    .as_ref()
                    .and_then(|root| sub.strip_prefix(root).ok())
                    .map(|rel| {
                        let mut comps = rel.components();
                        let Some(first) = comps.next() else {
                            return false;
                        };
                        clean_num_prefix(&first.as_os_str().to_string_lossy()) == "defs"
                            && comps.next().is_some()
                    })
                    .unwrap_or(false);
            if in_defs {
                if let Some((lno, msg)) = index_intro_issue(&idx_txt, &sub) {
                    index_issues.push((disp.clone(), lno, msg));
                }
            }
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

    if mode == "idea" {
        for wf in &wikis {
            if is_skipped_doc(wf, is_single_file) {
                continue;
            }
            let rel = display_path(wf, &check_root, &target, is_single_file);
            let raw = read_text(wf);
            let ls = lines(&raw);
            for span in find_def_blocks(&raw) {
                let block = &ls[span.start_line..=span.end_line];
                for (idx, msg) in idea_vocabulary_issues(block) {
                    idea_vocab_issues.push((
                        rel.clone(),
                        span.start_line + idx + 1,
                        msg,
                    ));
                }
                for (idx, msg) in idea_link_semantic_issues(block, &term_index) {
                    idea_link_issues.push((
                        rel.clone(),
                        span.start_line + idx + 1,
                        msg,
                    ));
                }
            }
        }
        println!("Idea vocabulary issues: {}", idea_vocab_issues.len());
        for (rel, lno, msg) in &idea_vocab_issues {
            println!("  [idea] {}:{} -> {}", rel, lno, msg);
        }
        println!("Idea link issues: {}", idea_link_issues.len());
        for (rel, lno, msg) in &idea_link_issues {
            println!("  [idea-link] {}:{} -> {}", rel, lno, msg);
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
                for (idx, msg) in idea_reference_issues(block, &term_index) {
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
                    for (lno, msg) in
                        idea_code_block_composition_candidates(&def_lines, def_start_line)
                    {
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

    let mut pesquisa_issue_total = 0usize;
    if mode == "pesquisa" || mode == "all" {
        let (link_issues, section_issues, block_issues, ref_issues, p_diagram_issues) =
            pesquisa_pages_issues(
                &wikis,
                is_single_file,
                &check_root,
                &target,
                content_root.as_deref(),
                defs_root.as_deref(),
            );
        println!("Missing links: {}", link_issues.len());
        for (rel, lno, msg) in &link_issues {
            println!("  [pesquisa-link] {}:{} -> {}", rel, lno, msg);
        }
        println!("Section issues: {}", section_issues.len());
        for (rel, lno, msg) in &section_issues {
            println!("  [pesquisa-section] {}:{} -> {}", rel, lno, msg);
        }
        println!("Research block issues: {}", block_issues.len());
        for (rel, lno, msg) in &block_issues {
            println!("  [pesquisa-block] {}:{} -> {}", rel, lno, msg);
        }
        println!("Work reference issues: {}", ref_issues.len());
        for (rel, lno, msg) in &ref_issues {
            println!("  [pesquisa-ref] {}:{} -> {}", rel, lno, msg);
        }
        println!("Pesquisa diagram issues: {}", p_diagram_issues.len());
        for (rel, lno, msg) in &p_diagram_issues {
            println!("  [pesquisa-diagram] {}:{} -> {}", rel, lno, msg);
        }
        pesquisa_issue_total = link_issues.len()
            + section_issues.len()
            + block_issues.len()
            + ref_issues.len()
            + p_diagram_issues.len();
    }

    let issues = !broken_refs.is_empty()
        || !index_issues.is_empty()
        || !syntax_issues.is_empty()
        || !skill_issues.is_empty()
        || !term_issues.is_empty()
        || !idea_vocab_issues.is_empty()
        || !idea_link_issues.is_empty()
        || !long_inline_exprs.is_empty()
        || !diagram_issues.is_empty()
        || !diagram_candidates.is_empty()
        || pesquisa_issue_total > 0;
    if issues {
        1
    } else {
        0
    }
}
