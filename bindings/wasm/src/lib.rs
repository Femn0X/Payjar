//! Experimental browser/Node binding for the existing Payjar interpreter.
//! Build with nightly and a rebuilt unwinding standard library; an abort-only
//! build is deliberately rejected rather than exposing a misleading error API.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown", panic = "unwind")))]
compile_error!("payjar-wasm requires wasm32-unknown-unknown and panic=unwind (see bindings/wasm/README.md)");

use payjar::{Payjar, PayjarConfig, PayjarError, PayjarErrorKind};
use std::panic::AssertUnwindSafe;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct ExecutionResult {
    stdout: String,
    stderr: String,
}

#[wasm_bindgen]
impl ExecutionResult {
    #[wasm_bindgen(getter)]
    pub fn stdout(&self) -> String { self.stdout.clone() }
    #[wasm_bindgen(getter)]
    pub fn stderr(&self) -> String { self.stderr.clone() }
}

fn config(debug: Option<bool>, input: Option<String>) -> PayjarConfig {
    let mut config = PayjarConfig::new().debug(debug.unwrap_or(false));
    if let Some(input) = input { config = config.input(input); }
    config
}

fn js_error(error: PayjarError) -> JsValue {
    let (kind, exit_code) = match error.kind {
        PayjarErrorKind::Lex => ("lex", None),
        PayjarErrorKind::Parse => ("parse", None),
        PayjarErrorKind::Runtime => ("runtime", None),
        PayjarErrorKind::Unsupported => ("unsupported", None),
        PayjarErrorKind::ExitRequested(code) => ("exit_requested", Some(code)),
        PayjarErrorKind::Io => ("io", None),
        PayjarErrorKind::Internal => ("internal", None),
    };
    let js = js_sys::Error::new(&error.message);
    js.set_name("PayjarError");
    let value: JsValue = js.into();
    let properties = [
        ("kind", JsValue::from_str(kind)),
        ("stdout", JsValue::from_str(&error.output.stdout)),
        ("stderr", JsValue::from_str(&error.output.stderr)),
        ("exitCode", exit_code.map(|code| JsValue::from_f64(f64::from(code))).unwrap_or(JsValue::NULL)),
    ];
    for (name, property) in properties {
        match js_sys::Reflect::set(&value, &JsValue::from_str(name), &property) {
            Ok(true) => {}
            Ok(false) => return js_sys::Error::new("Unable to attach Payjar error details").into(),
            Err(cause) => return cause,
        }
    }
    value
}

/// A single persistent Payjar session, backed by the shared Rust interpreter.
#[wasm_bindgen]
pub struct PayjarEngine {
    // The Rust SDK catches language unwinds and restores its root scope.
    engine: AssertUnwindSafe<Payjar>,
}

#[wasm_bindgen]
impl PayjarEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(debug: Option<bool>, input: Option<String>) -> Self {
        Self { engine: AssertUnwindSafe(Payjar::with_config(config(debug, input))) }
    }

    /// Run a complete program with its normal main entry point.
    pub fn run(&mut self, source: &str) -> Result<ExecutionResult, JsValue> {
        self.engine.0.run(source).map(|result| ExecutionResult {
            stdout: result.stdout, stderr: result.stderr,
        }).map_err(js_error)
    }

    /// Run a statement fragment in the same persistent environment.
    #[wasm_bindgen(js_name = runStatements)]
    pub fn run_statements(&mut self, source: &str) -> Result<ExecutionResult, JsValue> {
        self.engine.0.run_statements(source).map(|result| ExecutionResult {
            stdout: result.stdout, stderr: result.stderr,
        }).map_err(js_error)
    }

    /// Run an in-memory workspace. JSON is only the transport for a string map.
    #[wasm_bindgen(js_name = runWorkspace)]
    pub fn run_workspace(&mut self, entry: &str, files_json: &str) -> Result<ExecutionResult, JsValue> {
        let files = serde_json::from_str::<std::collections::BTreeMap<String, String>>(files_json)
            .map_err(|error| js_error(PayjarError { kind: PayjarErrorKind::Unsupported,
                message: format!("Invalid workspace: {error}"), output: Default::default() }))?;
        self.engine.0.run_workspace(entry, &files).map(|result| ExecutionResult {
            stdout: result.stdout, stderr: result.stderr,
        }).map_err(js_error)
    }

    /// Configure future runs without discarding variables or functions.
    pub fn configure(&mut self, debug: Option<bool>, input: Option<String>) {
        self.engine.0.set_config(config(debug, input));
    }

    pub fn reset(&mut self) { self.engine.0.reset(); }

    pub fn version() -> String { Payjar::version().to_owned() }
}
