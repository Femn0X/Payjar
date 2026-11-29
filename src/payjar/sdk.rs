//! Transitional native embedding boundary. The interpreter remains the existing
//! lexer/parser/evaluator. Scoped capture avoids replacing process-wide stdio or
//! panic hooks. Portable Result-based propagation is a later migration.
use super::{collect_imports, detect_package, load_folder_package, run, tokenize, Env, Parser, BUILTIN_MODULE_NAMES};
use std::cell::RefCell;
use std::fmt;
use std::path::Path;
use std::rc::Rc;

/// Configuration of the restricted native SDK. Host-facing language operations
/// are explicitly unavailable in this initial API; configuration cannot enable them.
#[derive(Clone, Debug, Default)]
pub struct PayjarConfig {
    debug: bool,
}
impl PayjarConfig {
    /// Returns the default configuration.
    pub fn new() -> Self { Self::default() }
    /// Includes parser diagnostics in captured stderr when enabled.
    pub fn debug(mut self, enabled: bool) -> Self { self.debug = enabled; self }
    /// Whether debug diagnostics are enabled.
    pub fn debug_enabled(&self) -> bool { self.debug }
}

/// Output generated during exactly one execution.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExecutionResult {
    /// Captured standard output.
    pub stdout: String,
    /// Captured standard error, including language diagnostics.
    pub stderr: String,
}

/// Classification of an execution failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PayjarErrorKind {
    Lex,
    Parse,
    Runtime,
    Unsupported,
    ExitRequested(i32),
    Io,
    Internal,
}

/// A failed execution and the output produced before it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PayjarError {
    pub kind: PayjarErrorKind,
    pub message: String,
    pub output: ExecutionResult,
}
impl fmt::Display for PayjarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result { write!(f, "{}", self.message) }
}
impl std::error::Error for PayjarError {}

pub(super) struct LanguageError(pub String);

pub(super) struct Abort {
    kind: PayjarErrorKind,
    message: String,
}
struct Capture {
    stage: PayjarErrorKind,
    output: ExecutionResult,
}
thread_local! {
    static CAPTURE: RefCell<Option<Capture>> = const { RefCell::new(None) };
}
pub(super) fn active() -> bool { CAPTURE.with(|slot| slot.borrow().is_some()) }

pub(super) fn emit(stderr: bool, args: fmt::Arguments<'_>, newline: bool) {
    if active() {
        let rendered = fmt::format(args);
        CAPTURE.with(|slot| {
            let mut slot = slot.borrow_mut();
            let capture = slot.as_mut().expect("active capture");
            let out = if stderr { &mut capture.output.stderr } else { &mut capture.output.stdout };
            out.push_str(&rendered);
            if newline { out.push('\n'); }
        });
    } else if stderr {
        if newline { std::eprintln!("{}", args); } else { std::eprint!("{}", args); }
    } else if newline {
        std::println!("{}", args);
    } else {
        std::print!("{}", args);
    }
}
fn abort(kind: PayjarErrorKind, message: String) -> ! {
    // resume_unwind avoids invoking or changing the host's panic hook.
    std::panic::resume_unwind(Box::new(Abort { kind, message }))
}
/// Report the actual diagnostic rather than reconstructing it from previous stderr.
pub(super) fn fail(message: String) -> ! {
    let kind = CAPTURE.with(|slot| slot.borrow().as_ref().map(|capture| capture.stage));
    if let Some(kind) = kind {
        emit(true, format_args!("{message}"), true);
        abort(kind, message);
    }
    std::eprintln!("{message}");
    std::process::exit(1)
}
pub(super) fn requested_exit(code: i32) -> ! {
    if active() { abort(PayjarErrorKind::ExitRequested(code), format!("Program requested exit({code})")); }
    std::process::exit(code)
}
pub(super) fn deny_if_embedded(operation: &str) {
    if active() { abort(PayjarErrorKind::Unsupported, format!("{operation} is unavailable in the restricted native SDK")); }
}
fn stage(kind: PayjarErrorKind) {
    CAPTURE.with(|slot| slot.borrow_mut().as_mut().expect("active capture").stage = kind);
}

