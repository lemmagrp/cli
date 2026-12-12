use crate::model::*;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

fn excerpt(text: &str) -> String {
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() > 120 {
        format!(
            "{}\n... ({} more lines)",
            lines[..120].join("\n"),
            lines.len() - 120
        )
    } else {
        text.to_string()
    }
}

fn prompt_catalog_root(target: &Path) -> std::path::PathBuf {
    let cur = if target.is_dir() {
        target.to_path_buf()
    } else {
        target.parent().unwrap_or(target).to_path_buf()
    };
    for anc in ancestors_inclusive(&cur) {
        if anc.file_name().map(|n| n == "defs").unwrap_or(false) || anc.join("defs").is_dir() {
            let d = anc.join("defs");
            return if d.is_dir() { canonical(&d) } else { anc };
        }
        if anc.file_name().map(|n| n == "content").unwrap_or(false) {
            return anc;
        }
    }
    cur
}

fn def_context_terms(cat_dir: &Path) -> HashMap<String, HashSet<String>> {
    let mut ctx_terms: HashMap<String, HashSet<String>> = HashMap::new();
    for wf in walk_wikis(cat_dir) {
        let txt = read_text(&wf);
        let ls = lines(&txt);
        for span in find_def_blocks(&txt) {
            let block = &ls[span.start_line..=span.end_line];
            let Some(ctx) = field_match(block, "__context__", false) else {
                continue;
            };
            let Some(term) = field_match(block, "term", false) else {
                continue;
            };
            ctx_terms
                .entry(norm_ctx(&ctx.value))
                .or_default()
                .insert(norm_slug(&term.value));
        }
    }
    ctx_terms
}

pub fn prompt_code(target: &Path, max_len: usize, check_out: &Path, prompt_path: &Path) -> i32 {
    let target = canonical(target);
    let check_text = read_text(check_out);
    let check_excerpt = excerpt(check_text.trim());

    let prompt = r#"Edit the .wiki file(s) at '@@TARGET@@' to eliminate inline backticked expressions longer than @@MAX@@ characters reported below.

STRICT PORTUGUESE & SYNTAX RULES:
1. FORBIDDEN PHRASES: NEVER use meta-references like "a expressão abaixo", "na expressão abaixo", "em a expressão abaixo", "conforme abaixo", "a seguir", or "acima". Never do blind find-and-replace inside prepositions ("em `X`" -> NEVER "em a ...").
2. NEVER strip backticks around mathematical expressions while leaving raw symbols in prose.
3. NEVER put list numbers or bullets on block tags (WRONG: `:: 1. {{ block.code }}`; RIGHT: `:: {{ block.code }}` ... `:: {{ block.end }}`).
4. PREFERRED STRATEGY A (Decompose inline in natural Portuguese prose):
   Break a long inline formula into smaller backticked pieces (each <= @@MAX@@ chars) connected by fluent mathematical Portuguese, or introduce an auxiliary symbol.
   - BAD (too long): `Quando `LBound[R](Union(Unit[p], Unit[q])) == Empty`, diz-se que `p` e `q` são incompatíveis.`
   - GOOD: `Quando `S := Union(Unit[p], Unit[q])` satisfaz `LBound[R](S) == Empty`, diz-se que `p` e `q` são incompatíveis.`
   - BAD (too long): `pertence a `Sub(set(Prod(Union(coll(Name_P[b]), b in coll(Seg[O](a))), coll(A))))`.`
   - GOOD: `pertence a `Sub(set(Prod(U, coll(A))))`, onde `U := Union(coll(Name_P[b]), b in coll(Seg[O](a)))` (if still > @@MAX@@, put the definition of `U` in a `block.code` at the end of the sentence).`
5. STRATEGY B (Use `block.code` at the end of a complete clause):
   End the Portuguese clause naturally with a colon using formal mathematical transitions (`..., valendo:`, `..., isto é:`, `..., dada por:`, `..., satisfazendo:`), then place `:: {{ block.code }}` on the very next line:
   :: 1. Dois elementos `p` e `q` são incompatíveis quando a subcoleção das cotas inferiores comuns é vazia, isto é:
   :: {{ block.code }}
   :: LBound[R](Union(Unit[p], Unit[q])) == Empty
   :: {{ block.end }}
6. Read the entire modified sentence from start to finish to verify flawless Portuguese grammar, preposition contractions (`na`, `da`, `pela`), and preservation of all `{{def:...}}` links.
7. Do NOT run `lemma` commands; inspect and edit the target .wiki file(s) directly.

Diagnostic from `lemma site check code --max @@MAX@@`:
@@CHECK@@
"#;
    let prompt = prompt
        .replace("@@TARGET@@", &target.to_string_lossy())
        .replace("@@MAX@@", &max_len.to_string())
        .replace("@@CHECK@@", &check_excerpt);
    write_text(prompt_path, &prompt);
    0
}

