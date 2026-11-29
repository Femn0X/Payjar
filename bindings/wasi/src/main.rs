//! WASI Preview 1 command adapter to the shared interpreter.
#[cfg(not(all(target_os = "wasi", panic = "unwind")))]
compile_error!("Build payjar-wasi for wasm32-wasip1 with an unwinding standard library.");

use payjar::{Payjar, PayjarConfig, PayjarErrorKind};
use std::io::{self, Read, Write};
use std::collections::BTreeMap;
use std::process::ExitCode;

const USAGE: &str = "Usage: payjar-wasi [--debug] [--input TEXT] [--steps COUNT] [--statements] (--eval SOURCE | FILE | --workspace BUNDLE)\n       payjar-wasi --version";

struct Options {
    config: PayjarConfig,
    source: Source,
    statements: bool,
}
enum Source { Text(String), File(String), Workspace(String) }

#[derive(serde::Deserialize)]
struct WorkspaceBundle {
    schema: u32,
    entry: String,
    files: BTreeMap<String, String>,
}

fn parse(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut args = args;
    let mut config = PayjarConfig::new();
    let mut statements = false;
    let mut source = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--debug" => config = config.debug(true),
            "--input" => config = config.input(args.next().ok_or("--input requires text")?),
            "--steps" => {
                let value = args.next().ok_or("--steps requires a count")?;
                let count = value.parse::<u64>().map_err(|_| "--steps requires an unsigned integer")?;
                config = config.step_limit(Some(count));
            }
            "--statements" => statements = true,
            "--workspace" => {
                if source.is_some() { return Err("select only one source".into()); }
                source = Some(Source::Workspace(args.next().ok_or("--workspace requires a bundle file")?));
            }
            "--eval" => {
                if source.is_some() { return Err("select only one source".into()); }
                source = Some(Source::Text(args.next().ok_or("--eval requires source")?));
            }
            "--" => {
                if source.is_some() { return Err("select only one source".into()); }
                source = Some(Source::File(args.next().ok_or("missing filename")?));
                if args.next().is_some() { return Err("unexpected extra argument".into()); }
                break;
            }
            _ if arg.starts_with('-') => return Err(format!("unknown option: {arg}")),
            _ => {
                if source.is_some() { return Err("select only one source".into()); }
                source = Some(Source::File(arg));
            }
        }
    }
    let source = source.ok_or("missing source")?;
    if statements && matches!(&source, Source::Workspace(_)) {
        return Err("--statements cannot be combined with --workspace".into());
    }
    Ok(Options { config, statements, source })
}

fn execute(options: Options) -> Result<u8, String> {
    let mut engine = Payjar::with_config(options.config);
    let result = match options.source {
        Source::Workspace(path) => {
            // A host-selected, preopened file. No guest filesystem capability.
            const MAX_BUNDLE: u64 = 52 * 1024 * 1024;
            let file = std::fs::File::open(&path).map_err(|error| format!("{path}: {error}"))?;
            let mut raw = Vec::new();
            file.take(MAX_BUNDLE + 1).read_to_end(&mut raw).map_err(|error| error.to_string())?;
            if raw.len() as u64 > MAX_BUNDLE { return Err("workspace bundle exceeds size limit".into()); }
            let bundle: WorkspaceBundle = serde_json::from_slice(&raw)
                .map_err(|error| format!("invalid workspace bundle: {error}"))?;
            if bundle.schema != 1 { return Err("unsupported workspace schema".into()); }
            if bundle.files.len() > 512 || bundle.files.values().any(|source| source.len() > 1024 * 1024)
                || bundle.files.values().map(String::len).sum::<usize>() > 8 * 1024 * 1024 {
                return Err("workspace source limits exceeded".into());
            }
            engine.run_workspace(&bundle.entry, &bundle.files)
        }
        other => {
            let source = match other {
                Source::Text(text) => text,
                Source::File(path) => std::fs::read_to_string(&path)
                    .map_err(|error| format!("{path}: {error}"))?,
                Source::Workspace(_) => unreachable!(),
            };
            if options.statements { engine.run_statements(&source) } else { engine.run(&source) }
        }
    };
    let (output, error) = match result {
        Ok(output) => (output, None),
        Err(error) => (error.output.clone(), Some(error)),
    };
    io::stdout().write_all(output.stdout.as_bytes()).map_err(|e| e.to_string())?;
    io::stderr().write_all(output.stderr.as_bytes()).map_err(|e| e.to_string())?;
    if let Some(error) = error {
        if let PayjarErrorKind::ExitRequested(code) = error.kind {
            return Ok(u8::try_from(code).unwrap_or(1));
        }
        // Some runtime errors already have a captured diagnostic.
        if !output.stderr.lines().any(|line| line == error.message) {
            writeln!(io::stderr(), "{:?}: {}", error.kind, error.message).map_err(|e| e.to_string())?;
        }
        return Ok(1);
    }
    Ok(0)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.as_slice() == ["--version"] {
        println!("Payjar {}", Payjar::version());
        return ExitCode::SUCCESS;
    }
    if args.as_slice() == ["--help"] {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    match parse(args.into_iter()) {
        Ok(options) => match execute(options) {
            Ok(code) => ExitCode::from(code),
            Err(error) => { eprintln!("{error}"); ExitCode::FAILURE }
        },
        Err(error) => { eprintln!("{error}\n{USAGE}"); ExitCode::from(2) }
    }
}