/// A persistent, single-threaded instance of the existing interpreter.
///
/// This initial native API is for trusted source only. It requires Rust panic
/// unwinding, has no execution or memory limits, and does not expose host modules.
pub struct Payjar {
    env: Env,
    config: PayjarConfig,
}
impl Default for Payjar {
    fn default() -> Self { Self::new() }
}
impl Payjar {
    /// Creates a restricted engine with the default configuration.
    pub fn new() -> Self { Self::with_config(PayjarConfig::new()) }
    /// Creates a restricted engine with the supplied configuration.
    pub fn with_config(config: PayjarConfig) -> Self { Self { env: Env::new(), config } }
    /// Returns the engine configuration.
    pub fn config(&self) -> &PayjarConfig { &self.config }
    /// Clears all interpreter variables, functions, classes and enums.
    pub fn reset(&mut self) { self.env = Env::new(); }
    /// Returns the Cargo package version.
    pub fn version() -> &'static str { env!("CARGO_PKG_VERSION") }
    /// Runs a complete Payjar program with its normal main entry point.
    ///
    /// State persists, including changes made before a runtime failure. Each
    /// result contains only that run's output. Local/package imports and
    /// host-facing operations are currently rejected explicitly.
    pub fn run(&mut self, source: &str) -> Result<ExecutionResult, PayjarError> {
        self.execute(source, false)
    }

    fn execute(&mut self, source: &str, statements: bool) -> Result<ExecutionResult, PayjarError> {
        if active() {
            return Err(PayjarError { kind: PayjarErrorKind::Internal,
                message: "Nested embedded executions on one thread are unsupported".into(),
                output: ExecutionResult::default() });
        }
        let root = Rc::clone(&self.env.scope);
        CAPTURE.with(|slot| *slot.borrow_mut() = Some(Capture {
            stage: PayjarErrorKind::Lex, output: ExecutionResult::default()
        }));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let tokens = tokenize(source);
            stage(PayjarErrorKind::Parse);
            if let Some(name) = detect_package(&tokens) {
                abort(PayjarErrorKind::Parse, format!("Package {name} cannot be run as a program"));
            }
            if self.config.debug {
                emit(true, format_args!("=== TOKENS ==="), true);
                for (i, token) in tokens.iter().enumerate() {
                    emit(true, format_args!("  [{i}] type={:?} value={}", token.typ, token.value), true);
                }
            }
            let imports = collect_imports(&tokens);
            let mut parser = Parser::new(tokens);
            let program = if statements { parser.parse_statements() } else { parser.parse_program() };
            if self.config.debug { emit(true, format_args!("=== Parse OK ==="), true); }
            stage(PayjarErrorKind::Runtime);
            for (name, _) in &imports {
                if !BUILTIN_MODULE_NAMES.contains(&name.as_str()) {
                    abort(PayjarErrorKind::Unsupported, format!("Package import {name} is unavailable in the restricted native SDK"));
                }
            }
            for (name, alias) in imports {
                load_folder_package(&mut self.env, &name, alias.as_deref(), false);
            }
            run(&mut self.env, &program);
        }));
        self.env.scope = root;
        let capture = CAPTURE.with(|slot| slot.borrow_mut().take().expect("active capture"));
        match result {
            Ok(()) => Ok(capture.output),
            Err(payload) => {
                let (kind, message) = if let Some(abort) = payload.downcast_ref::<Abort>() {
                    (abort.kind, abort.message.clone())
                } else if let Some(error) = payload.downcast_ref::<LanguageError>() {
                    (PayjarErrorKind::Runtime, error.0.clone())
                } else if let Some(message) = payload.downcast_ref::<String>() {
                    (PayjarErrorKind::Internal, message.clone())
                } else if let Some(message) = payload.downcast_ref::<&str>() {
                    (PayjarErrorKind::Internal, (*message).to_owned())
                } else {
                    (PayjarErrorKind::Internal, "Unknown interpreter panic".into())
                };
                Err(PayjarError { kind, message, output: capture.output })
            }
        }
    }
    /// Parses and runs a statement fragment without requiring a main class.
    /// Use [Self::run] for complete files and top-level imports.
    pub fn run_statements(&mut self, statements: &str) -> Result<ExecutionResult, PayjarError> {
        self.execute(statements, true)
    }
    /// Reads a file selected by the Rust host and executes it as a complete program.
    /// This does not grant filesystem access to Payjar code or invoke pjpm.
    pub fn run_file(&mut self, path: impl AsRef<Path>) -> Result<ExecutionResult, PayjarError> {
        let path = path.as_ref();
        let source = std::fs::read_to_string(path).map_err(|error| PayjarError {
            kind: PayjarErrorKind::Io, message: format!("{}: {error}", path.display()),
            output: ExecutionResult::default()
        })?;
        self.run(&source)
    }
}
