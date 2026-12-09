mod check;
mod fix;
mod model;
mod prompt;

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
            check::run(&mode, Path::new(&target), max_len)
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
        "" => {
            eprintln!("Usage: core <check|fix-index|fix-syntax|fix-code|fix-diagram|prompt-code|prompt-links|prompt-diagram|free-models> ...");
            2
        }
        other => {
            eprintln!("error: unknown core command '{}'", other);
            2
        }
    };
    std::process::exit(code);
}
