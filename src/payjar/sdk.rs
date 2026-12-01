//! Transitional native embedding boundary. The interpreter remains the existing
//! lexer/parser/evaluator. Scoped capture avoids replacing process-wide stdio or
//! panic hooks. Portable Result-based propagation is a later migration.
use super::{collect_imports, detect_package, load_builtin_package, run, tokenize, Env, Parser, BUILTIN_MODULE_NAMES};
use std::cell::RefCell;
use std::collections::BTreeMap;
use super::{workspace, Value};
mod bridge;
pub use bridge::HostPackages;
use std::fmt;
use std::path::Path;
use std::rc::Rc;

/// Configuration of the restricted native SDK. Host-facing language operations
/// are explicitly unavailable in this initial API; configuration cannot enable them.
#[derive(Clone, Debug, Default)]
pub struct PayjarConfig {
    debug: bool,
    input: Option<String>,
    step_limit: Option<u64>,
}
impl PayjarConfig {
    /// Returns the default configuration.
    pub fn new() -> Self { Self::default() }
    /// Includes parser diagnostics in captured stderr when enabled.
    pub fn debug(mut self, enabled: bool) -> Self { self.debug = enabled; self }
    /// Supplies guest input for each run. None denies input; an empty string represents EOF.
    pub fn input(mut self, input: impl Into<String>) -> Self { self.input = Some(input.into()); self }
    /// Set a cooperative execution budget; None preserves unlimited step count.
    pub fn step_limit(mut self, limit: Option<u64>) -> Self { self.step_limit = limit; self }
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
    input: Option<std::collections::VecDeque<String>>,
    packages: HostPackages,
    steps: Option<u64>,
    depth: usize,
}
const MAX_SOURCE: usize = 1024 * 1024;
const MAX_WORKSPACE: usize = 8 * MAX_SOURCE;
const MAX_OUTPUT: usize = 1024 * 1024;
const MAX_DEPTH: usize = 48;

fn limit_error(message: &str) -> ! {
    abort(PayjarErrorKind::Runtime, format!("Resource limit: {message}"))
}

/// Charge one cooperative interpreter step. No effect on the legacy CLI.
pub(super) fn tick() {
    let exhausted = CAPTURE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(steps) = slot.as_mut().and_then(|capture| capture.steps.as_mut()) else { return false; };
        if *steps == 0 { true } else { *steps -= 1; false }
    });
    if exhausted { limit_error("execution step budget exhausted"); }
}

pub(super) struct DepthGuard(bool);
impl Drop for DepthGuard {
    fn drop(&mut self) {
        if self.0 {
            CAPTURE.with(|slot| {
                if let Some(capture) = slot.borrow_mut().as_mut() {
                    capture.depth -= 1;
                }
            });
        }
    }
}

/// Bound nested parser/evaluator/rendering calls before entering them.
pub(super) fn enter_depth() -> DepthGuard {
    let entered = CAPTURE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some(capture) = slot.as_mut() {
            if capture.depth >= MAX_DEPTH { return Err(()); }
            capture.depth += 1;
            Ok(true)
        } else { Ok(false) }
    });
    match entered { Ok(entered) => DepthGuard(entered), Err(()) => limit_error("nesting depth exceeded") }
}

pub(super) fn check_chain(count: usize) {
    if count > 32 && active() { limit_error("expression chain too long"); }
}

pub(super) fn check_value_size(bytes: usize) {
    if bytes > MAX_WORKSPACE && active() { limit_error("value size exceeded"); }
}