pub fn prompt_links(target: &Path, check_out: &Path, prompt_path: &Path) -> i32 {
    let target = canonical(target);
    let check_text = read_text(check_out);
    let cat_dir = prompt_catalog_root(&target);
    let ctx_terms = def_context_terms(&cat_dir);

    let mut contexts: Vec<String> = ctx_terms.keys().cloned().collect();
    contexts.sort();
    let mut ctx_lines: Vec<String> = Vec::new();
    for c in contexts.into_iter().take(80) {
        let mut slugs: Vec<String> = unique_sorted(ctx_terms.get(&c).unwrap());
        slugs.truncate(25);
        ctx_lines.push(format!("- {}: {}", c, slugs.join(", ")));
    }
    let ctx_summary = if ctx_lines.is_empty() {
        "(none)".to_string()
    } else {
        ctx_lines.join("\n")
    };
    let check_excerpt = excerpt(check_text.trim());

    let prompt = r#"Edit the .wiki file(s) at '@@TARGET@@' to fix the broken {{def:...}} and {{diagram:...}} references listed below.
Do NOT run `lemma` commands; inspect and edit the target .wiki file(s) directly.
Preserve labels (:label), file formatting, and existing definitions. Infer the closest valid definition or diagram target when a reference is broken or moved.

Broken references report:
@@CHECK@@

Available contexts and slugs in repository (@@CATALOG@@):
@@CONTEXTS@@
"#;
    let prompt = prompt
        .replace("@@TARGET@@", &target.to_string_lossy())
        .replace("@@CHECK@@", &check_excerpt)
        .replace("@@CATALOG@@", &cat_dir.to_string_lossy())
        .replace("@@CONTEXTS@@", &ctx_summary);
    write_text(prompt_path, &prompt);
    0
}

pub fn prompt_diagram(target: &Path, check_out: &Path, prompt_path: &Path) -> i32 {
    let target = canonical(target);
    let check_text = read_text(check_out);
    let cat_dir = prompt_catalog_root(&target);

    let mut samples: Vec<String> = Vec::new();
    for wf in walk_wikis(&cat_dir) {
        let txt = read_text(&wf);
        let ls = lines(&txt);
        for span in find_marked_blocks(&txt, "diagram") {
            let block = block_text(&ls, &span);
            if block.contains("__context__:")
                && block.contains("__id__:")
                && block.contains("node:")
                && block.contains("arrow:")
            {
                samples.push(block);
                if samples.len() >= 2 {
                    break;
                }
            }
        }
        if samples.len() >= 2 {
            break;
        }
    }
    let sample_text = samples.join("\n\n");
    let check_excerpt = excerpt(check_text.trim());

    let prompt = r#"Edit the .wiki file(s) at '@@TARGET@@' to:
1. Fix any broken `block.diagram` blocks listed under `[diag-fix]` (ensure valid `__context__`, unique `__id__`, `caption`, non-negative integer grid `node:` coordinates, and valid `arrow:` source/target nodes with `label=`).
2. For definitions listed under `[diag-cand]`, add a clean orthogonal commutative `block.diagram` inside the corresponding `block.def`'s `:: details:` section to visually represent the relational/compositional identity, following the exact syntax of the repository examples below. Keep the inline/code statement intact or reference the diagram cleanly via `{{diagram:<context>.<id>:diagrama}}` where appropriate.
Do NOT run `lemma` commands; inspect and edit the target .wiki file(s) directly.

Diagnostic from `lemma site check diagram`:
@@CHECK@@

Reference examples of valid `block.diagram` syntax from this repository:
@@SAMPLES@@
"#;
    let prompt = prompt
        .replace("@@TARGET@@", &target.to_string_lossy())
        .replace("@@CHECK@@", &check_excerpt)
        .replace("@@SAMPLES@@", &sample_text);
    write_text(prompt_path, &prompt);
    0
}

fn strip_ansi(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '\x1b' && i + 1 < chars.len() && chars[i + 1] == '[' {
            let mut j = i + 2;
            while j < chars.len() && (chars[j].is_ascii_digit() || chars[j] == ';') {
                j += 1;
            }
            if j < chars.len() && chars[j] == 'm' {
                i = j + 1;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn model_tokens(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let is_left = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
    let is_right = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':');
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < chars.len() {
        if is_left(chars[i]) {
            let start = i;
            while i < chars.len() && is_left(chars[i]) {
                i += 1;
            }
            if i < chars.len() && chars[i] == '/' {
                let left: String = chars[start..i].iter().collect();
                let slash = i;
                i += 1;
                let right_start = i;
                while i < chars.len() && is_right(chars[i]) {
                    i += 1;
                }
                if i > right_start {
                    let right: String = chars[right_start..i].iter().collect();
                    out.push(format!("{}/{}", left, right));
                } else {
                    i = slash + 1;
                }
            }
        } else {
            i += 1;
        }
    }
    out
}

fn has_free_marker(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.contains("free") || lower.contains("(free)") || lower.contains("$0")
}

pub fn free_models() -> i32 {
    let mut raw = String::new();
    let _ = std::io::stdin().read_to_string(&mut raw);
    let clean = strip_ansi(&raw);
    let mut seen: Vec<String> = Vec::new();
    for line in clean.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        for tok in model_tokens(line) {
            let low_tok = tok.to_lowercase();
            if (low_tok.contains("free") || has_free_marker(line)) && !seen.contains(&tok) {
                seen.push(tok);
            }
        }
    }
    for m in seen {
        println!("{}", m);
    }
    0
}
