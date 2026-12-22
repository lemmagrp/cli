mod cache;
mod cachefile;
mod check;
mod doi;
mod fix;
mod http;
mod json;
mod model;
mod prompt;
mod urls;

use std::env;
use std::path::Path;

fn arg(args: &[String], idx: usize, name: &str) -> Option<String> {
    match args.get(idx) {
        Some(v) => Some(v.clone()),
        None => {
            eprintln!("error: missing {} argument", name);
            None
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let cmd = args.get(1).map(|s| s.as_str()).unwrap_or("");
    let code = match cmd {
        "check" => {
            let mode = match arg(&args, 2, "<mode>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let target = match arg(&args, 3, "<path>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let max_len = args
                .get(4)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(30);
            let offline = args.iter().skip(4).any(|s| s == "--offline");
            check::run(&mode, Path::new(&target), max_len, offline)
        }
        "fix-index" => {
            let target = match arg(&args, 2, "<path>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            fix::fix_index(Path::new(&target))
        }
        "fix-syntax" => {
            let target = match arg(&args, 2, "<path>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            fix::fix_syntax(Path::new(&target))
        }
        "fix-code" => {
            let target = match arg(&args, 2, "<path>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let max_len = args
                .get(3)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(30);
            fix::fix_code(Path::new(&target), max_len)
        }
        "fix-diagram" => {
            let target = match arg(&args, 2, "<path>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            fix::fix_diagram(Path::new(&target))
        }
        "prompt-code" => {
            let target = match arg(&args, 2, "<path>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let max_len = args
                .get(3)
                .and_then(|s| s.parse::<usize>().ok())
                .unwrap_or(30);
            let check_out = match arg(&args, 4, "<check-output>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let prompt_path = match arg(&args, 5, "<prompt-file>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            prompt::prompt_code(
                Path::new(&target),
                max_len,
                Path::new(&check_out),
                Path::new(&prompt_path),
            )
        }
        "prompt-links" => {
            let target = match arg(&args, 2, "<path>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let check_out = match arg(&args, 3, "<check-output>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let prompt_path = match arg(&args, 4, "<prompt-file>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            prompt::prompt_links(
                Path::new(&target),
                Path::new(&check_out),
                Path::new(&prompt_path),
            )
        }
        "prompt-diagram" => {
            let target = match arg(&args, 2, "<path>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let check_out = match arg(&args, 3, "<check-output>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let prompt_path = match arg(&args, 4, "<prompt-file>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            prompt::prompt_diagram(
                Path::new(&target),
                Path::new(&check_out),
                Path::new(&prompt_path),
            )
        }
        "free-models" => prompt::free_models(),
        "purge-cache" => {
            let domain = match arg(&args, 2, "<domain>") {
                Some(v) => v,
                None => std::process::exit(2),
            };
            let zone = args.get(3).map(|s| s.as_str()).unwrap_or("-");
            let mode = args.get(4).map(|s| s.as_str()).unwrap_or("everything");
            let urls = if args.len() > 5 {
                args[5..].to_vec()
            } else {
                Vec::new()
            };
            cache::purge(&domain, Some(zone), mode, &urls)
        }
        "" => {
            eprintln!("Usage: core <check|fix-index|fix-syntax|fix-code|fix-diagram|prompt-code|prompt-links|prompt-diagram|free-models|purge-cache> ...");
            2
        }
        other => {
            eprintln!("error: unknown core command '{}'", other);
            2
        }
    };
    std::process::exit(code);
}