fn input_error(message: &str) -> PayjarError {
    PayjarError { kind: PayjarErrorKind::Runtime, message: format!("Resource limit: {message}"), output: ExecutionResult::default() }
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
            let size = capture.output.stdout.len().saturating_add(capture.output.stderr.len())
                .saturating_add(rendered.len()).saturating_add(usize::from(newline));
            if size > MAX_OUTPUT { limit_error("captured output exceeds 1 MiB"); }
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
pub(super) fn abort(kind: PayjarErrorKind, message: String) -> ! {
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
    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
    super::runtime_bridge::shutdown_all();
    std::process::exit(1)
}
pub(super) fn requested_exit(code: i32) -> ! {
    if active() { abort(PayjarErrorKind::ExitRequested(code), format!("Program requested exit({code})")); }
    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
    super::runtime_bridge::shutdown_all();
    std::process::exit(code)
}
pub(super) fn deny_if_embedded(operation: &str) {
    if active() { abort(PayjarErrorKind::Unsupported, format!("{operation} is unavailable in the restricted native SDK")); }
}
/// Read an explicitly supplied input line without touching the embedding host's stdin.
pub(super) fn read_line(prompt: &str) -> String {
    if active() {
        let line = CAPTURE.with(|slot| {
            let mut slot = slot.borrow_mut();
            slot.as_mut().and_then(|capture| capture.input.as_mut()).map(|lines| lines.pop_front().unwrap_or_default())
        });
        let Some(line) = line else { abort(PayjarErrorKind::Unsupported, "terminal input has not been supplied by the host".into()); };
        emit(false, format_args!("{prompt}"), false);
        return line;
    }
    #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
    {
        use std::io::{self, BufRead, Write};
        print!("{prompt}");
        io::stdout().flush().unwrap_or_else(|e| fail(format!("stdout: {e}")));
        let mut line = String::new();
        io::stdin().lock().read_line(&mut line).unwrap_or_else(|e| fail(format!("stdin: {e}")));
        if line.ends_with('\n') { line.pop(); }
        if line.ends_with('\r') { line.pop(); }
        line
    }
    #[cfg(not(all(feature = "native-host", not(target_family = "wasm"))))]
    { fail("terminal input is unavailable in this build".into()) }
}

/// Return an explicit error when a platform module is absent.
pub(super) fn unavailable(operation: &str) -> ! {
    let message = format!("{operation} is unavailable in this runtime build");
    if active() { abort(PayjarErrorKind::Unsupported, message); }
    fail(message)
}

pub(super) fn host_call(args: Vec<Value>) -> Value {
    // Drop the capture borrow before executing foreign code.
    let packages = CAPTURE.with(|slot| slot.borrow().as_ref().map(|capture| capture.packages.clone()));
    let Some(packages) = packages else { unavailable("hostCall"); };
    bridge::call(&packages, args)
}

pub(super) fn stage(kind: PayjarErrorKind) {
    CAPTURE.with(|slot| slot.borrow_mut().as_mut().expect("active capture").stage = kind);
}

/// A persistent, single-threaded instance of the existing interpreter.
///
/// This initial native API is for trusted source only. It requires Rust panic
/// unwinding. Cooperative limits are not a complete sandbox or memory ceiling.
pub struct Payjar {
    env: Env,
    config: PayjarConfig,
    packages: HostPackages,
}
impl Default for Payjar {
    fn default() -> Self { Self::new() }
}
impl Payjar {
    /// Creates a restricted engine with the default configuration.
    pub fn new() -> Self { Self::with_config(PayjarConfig::new()) }
    /// Creates a restricted engine with the supplied configuration.
    pub fn with_config(config: PayjarConfig) -> Self { Self { env: Env::new(), config, packages: HostPackages::default() } }
    /// Returns the engine configuration.
    pub fn config(&self) -> &PayjarConfig { &self.config }
    /// Replaces the configuration for future runs without resetting language state.
    pub fn set_config(&mut self, config: PayjarConfig) { self.config = config; }
    /// Set the cooperative step budget independently of input/debug configuration.
    pub fn set_step_limit(&mut self, limit: Option<u64>) { self.config.step_limit = limit; }
    /// Replace the explicitly allowed host callbacks. Reset does not revoke them.
    pub fn set_host_packages(&mut self, packages: HostPackages) { self.packages = packages; }
    /// Temporarily replace host callbacks for one execution, restoring them on every exit.
    pub fn run_with_host_packages(&mut self, source: &str, statements: bool, packages: HostPackages) -> Result<ExecutionResult, PayjarError> {
        let previous = std::mem::replace(&mut self.packages, packages);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.execute(source, statements, None)));
        self.packages = previous;
        match result { Ok(value) => value, Err(payload) => std::panic::resume_unwind(payload) }
    }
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
        self.execute(source, false, None)
    }

    /// Execute an entry point from a host-owned, in-memory workspace.
    /// No filesystem access, installation, or network resolution is granted.
    /// Paths use '/' separators and are relative to the workspace root.
    pub fn run_workspace(&mut self, entry: &str, files: &BTreeMap<String, String>) -> Result<ExecutionResult, PayjarError> {
        if files.len() > 512 || files.values().any(|source| source.len() > MAX_SOURCE)
            || files.values().map(String::len).sum::<usize>() > MAX_WORKSPACE {
            return Err(input_error("workspace source limits exceeded"));
        }
        for path in files.keys() {
            if workspace::canonical_entry(path).as_deref() != Ok(path.as_str()) {
                return Err(PayjarError { kind: PayjarErrorKind::Unsupported,
                    message: "Import Error: workspace source keys must be canonical relative paths".into(),
                    output: ExecutionResult::default() });
            }
        }
        let entry = workspace::canonical_entry(entry).map_err(|message| PayjarError {
            kind: PayjarErrorKind::Unsupported, message, output: ExecutionResult::default(),
        })?;
        let source = files.get(&entry).ok_or_else(|| PayjarError {
            kind: PayjarErrorKind::Unsupported,
            message: format!("Import Error: missing entry {entry}"), output: ExecutionResult::default(),
        })?;
        self.execute(source, false, Some((&entry, files)))
    }

    fn execute(&mut self, source: &str, statements: bool, workspace_files: Option<(&str, &BTreeMap<String, String>)>) -> Result<ExecutionResult, PayjarError> {
        if active() {
            return Err(PayjarError { kind: PayjarErrorKind::Internal,
                message: "Nested embedded executions on one thread are unsupported".into(),
                output: ExecutionResult::default() });
        }
        if source.len() > MAX_SOURCE { return Err(input_error("source exceeds 1 MiB")); }
        if self.config.input.as_ref().is_some_and(|input| input.len() > MAX_SOURCE) {
            return Err(input_error("input exceeds 1 MiB"));
        }
        let root = Rc::clone(&self.env.scope);
        CAPTURE.with(|slot| *slot.borrow_mut() = Some(Capture {
            stage: PayjarErrorKind::Lex, output: ExecutionResult::default(),
            input: self.config.input.as_ref().map(|text| text.lines().map(str::to_owned).collect()),
            packages: self.packages.clone(),
            steps: self.config.step_limit,
            depth: 0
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
            if let Some((entry, files)) = workspace_files {
                let plan = workspace::resolve(entry, files, imports);
                stage(PayjarErrorKind::Runtime);
                workspace::install(&mut self.env, plan);
            } else {
                for (name, _) in &imports {
                    if !BUILTIN_MODULE_NAMES.contains(&name.as_str()) {
                        abort(PayjarErrorKind::Unsupported, format!("Package import {name} is unavailable in the restricted native SDK"));
                    }
                }
                for (name, alias) in imports {
                    if !load_builtin_package(&mut self.env, &name, alias.as_deref(), false) {
                        abort(PayjarErrorKind::Unsupported, format!("Package import {name} is unavailable"));
                    }
                }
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
        self.execute(statements, true, None)
    }
    /// Reads a file selected by the Rust host and executes it as a complete program.
    /// This does not grant filesystem access to Payjar code or invoke pjpm.
    pub fn run_file(&mut self, path: impl AsRef<Path>) -> Result<ExecutionResult, PayjarError> {
        #[cfg(all(target_family = "wasm", target_os = "unknown"))]
        {
            let _ = path;
            return Err(PayjarError { kind: PayjarErrorKind::Unsupported, message: "Browser runtime has no host filesystem".into(), output: ExecutionResult::default() });
        }
        #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
        let path = path.as_ref();
        #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
        let source = std::fs::read_to_string(path).map_err(|error| PayjarError {
            kind: PayjarErrorKind::Io, message: format!("{}: {error}", path.display()),
            output: ExecutionResult::default()
        })?;
        #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
        { self.run(&source) }
    }
}
