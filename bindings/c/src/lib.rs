//! Versioned C ABI for the restricted interpreter.
//! Foreign callers must honor pointer lifetimes and thread ownership in the header.
#![deny(unsafe_op_in_unsafe_fn)]
#[cfg(not(panic = "unwind"))]
compile_error!("The Payjar C ABI requires panic=unwind");

use payjar::{ExecutionResult, HostPackages, Payjar, PayjarConfig, PayjarError, PayjarErrorKind};
use std::{cell::RefCell, collections::BTreeMap};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

const OK: i32 = 0;
const LEX: i32 = 1;
const PARSE: i32 = 2;
const RUNTIME: i32 = 3;
const UNSUPPORTED: i32 = 4;
const EXIT_REQUESTED: i32 = 5;
const IO: i32 = 6;
const INTERNAL: i32 = 7;
const INVALID_ARGUMENT: i32 = 8;

pub struct Engine(Payjar);

const MAX_SOURCE: usize = 1024 * 1024;

// Only the creating thread owns a registered engine. Acquire a lease before
// creating any Rust reference, including during callback-induced reentry.
thread_local! {
    static ENGINES: RefCell<BTreeMap<usize, bool>> = const { RefCell::new(BTreeMap::new()) };
}
struct EngineLease(usize);
impl EngineLease {
    fn acquire(engine: *mut Engine) -> Option<Self> {
        ENGINES.with(|engines| {
            let mut engines = engines.borrow_mut();
            let busy = engines.get_mut(&(engine as usize))?;
            if *busy { return None; }
            *busy = true;
            Some(Self(engine as usize))
        })
    }
}
impl Drop for EngineLease {
    fn drop(&mut self) {
        ENGINES.with(|engines| {
            if let Some(busy) = engines.borrow_mut().get_mut(&self.0) { *busy = false; }
        });
    }
}

pub struct ResultHandle {
    kind: i32,
    exit_code: i32,
    stdout: String,
    stderr: String,
    message: String,
}

#[repr(C)]
pub struct Bytes {
    pub data: *const u8,
    pub len: usize,
}

impl Bytes {
    fn from_str(text: &str) -> Self {
        Self { data: text.as_ptr(), len: text.len() }
    }
    fn empty() -> Self {
        Self { data: ptr::null(), len: 0 }
    }
}

impl ResultHandle {
    fn error(kind: i32, message: impl Into<String>) -> Self {
        Self { kind, exit_code: 0, stdout: String::new(), stderr: String::new(), message: message.into() }
    }
}

// SAFETY: the foreign caller guarantees that nonempty data points to one
// readable allocation of len bytes for this call, with no concurrent writes.
// Copy validated input at the boundary; never return an unconstrained borrow
// of memory owned by the foreign host. Raw pointer validity is still a caller contract.
unsafe fn text(data: *const u8, len: usize) -> Result<String, &'static str> {
    if len == 0 { return Ok(String::new()); }
    if data.is_null() || len > isize::MAX as usize || (data as usize).checked_add(len).is_none() {
        return Err("invalid byte buffer");
    }
    let bytes = unsafe { std::slice::from_raw_parts(data, len) };
    std::str::from_utf8(bytes).map(str::to_owned).map_err(|_| "input is not valid UTF-8")
}

fn guarded_result(run: impl FnOnce() -> ResultHandle) -> *mut ResultHandle {
    let result = catch_unwind(AssertUnwindSafe(run))
        .unwrap_or_else(|_| ResultHandle::error(INTERNAL, "internal Rust panic"));
    Box::into_raw(Box::new(result))
}

#[unsafe(no_mangle)]
pub extern "C" fn pj_abi_version() -> u32 { 1 }

#[unsafe(no_mangle)]
pub extern "C" fn pj_version() -> Bytes { Bytes::from_str(Payjar::version()) }

#[unsafe(no_mangle)]
pub extern "C" fn pj_engine_new() -> *mut Engine {
    catch_unwind(AssertUnwindSafe(|| {
        let engine = Box::new(Engine(Payjar::new()));
        let pointer = Box::into_raw(engine);
        ENGINES.with(|engines| { engines.borrow_mut().insert(pointer as usize, false); });
        pointer
    })).unwrap_or(ptr::null_mut())
}

/// # Safety
/// engine must be null or a live, exclusively owned engine pointer on its creating thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_engine_free(engine: *mut Engine) {
    let removed = ENGINES.with(|engines| {
        let mut engines = engines.borrow_mut();
        if engines.get(&(engine as usize)) != Some(&false) { return false; }
        engines.remove(&(engine as usize));
        true
    });
    if removed {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(engine) })));
    }
}

/// # Safety
/// The engine must be live and exclusively accessible on its creating thread.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_engine_reset(engine: *mut Engine) -> i32 {
    let Some(_lease) = EngineLease::acquire(engine) else { return INVALID_ARGUMENT; };
    let Some(engine) = (unsafe { engine.as_mut() }) else { return INVALID_ARGUMENT; };
    catch_unwind(AssertUnwindSafe(|| engine.0.reset())).map(|_| OK).unwrap_or(INTERNAL)
}

