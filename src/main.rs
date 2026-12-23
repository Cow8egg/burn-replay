//! Replay completed UTC buckets from a local file or embedded synthetic day.
mod engine;
mod html;
mod input;
mod report;

use std::{
    env,
    fs::File,
    io::{self, Read, Write},
};
const HELP: &str = "burn-replay demo [--html]
burn-replay replay FILE.csv [POLICY.json] [--html]

Print JSON by default, or a standalone HTML timeline with --html.
CSV v1 columns: version,service,utc_minute,total,failed
Example: burn-replay replay fixtures/gap.csv fixtures/policy.json
Exit 0 success, 2 invalid input, usage or I/O failure.";

fn read(path: &str, limit: u64) -> Result<Vec<u8>, String> {
    if !std::fs::metadata(path).is_ok_and(|m| m.is_file()) {
        return Err("expected existing regular file".into());
    }
    let file = File::open(path).map_err(|e| format!("cannot open input: {e}"))?;
    if !file.metadata().is_ok_and(|m| m.is_file()) {
        return Err("expected regular file".into());
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| format!("cannot read input: {e}"))?;
    if bytes.len() as u64 > limit {
        return Err(format!("input exceeds {limit} bytes"));
    }
    Ok(bytes)
}

/// Validate local files before writing a report to stdout. No retry or network access.
fn run(mut args: Vec<String>) -> Result<(), String> {
    if matches!(args.as_slice(),[arg] if arg=="--help"||arg=="-h") {
        return writeln!(io::stdout(), "{HELP}").map_err(|e| e.to_string());
    }
    let html = args.last().is_some_and(|s| s == "--html");
    if html {
        args.pop();
    }
    let demo = matches!(args.as_slice(),[arg] if arg=="demo");
    let (data, config) = match args.as_slice() {
        [_] if demo => (include_bytes!("../fixtures/demo.csv").to_vec(), None),
        [cmd, file] if cmd == "replay" => (read(file, 16 << 20)?, None),
        [cmd, file, cfg] if cmd == "replay" => (read(file, 16 << 20)?, Some(read(cfg, 4096)?)),
        _ => return Err(HELP.into()),
    };
    let policy = serde_json::from_slice(
        config
            .as_deref()
            .unwrap_or(include_bytes!("../fixtures/policy.json")),
    )
    .map_err(|e| {
        format!(
            "invalid policy near line {} column {} (see fixtures/policy.json)",
            e.line(),
            e.column()
        )
    })?;
    let result = report::replay(input::parse(&data)?, policy, demo)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    if html {
        html::render(&mut out, &result).map_err(|e| e.to_string())?;
    } else {
        serde_json::to_writer_pretty(&mut out, &result).map_err(|e| e.to_string())?;
    }
    writeln!(out)
        .and_then(|_| out.flush())
        .map_err(|e| e.to_string())
}

fn main() -> std::process::ExitCode {
    match env::args_os()
        .skip(1)
        .map(|a| {
            a.into_string()
                .map_err(|_| "expected UTF-8 arguments".into())
        })
        .collect::<Result<_, String>>()
        .and_then(run)
    {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("burn-replay: {e}");
            std::process::ExitCode::from(2)
        }
    }
}
