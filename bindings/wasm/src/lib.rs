//! Experimental browser/Node binding for the existing Payjar interpreter.
//! Build with nightly and a rebuilt unwinding standard library; an abort-only
//! build is deliberately rejected rather than exposing a misleading error API.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown", panic = "unwind")))]
compile_error!("payjar-wasm requires wasm32-unknown-unknown and panic=unwind (see bindings/wasm/README.md)");

use payjar::{HostPackages, Payjar, PayjarConfig, PayjarError, PayjarErrorKind};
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

// JavaScript Number cannot represent every signed 64-bit integer exactly.
fn js_safe_numbers(value: &serde_json::Value) -> bool {
    use serde_json::Value;
    match value {
        Value::Number(number) => {
            const MAX_SAFE: u64 = 9_007_199_254_740_991;
            if let Some(n) = number.as_i64() { n.unsigned_abs() <= MAX_SAFE }
            else if let Some(n) = number.as_u64() { n <= MAX_SAFE }
            else { number.as_f64().is_some_and(|n| n.is_finite() && (n.fract() != 0.0 || n.abs() <= MAX_SAFE as f64)) }
        }
        Value::Array(values) => values.iter().all(js_safe_numbers),
        Value::Object(values) => values.values().all(js_safe_numbers),
        _ => true,
    }
}

fn host_setup_error(message: impl Into<String>) -> JsValue {
    js_error(PayjarError { kind: PayjarErrorKind::Unsupported, message: message.into(), output: Default::default() })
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
        if files_json.len() > 52 * 1024 * 1024 {
            return Err(js_error(PayjarError { kind: PayjarErrorKind::Runtime,
                message: "Resource limit: workspace JSON exceeds size limit".into(), output: Default::default() }));
        }
        let files = serde_json::from_str::<std::collections::BTreeMap<String, String>>(files_json)
            .map_err(|error| js_error(PayjarError { kind: PayjarErrorKind::Unsupported,
                message: format!("Invalid workspace: {error}"), output: Default::default() }))?;
        self.engine.0.run_workspace(entry, &files).map(|result| ExecutionResult {
            stdout: result.stdout, stderr: result.stderr,
        }).map_err(js_error)
    }

    /// Invoke only explicitly registered synchronous JavaScript callbacks for one run.
    #[wasm_bindgen(js_name = runWithHost)]
    pub fn run_with_host(&mut self, source: &str, statements: bool, allowed_json: &str,
                         callback: js_sys::Function) -> Result<ExecutionResult, JsValue> {
        if allowed_json.len() > 1024 * 1024 { return Err(host_setup_error("host allowlist exceeds size limit")); }
        let allowed = serde_json::from_str::<std::collections::BTreeMap<String, Vec<String>>>(allowed_json)
            .map_err(|error| host_setup_error(error.to_string()))?;
        if allowed.values().map(Vec::len).sum::<usize>() > 256 {
            return Err(host_setup_error("too many host functions"));
        }
        let mut packages = HostPackages::default();
        for (package, functions) in allowed {
            for function in functions {
                let package_name = package.clone();
                let function_name = function.clone();
                let callback = callback.clone();
                packages.register(&package, &function, move |args| {
                    let request = serde_json::json!({"package":package_name, "function":function_name, "args":args});
                    if !js_safe_numbers(&request) { return Err("integer cannot cross JavaScript Number boundary exactly".into()); }
                    let request = serde_json::to_string(&request).map_err(|e| e.to_string())?;
                    if request.len() > 8 * 1024 * 1024 { return Err("host request exceeds size limit".into()); }
                    let response = callback.call1(&JsValue::UNDEFINED, &JsValue::from_str(&request))
                        .map_err(|_| "JavaScript callback threw an exception".to_owned())?
                        .as_string().ok_or("host callback must return JSON text")?;
                    if response.len() > 8 * 1024 * 1024 { return Err("host response exceeds size limit".into()); }
                    let value: serde_json::Value = serde_json::from_str(&response).map_err(|e| e.to_string())?;
                    if !js_safe_numbers(&value) { return Err("host response contains an unsafe JavaScript integer".into()); }
                    Ok(value)
                }).map_err(host_setup_error)?;
            }
        }
        self.engine.0.run_with_host_packages(source, statements, packages).map(|result| ExecutionResult {
            stdout: result.stdout, stderr: result.stderr,
        }).map_err(js_error)
    }

    /// Configure future runs without discarding variables or functions.
    pub fn configure(&mut self, debug: Option<bool>, input: Option<String>) {
        self.engine.0.set_config(config(debug, input));
    }

    #[wasm_bindgen(js_name = setStepLimit)]
    pub fn set_step_limit(&mut self, steps: Option<u32>) {
        self.engine.0.set_step_limit(steps.map(u64::from));
    }

    pub fn reset(&mut self) { self.engine.0.reset(); }

    pub fn version() -> String { Payjar::version().to_owned() }
}