/// # Safety
/// The engine must be live and exclusive. Input must be a readable UTF-8 buffer
/// of the given length, or null with zero length to disable input.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_engine_configure(engine: *mut Engine, debug: u8, input: *const u8, len: usize) -> i32 {
    let Some(_lease) = EngineLease::acquire(engine) else { return INVALID_ARGUMENT; };
    let Some(engine) = (unsafe { engine.as_mut() }) else { return INVALID_ARGUMENT; };
    if len > MAX_SOURCE { return INVALID_ARGUMENT; }
    let Ok(input_text) = (unsafe { text(input, len) }) else { return INVALID_ARGUMENT; };
    catch_unwind(AssertUnwindSafe(|| {
        let mut config = PayjarConfig::new().debug(debug != 0);
        if !input.is_null() { config = config.input(input_text); }
        engine.0.set_config(config);
    })).map(|_| OK).unwrap_or(INTERNAL)
}

/// # Safety
/// Engine must be live, exclusively owned and on its creating thread.
/// A nonzero enabled value uses the supplied budget; zero disables accounting.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_engine_set_step_limit(engine: *mut Engine, enabled: u8, steps: u64) -> i32 {
    let Some(_lease) = EngineLease::acquire(engine) else { return INVALID_ARGUMENT; };
    let Some(engine) = (unsafe { engine.as_mut() }) else { return INVALID_ARGUMENT; };
    catch_unwind(AssertUnwindSafe(|| engine.0.set_step_limit((enabled != 0).then_some(steps))))
        .map(|_| OK).unwrap_or(INTERNAL)
}

/// # Safety
/// The engine must be live and exclusive; source must be readable for len bytes.
/// The returned result is independently owned and must be freed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_run(engine: *mut Engine, source: *const u8, len: usize, statements: u8) -> *mut ResultHandle {
    guarded_result(|| {
        let Some(_lease) = EngineLease::acquire(engine) else {
            return ResultHandle::error(INVALID_ARGUMENT, "engine is null, active, or not owned by this thread");
        };
        let Some(engine) = (unsafe { engine.as_mut() }) else {
            return ResultHandle::error(INVALID_ARGUMENT, "null engine");
        };
        if len > MAX_SOURCE { return ResultHandle::error(INVALID_ARGUMENT, "source exceeds size limit"); }
        let source = match unsafe { text(source, len) } {
            Ok(source) => source,
            Err(error) => return ResultHandle::error(INVALID_ARGUMENT, error),
        };
        let execution = if statements == 0 { engine.0.run(&source) } else { engine.0.run_statements(&source) };
        execution_result(execution)
    })
}

fn execution_result(execution: Result<ExecutionResult, PayjarError>) -> ResultHandle {
    match execution {
        Ok(output) => ResultHandle { kind: OK, exit_code: 0, stdout: output.stdout, stderr: output.stderr, message: String::new() },
        Err(error) => {
            let (kind, exit_code) = match error.kind {
                PayjarErrorKind::Lex => (LEX, 0),
                PayjarErrorKind::Parse => (PARSE, 0),
                PayjarErrorKind::Runtime => (RUNTIME, 0),
                PayjarErrorKind::Unsupported => (UNSUPPORTED, 0),
                PayjarErrorKind::ExitRequested(code) => (EXIT_REQUESTED, code),
                PayjarErrorKind::Io => (IO, 0),
                PayjarErrorKind::Internal => (INTERNAL, 0),
            };
            ResultHandle { kind, exit_code, stdout: error.output.stdout, stderr: error.output.stderr, message: error.message }
        }
    }
}

/// # Safety
/// Engine must be live and exclusive on its creating thread. Entry and files
/// must point to readable UTF-8 bytes for the respective lengths. The result
/// is owned by the caller and must be freed exactly once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_run_workspace(engine: *mut Engine, entry: *const u8, entry_len: usize,
    files_json: *const u8, files_len: usize) -> *mut ResultHandle {
    guarded_result(|| {
        let Some(_lease) = EngineLease::acquire(engine) else {
            return ResultHandle::error(INVALID_ARGUMENT, "engine is null, active, or not owned by this thread");
        };
        let Some(engine) = (unsafe { engine.as_mut() }) else {
            return ResultHandle::error(INVALID_ARGUMENT, "null engine");
        };
        if entry_len > 1024 { return ResultHandle::error(INVALID_ARGUMENT, "entry path exceeds size limit"); }
        let entry = match unsafe { text(entry, entry_len) } {
            Ok(value) => value, Err(error) => return ResultHandle::error(INVALID_ARGUMENT, error),
        };
        if files_len > 52 * 1024 * 1024 {
            return ResultHandle::error(INVALID_ARGUMENT, "workspace JSON exceeds size limit");
        }
        let json = match unsafe { text(files_json, files_len) } {
            Ok(value) => value, Err(error) => return ResultHandle::error(INVALID_ARGUMENT, error),
        };
        let files = match serde_json::from_str::<BTreeMap<String, String>>(&json) {
            Ok(files) => files,
            Err(error) => return ResultHandle::error(INVALID_ARGUMENT, format!("invalid workspace: {error}")),
        };
        if files.len() > 512 || files.values().any(|source| source.len() > 1024 * 1024)
            || files.values().map(String::len).sum::<usize>() > 8 * 1024 * 1024 {
            return ResultHandle::error(INVALID_ARGUMENT, "workspace source limits exceeded");
        }
        execution_result(engine.0.run_workspace(&entry, &files))
    })
}

