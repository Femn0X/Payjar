//! WASI Preview 1 command adapter to the shared interpreter.
#[cfg(not(all(target_os = "wasi", panic = "unwind")))]
compile_error!("Build payjar-wasi for wasm32-wasip1 with an unwinding standard library.");

use payjar::{Payjar, PayjarConfig, PayjarErrorKind};
use std::io::{self, Write};
use std::process::ExitCode;

const USAGE: &str = "Usage: payjar-wasi [--debug] [--input TEXT] [--statements] (--eval SOURCE | FILE)\n       payjar-wasi --version";

struct Options {
    config: PayjarConfig,
    source: Source,
    statements: bool,
}
enum Source { Text(String), File(String) }

fn parse(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut args = args;
    let mut config = PayjarConfig::new();
    let mut statements = false;
    let mut source = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--debug" => config = config.debug(true),
            "--input" => config = config.input(args.next().ok_or("--input requires text")?),
            "--statements" => statements = true,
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
    Ok(Options { config, statements, source: source.ok_or("missing source")? })
}

fn execute(options: Options) -> Result<u8, String> {
    let source = match options.source {
        Source::Text(text) => text,
        Source::File(path) => std::fs::read_to_string(&path)
            .map_err(|error| format!("{path}: {error}"))?,
    };
    let mut engine = Payjar::with_config(options.config);
    let result = if options.statements { engine.run_statements(&source) } else { engine.run(&source) };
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