/// Callback response memory remains owned by the caller and readable until
/// the next callback or until pj_run_with_host returns, whichever comes first.
pub type HostCallback = unsafe extern "C" fn(*mut std::ffi::c_void, *const u8, usize, *mut Bytes) -> i32;

/// # Safety
/// All buffers must be readable for their lengths. Engine is live, exclusive
/// and thread-affine. Callback/context remain valid during this synchronous
/// call. Callback must not re-enter, reset or free this engine, or unwind
/// across the C ABI. Response memory must remain readable as documented.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_run_with_host(
    engine: *mut Engine, source: *const u8, source_len: usize, statements: u8,
    allowed_json: *const u8, allowed_len: usize,
    callback: Option<HostCallback>, context: *mut std::ffi::c_void,
) -> *mut ResultHandle {
    guarded_result(|| {
        let Some(_lease) = EngineLease::acquire(engine) else {
            return ResultHandle::error(INVALID_ARGUMENT, "engine is null, active, or not owned by this thread");
        };
        let Some(engine) = (unsafe { engine.as_mut() }) else {
            return ResultHandle::error(INVALID_ARGUMENT, "null engine");
        };
        let Some(callback) = callback else {
            return ResultHandle::error(INVALID_ARGUMENT, "null host callback");
        };
        if allowed_len > 1024 * 1024 {
            return ResultHandle::error(INVALID_ARGUMENT, "host allowlist exceeds size limit");
        }
        if source_len > MAX_SOURCE { return ResultHandle::error(INVALID_ARGUMENT, "source exceeds size limit"); }
        let source = match unsafe { text(source, source_len) } {
            Ok(value) => value, Err(error) => return ResultHandle::error(INVALID_ARGUMENT, error),
        };
        let allowed = match unsafe { text(allowed_json, allowed_len) } {
            Ok(value) => value, Err(error) => return ResultHandle::error(INVALID_ARGUMENT, error),
        };
        let allowed = match serde_json::from_str::<BTreeMap<String, Vec<String>>>(&allowed) {
            Ok(value) => value, Err(error) => return ResultHandle::error(INVALID_ARGUMENT, error.to_string()),
        };
        if allowed.values().map(Vec::len).sum::<usize>() > 256 {
            return ResultHandle::error(INVALID_ARGUMENT, "too many host functions");
        }
        let mut packages = HostPackages::default();
        for (package, functions) in allowed {
            for function in functions {
                let package_name = package.clone();
                let function_name = function.clone();
                let result = packages.register(&package, &function, move |args| {
                    let request = serde_json::to_vec(&serde_json::json!({
                        "package": package_name, "function": function_name, "args": args,
                    })).map_err(|e| e.to_string())?;
                    if request.len() > 8 * 1024 * 1024 { return Err("host request exceeds size limit".into()); }
                    let mut response = Bytes::empty();
                    let status = unsafe { callback(context, request.as_ptr(), request.len(), &mut response) };
                    if response.len > 8 * 1024 * 1024 { return Err("host response exceeds size limit".into()); }
                    let response = unsafe { text(response.data, response.len) }?;
                    if status != 0 { return Err(if response.is_empty() { "host callback failed".into() } else { response.to_owned() }); }
                    serde_json::from_str(&response).map_err(|e| format!("invalid host response JSON: {e}"))
                });
                if let Err(message) = result { return ResultHandle::error(INVALID_ARGUMENT, message); }
            }
        }
        execution_result(engine.0.run_with_host_packages(&source, statements != 0, packages))
    })
}

/// # Safety
/// result must be null or a live result pointer; returned views expire at free.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_result_kind(result: *const ResultHandle) -> i32 {
    unsafe { result.as_ref() }.map_or(INVALID_ARGUMENT, |r| r.kind)
}

/// # Safety
/// result must be null or a live result pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_result_exit_code(result: *const ResultHandle) -> i32 {
    unsafe { result.as_ref() }.map_or(0, |r| r.exit_code)
}

macro_rules! result_bytes {
    ($function:ident, $field:ident) => {
        /// # Safety
        /// result must be null or live. The returned bytes borrow the result.
        #[unsafe(no_mangle)]
        pub unsafe extern "C" fn $function(result: *const ResultHandle) -> Bytes {
            unsafe { result.as_ref() }.map_or_else(Bytes::empty, |r| Bytes::from_str(&r.$field))
        }
    };
}

result_bytes!(pj_result_stdout, stdout);
result_bytes!(pj_result_stderr, stderr);
result_bytes!(pj_result_message, message);

/// # Safety
/// result must be null or an exclusively owned result pointer returned by pj_run.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pj_result_free(result: *mut ResultHandle) {
    if !result.is_null() {
        drop(unsafe { Box::from_raw(result) });
    }
}
