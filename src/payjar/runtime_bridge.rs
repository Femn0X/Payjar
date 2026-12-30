//! Language-independent foreign runtime transport and remote values.
use super::{Value, runtime_error};
use serde_json::{Value as Json, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::rc::{Rc, Weak};
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, String>;
type Shared = Rc<RefCell<Worker>>;
const MAX_FRAME: usize = 8 * 1024 * 1024;

thread_local! {
    static ACTIVE_WORKERS: RefCell<Vec<Weak<RefCell<Worker>>>> = const { RefCell::new(Vec::new()) };
}

/// process::exit does not unwind Rust destructors. Native CLI exit paths call
/// this explicitly, including exit() and fatal built-in/parser diagnostics.
pub(super) fn shutdown_all() {
    ACTIVE_WORKERS.with(|workers| {
        let pending = std::mem::take(&mut *workers.borrow_mut());
        for weak in pending {
            if let Some(worker) = weak.upgrade() {
                if let Ok(mut worker) = worker.try_borrow_mut() { worker.shutdown(); }
            }
        }
    });
}

/// Adapters only supply a worker and runtime executable; all IPC and values
/// are shared. The evaluator is independent of the set of adapters.
trait RuntimeAdapter {
    fn language(&self) -> &'static str;
    fn executable(&self) -> &'static str;
    fn override_env(&self) -> &'static str;
    fn suffix(&self) -> &'static str;
    fn native_local(&self) -> bool { false }
    fn submodule_separator(&self) -> &'static str { "." }
    fn source(&self) -> &'static str;
}

struct Python;
impl RuntimeAdapter for Python {
    fn language(&self) -> &'static str { "python" }
    fn executable(&self) -> &'static str { if cfg!(windows) { "python" } else { "python3" } }
    fn override_env(&self) -> &'static str { "PAYJAR_PYTHON" }
    fn suffix(&self) -> &'static str { ".py" }
    fn source(&self) -> &'static str { include_str!("bridge/python.py") }
}
// Native Rust packages use the same isolated Python transport, but dispatch
// explicitly through the stable C ABI instead of importing Python modules.
struct NativeRust;
impl RuntimeAdapter for NativeRust {
    fn language(&self) -> &'static str { "rust" }
    fn executable(&self) -> &'static str { if cfg!(windows) { "python" } else { "python3" } }
    fn override_env(&self) -> &'static str { "PAYJAR_PYTHON" }
    fn suffix(&self) -> &'static str { ".py" }
    fn source(&self) -> &'static str { include_str!("bridge/python.py") }
}
struct Node;
impl RuntimeAdapter for Node {
    fn language(&self) -> &'static str { "javascript" }
    fn executable(&self) -> &'static str { "node" }
    fn override_env(&self) -> &'static str { "PAYJAR_NODE" }
    fn suffix(&self) -> &'static str { ".cjs" }
    fn submodule_separator(&self) -> &'static str { "/" }
    fn source(&self) -> &'static str { include_str!("bridge/node.cjs") }
}
struct Lua;
impl RuntimeAdapter for Lua {
    fn language(&self) -> &'static str { "lua" }
    fn executable(&self) -> &'static str { "lua" }
    fn override_env(&self) -> &'static str { "PAYJAR_LUA" }
    fn suffix(&self) -> &'static str { ".lua" }
    fn source(&self) -> &'static str { include_str!("bridge/lua.lua") }
}

struct Ruby;
impl RuntimeAdapter for Ruby {
    fn language(&self) -> &'static str { "ruby" }
    fn executable(&self) -> &'static str { "ruby" }
    fn override_env(&self) -> &'static str { "PAYJAR_RUBY" }
    fn suffix(&self) -> &'static str { ".rb" }
    fn submodule_separator(&self) -> &'static str { "/" }
    fn source(&self) -> &'static str { include_str!("bridge/ruby.rb") }
}
struct Php;
impl RuntimeAdapter for Php {
    fn language(&self) -> &'static str { "php" }
    fn executable(&self) -> &'static str { "php" }
    fn override_env(&self) -> &'static str { "PAYJAR_PHP" }
    fn suffix(&self) -> &'static str { ".php" }
    fn submodule_separator(&self) -> &'static str { "/" }
    fn source(&self) -> &'static str { include_str!("bridge/php.php") }
}

struct LocalNative(&'static str);
impl RuntimeAdapter for LocalNative {
    fn native_local(&self) -> bool { true }
    fn language(&self) -> &'static str { self.0 }
    fn executable(&self) -> &'static str { if cfg!(windows) { "python" } else { "python3" } }
    fn override_env(&self) -> &'static str { "PAYJAR_PYTHON" }
    fn suffix(&self) -> &'static str { ".py" }
    fn submodule_separator(&self) -> &'static str { "/" }
    fn source(&self) -> &'static str { include_str!("bridge/python.py") }
}
struct Java;
impl RuntimeAdapter for Java {
    fn language(&self) -> &'static str { "java" }
    fn executable(&self) -> &'static str { "java" }
    fn override_env(&self) -> &'static str { "PAYJAR_JAVA" }
    fn suffix(&self) -> &'static str { ".java" }
    fn source(&self) -> &'static str { include_str!("bridge/java.java") }
}

struct Worker {
    child: Child,
    input: Option<Sender<String>>,
    output: Receiver<Result<Json>>,
    serial: u64,
    language: String,
    failed: bool,
    pending_releases: Rc<RefCell<Vec<u64>>>,
    _script: tempfile::TempPath,
}
impl Worker {
    fn start(adapter: &dyn RuntimeAdapter, project: &Path, root: &Path, environment_python: bool) -> Result<Self> {
        super::sdk::deny_if_embedded("foreign runtime startup");
        let project = project.canonicalize().map_err(|e| format!("Cannot resolve project: {e}"))?;
        if root.exists() {
            let actual = root.canonicalize().map_err(|e| e.to_string())?;
            if !actual.starts_with(&project) {
                return Err("Foreign package directory escapes the project".into());
            }
        }
        let mut file = tempfile::Builder::new().suffix(adapter.suffix()).tempfile()
            .map_err(|e| e.to_string())?;
        file.write_all(adapter.source().as_bytes()).map_err(|e| e.to_string())?;
        let script = file.into_temp_path();
        let executable = std::env::var_os(adapter.override_env())
            .unwrap_or_else(|| adapter.executable().into());
        let mut command = Command::new(&executable);
        // Managed Python and native ABI workers do not process site packages.
        // Explicit environment imports retain isolated mode but enable the
        // selected interpreter's site initialization (including its venv).
        if matches!(adapter.language(), "python" | "rust" | "c" | "cpp" | "go") {
            command.arg("-I");
            if !environment_python { command.arg("-S"); }
        }
        command.arg(&*script).arg(root);
        if adapter.native_local() { command.arg("--native-local"); }
        else if adapter.language() == "rust" { command.arg("--native-rust"); }
        if environment_python { command.arg("--environment-python"); }
        // Full project reverse calls use a distinct CLI process and named
        // target, never reenter this worker's active evaluator.
        command.env("PAYJAR_EXECUTABLE", std::env::current_exe().map_err(|e| e.to_string())?);
        let mut child = command.current_dir(project).stdin(Stdio::piped()).stdout(Stdio::piped())
            .stderr(Stdio::inherit()).spawn().map_err(|e| format!(
                "Cannot start {} runtime ({:?}): {}. Install {} or set {}.",
                adapter.language(), executable, e, adapter.executable(), adapter.override_env()))?;
        let mut stdin = child.stdin.take().expect("piped stdin");
        let stdout = child.stdout.take().expect("piped stdout");
        let (input, requests) = mpsc::channel::<String>();
        std::thread::spawn(move || {
            for request in requests {
                if writeln!(stdin, "{request}").and_then(|_| stdin.flush()).is_err() { break; }
            }
        });
        let (responses, output) = mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut bytes = Vec::new();
                match reader.by_ref().take((MAX_FRAME + 1) as u64).read_until(b'\n', &mut bytes) {
                    Ok(0) => break,
                    Ok(_) if bytes.len() <= MAX_FRAME => {}
                    Ok(_) => { let _ = responses.send(Err("bridge frame exceeds 8 MiB".into())); break; }
                    Err(e) => { let _ = responses.send(Err(e.to_string())); break; }
                }
                let line = match std::str::from_utf8(&bytes) {
                    Ok(line) => line.trim_end_matches(['\r', '\n']),
                    Err(e) => { let _ = responses.send(Err(e.to_string())); break; }
                };
                if let Some(payload) = line.strip_prefix("PJBRIDGE ") {
                    if responses.send(serde_json::from_str(payload).map_err(|e| e.to_string())).is_err() { break; }
                } else {
                    eprintln!("{line}");
                }
            }
        });
        Ok(Self { child, input: Some(input), output, serial: 0,
            language: adapter.language().into(), failed: false,
            pending_releases: Rc::new(RefCell::new(Vec::new())), _script: script })
    }
    fn terminate(&mut self) {
        if self.failed { return; }
        self.failed = true;
        self.input.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    fn request(&mut self, q: Json) -> Result<Json> {
        super::sdk::deny_if_embedded("foreign runtime request");
        // A dropped Rust handle must never do IPC from Drop (it might be
        // inside an existing worker borrow). Flush queued leases before the
        // next request instead. The Python/native transport owns refcounts.
        let pending = std::mem::take(&mut *self.pending_releases.borrow_mut());
        for batch in pending.chunks(1024) {
            if let Err(error) = self.request_wire(json!({"op":"release","objects":batch})) {
                self.terminate();
                return Err(error);
            }
        }
        self.request_wire(q)
    }
    fn request_wire(&mut self, mut q: Json) -> Result<Json> {
        if self.failed { return Err(format!("{} runtime is no longer available", self.language)); }
        self.serial += 1;
        q["id"] = json!(self.serial);
        let frame = q.to_string();
        if frame.len() >= MAX_FRAME { return Err("bridge request exceeds 8 MiB".into()); }
        let sent = self.input.as_ref().is_some_and(|s| s.send(frame).is_ok());
        if !sent {
            self.terminate();
            return Err(format!("{} runtime input closed", self.language));
        }
        let response = match self.output.recv_timeout(Duration::from_secs(30)) {
            Ok(Ok(response)) => response,
            other => {
                self.terminate();
                return Err(format!("{} bridge transport failed: {other:?}", self.language));
            }
        };
        if response["id"].as_u64() != Some(self.serial) {
            self.terminate();
            return Err("Foreign runtime returned mismatched request ID".into());
        }
        if let Some(error) = response["error"].as_str() {
            return Err(format!("{}: {error}", self.language));
        }
        response.get("result").cloned().ok_or_else(|| "Missing bridge result".into())
    }
    fn shutdown(&mut self) {
        if self.failed { return; }
        if let Some(s) = self.input.take() {
            let _ = s.send(json!({"op":"shutdown"}).to_string());
        }
        let until = Instant::now() + Duration::from_millis(200);
        while Instant::now() < until {
            match self.child.try_wait() {
                Ok(Some(_)) => { self.failed = true; return; }
                Err(_) => break,
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
            }
        }
        self.terminate();
    }
}
impl Drop for Worker {
    fn drop(&mut self) { self.shutdown(); }
}

#[derive(Default)]
pub struct BridgeManager {
    workers: HashMap<String, Shared>,
}
impl Drop for BridgeManager {
    fn drop(&mut self) {
        // Payjar lists and maps can contain reference cycles. End the
        // process at environment shutdown even when a handle is still held.
        for worker in self.workers.values() {
            if let Ok(mut worker) = worker.try_borrow_mut() { worker.shutdown(); }
        }
    }
}
impl BridgeManager {
    pub fn import(&mut self, project: &Path, name: &str) -> Result<Value> {
        super::sdk::deny_if_embedded("foreign package import");
        let (selector, name) = match name.split_once(':') {
            Some(("python" | "pypi", name)) => (Some("python"), name),
            Some(("npm" | "node" | "javascript", name)) => (Some("javascript"), name),
            Some(("lua" | "luarocks", name)) => (Some("lua"), name),
            Some(("ruby", name)) => (Some("ruby"), name),
            Some(("php", name)) => (Some("php"), name),
            Some(("c", name)) => (Some("c"), name),
            Some(("cpp" | "c++", name)) => (Some("cpp"), name),
            Some(("go" | "golang", name)) => (Some("go"), name),
            Some(("java", name)) => (Some("java"), name),
            Some(("registry", name)) => (Some("registry"), name),
            Some(("rust", name)) => (Some("rust"), name),
            Some((other, _)) => return Err(format!("Unknown runtime selector {other}")),
            None => (None, name),
        };
        // Rust paths use `::`; normalize them to the bridge's dotted module
        // representation while retaining the language-qualified import syntax.
        let name = if selector == Some("rust") { name.replace("::", ".") } else { name.to_string() };
        if !name.split('.').all(|segment| !segment.is_empty()
            && segment.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))) {
            return Err("Invalid foreign package alias".into());
        }
        // Curated native standard-library imports are local and never trigger PJPM.
        // std.env is implemented by the worker and does not need a compiled adapter.
        let native_std = (matches!(selector, Some("c" | "cpp" | "rust" | "go"))
            && matches!(name.as_str(), "std" | "std.math" | "std.string"))
            || (selector == Some("rust") && name == "std.env");
        let local_runtime = native_std || matches!(selector, Some("ruby" | "php" | "c" | "cpp" | "go" | "java"));
        let path = project.join(".pjpm/foreign.json");
        if !local_runtime && (path.is_symlink() || path.parent().is_some_and(Path::is_symlink)) { return Err("Unsafe foreign metadata path".into()); }
        let metadata: Json = if !local_runtime && path.is_file() {
            serde_json::from_str(&fs::read_to_string(&path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("Invalid foreign package metadata: {e}"))?
        } else { json!({}) };
        if !metadata.is_object() {
            return Err("Invalid foreign package metadata: expected an object".into());
        }
        let project = project.canonicalize().map_err(|e| e.to_string())?;
        let (base, suffix) = name.split_once('.').unwrap_or((name.as_str(), ""));
        let mut registry_root = None;
        let mut registry_record = None;
        let lock_path = project.join("pjpm.lock");
        let foreign_record = metadata.get(base);
        if let Some(record) = foreign_record {
            if !matches!(record["language"].as_str(), Some("python" | "javascript" | "lua"))
                || record["module"].as_str().is_none() {
                return Err(format!("{base}: invalid foreign alias metadata; run pjpm install"));
            }
        }
        let registry_selected = !local_runtime && matches!(selector, None | Some("registry" | "rust"));
        if registry_selected && lock_path.is_symlink() {
            return Err("Unsafe registry lockfile path".into());
        }
        if registry_selected && lock_path.is_file() {
            let lock: Json = serde_json::from_str(&fs::read_to_string(&lock_path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("Invalid pjpm.lock: {e}"))?;
            let packages = lock["packages"].as_array().ok_or("Invalid pjpm.lock: missing packages array")?;
            if let Some(entry) = packages.iter().find(|r| r["name"].as_str() == Some(base)) {
                if selector.is_none() && foreign_record.is_some() {
                    return Err(format!("{base}: ambiguous import; both registry and foreign alias are declared. Use an explicit runtime import (e.g. import \"registry:{base}\" as {base}; or import \"python:{base}\" as {base};), or assign a distinct foreign alias with pjpm add --as"));
                }
                let version = entry["version"].as_str().ok_or("Missing locked version")?;
                if version.is_empty() || matches!(version, "." | "..")
                    || !version.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'.'|b'_'|b'-'|b'+')) {
                    return Err("Invalid locked version".into());
                }
                let cache = project.join(".pjpm/packages");
                let dir = cache.join(base).join(version);
                if cache.is_symlink() || cache.join(base).is_symlink() || dir.is_symlink() {
                    return Err("Unsafe registry package cache path".into());
                }
                if dir.is_dir() {
                    let actual = dir.canonicalize().map_err(|e| e.to_string())?;
                    if !actual.starts_with(&cache) { return Err("Registry package escapes cache".into()); }
                    let marker = actual.join(".pjpm-bridge.json");
                    if marker.is_symlink() { return Err("Unsafe registry runtime metadata path".into()); }
                    if marker.is_file() {
                        registry_record = Some(serde_json::from_str::<Json>(&fs::read_to_string(marker).map_err(|e| e.to_string())?)
                            .map_err(|e| format!("Invalid registry bridge metadata: {e}"))?);
                        registry_root = Some(actual.join(".pjpm-runtime"));
                    }
                }
                if registry_record.is_none() {
                    return Err(format!("{base}: locked package has no prepared runtime; run pjpm install"));
                }
            }
        }
        if !local_runtime && matches!(selector, Some("registry" | "rust")) && registry_record.is_none() {
            return Err(format!("{base}: no locked registry runtime; run pjpm add {base} and pjpm install"));
        }
        let record = if registry_selected {
            registry_record.as_ref().or(foreign_record)
        } else {
            foreign_record.filter(|r| r["language"].as_str() == selector)
        };
        let environment_python = selector == Some("python") && record.is_none();
        let (language, module, stdlib) = if local_runtime {
            (selector.expect("local runtime selector"), base, false)
        } else if let Some(record) = record {
            (record["language"].as_str().ok_or("Missing package language")?,
             record["module"].as_str().ok_or("Missing package import name")?, false)
        } else if environment_python {
            ("python", base, false)
        } else if selector.is_some() {
            return Err(format!("{base}: no matching foreign alias; install with pjpm add or choose the correct alias"));
        } else { ("python", base, true) };
        if selector == Some("rust") && language != "rust" {
            return Err(format!("{base}: locked registry package is not native Rust"));
        }
        if language == "rust" && !native_std && (registry_root.is_none() || !suffix.is_empty()) {
            return Err("Native Rust imports require a locked registry package without submodules".into());
        }
        let adapters: [&dyn RuntimeAdapter; 10] = [&Python, &Node, &Lua, &NativeRust, &Ruby, &Php, &LocalNative("c"), &LocalNative("cpp"), &LocalNative("go"), &Java];
        let local_rust = LocalNative("rust");
        let adapter: &dyn RuntimeAdapter = if native_std && language == "rust" {
            &local_rust
        } else {
            adapters.into_iter().find(|a| a.language() == language)
                .ok_or_else(|| format!("No runtime adapter for {language}"))?
        };
        let separator = adapter.submodule_separator();
        let module = if suffix.is_empty() { module.to_string() }
            else { format!("{module}{separator}{}", suffix.replace('.', separator)) };
        if !module.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '@'))
            || module.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
            return Err("Invalid foreign module name".into());
        }
        let root = if local_runtime { project.join("foreign").join(language) }
        else if environment_python { project.clone() } else {
            registry_root.unwrap_or_else(|| project.join(".pjpm/foreign").join(language))
        };
        if !environment_python && (root.is_symlink()
            || root.parent().is_some_and(Path::is_symlink)) {
            return Err("Unsafe foreign runtime directory".into());
        }
        if local_runtime && !root.is_dir() && !(selector == Some("rust") && name == "std.env") {
            return Err(format!("{base}: missing project runtime directory foreign/{language}"));
        }
        if !stdlib && !environment_python && !root.is_dir()
            && !(selector == Some("rust") && name == "std.env") {
            return Err(format!("{base}: missing runtime package cache; run pjpm install"));
        }
        let key = format!("{}:{}:{}", root.display(), language, environment_python);
        // A failed worker cannot serve new imports. Old handles keep their
        // failed worker and do not silently migrate into a new object table.
        if self.workers.get(&key).is_some_and(|worker| worker.borrow().failed) {
            self.workers.remove(&key);
        }
        if !self.workers.contains_key(&key) {
            let worker = Rc::new(RefCell::new(Worker::start(adapter, &project, &root, environment_python)?));
            ACTIVE_WORKERS.with(|workers| {
                let mut workers = workers.borrow_mut();
                workers.retain(|entry| entry.strong_count() > 0);
                workers.push(Rc::downgrade(&worker));
            });
            self.workers.insert(key.clone(), worker);
        }
        let worker = self.workers[&key].clone();
        let result = worker.borrow_mut().request(json!({"op":"import","module":module,"stdlib":stdlib,"native_std":native_std}));
        decode(&worker, result?)
    }
}

// Each decoded Python reference owns one lease; Rust clones share it.
struct RemoteLease {
    id: u64,
    pending: Rc<RefCell<Vec<u64>>>,
}
impl Drop for RemoteLease {
    fn drop(&mut self) {
        self.pending.borrow_mut().push(self.id);
    }
}

#[derive(Clone)]
pub struct Remote {
    worker: Shared,
    id: u64,
    _lease: Option<Rc<RemoteLease>>,
}
impl fmt::Debug for Remote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Remote").field("id", &self.id).finish()
    }
}
impl Remote {
    pub fn same(&self, other: &Self) -> bool {
        self.id == other.id && Rc::ptr_eq(&self.worker, &other.worker)
    }
    fn request(&self, mut q: Json) -> Result<Json> {
        q["object"] = json!(self.id);
        self.worker.borrow_mut().request(q)
    }
    fn value(&self, q: Json) -> Value {
        let result = self.request(q).and_then(|v| decode(&self.worker, v));
        result.unwrap_or_else(|e| runtime_error(e))
    }
    fn encode(&self, v: &Value) -> Json {
        encode(&self.worker, v, 0).unwrap_or_else(|e| runtime_error(e))
    }
    fn args(&self, args: &[Value]) -> Vec<Json> {
        args.iter().map(|v| self.encode(v)).collect()
    }
    pub fn get(&self, name: &str) -> Value { self.value(json!({"op":"get","name":name})) }
    pub fn set(&self, name: &str, value: &Value) {
        self.value(json!({"op":"set","name":name,"value":self.encode(value)}));
    }
    pub fn call(&self, args: &[Value]) -> Value { self.value(json!({"op":"call","args":self.args(args)})) }
    pub fn member_call(&self, name: &str, args: &[Value]) -> Value {
        self.value(json!({"op":"member_call","name":name,"args":self.args(args)}))
    }
    pub fn index(&self, key: &Value) -> Value { self.value(json!({"op":"index","key":self.encode(key)})) }
    pub fn index_set(&self, key: &Value, value: &Value) {
        self.value(json!({"op":"index_set","key":self.encode(key),"value":self.encode(value)}));
    }
    pub fn len(&self) -> Value { self.value(json!({"op":"len"})) }
    pub fn repr(&self) -> String {
        self.request(json!({"op":"repr"})).ok().and_then(|j| j.as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("<foreign object #{}>", self.id))
    }
    pub fn binary(&self, op: &str, other: &Value, reflected: bool) -> Value {
        self.value(json!({"op":"binary","operator":op,"value":self.encode(other),"reflected":reflected}))
    }
    pub fn display(&self) -> String {
        self.request(json!({"op":"display"})).ok().and_then(|j| j.as_str().map(str::to_owned))
            .unwrap_or_else(|| format!("<foreign object #{}>", self.id))
    }
    pub fn iter(&self) -> Box<dyn Iterator<Item=Value>> {
        let Value::Foreign(iter) = self.value(json!({"op":"iter"})) else {
            runtime_error("Foreign runtime did not return an iterator".into())
        };
        Box::new(std::iter::from_fn(move || {
            let next = iter.request(json!({"op":"next"})).unwrap_or_else(|e| runtime_error(e));
            if next["done"].as_bool() == Some(true) { None }
            else {
                Some(decode(&iter.worker, next["value"].clone()).unwrap_or_else(|e| runtime_error(e)))
            }
        }))
    }
}

fn encode(worker: &Shared, value: &Value, depth: usize) -> Result<Json> {
    if depth > 64 { return Err("Cyclic or deeply nested Payjar value".into()); }
    Ok(match value {
        Value::Null => Json::Null,
        Value::Bool(b) => json!(b),
        Value::Int(i) => json!({"int":i.to_string()}),
        Value::Float(f) if f.is_finite() => json!(f),
        Value::Str(s) => json!(s),
        Value::Foreign(r) if Rc::ptr_eq(&r.worker, worker) => json!({"ref":r.id}),
        Value::Foreign(_) => return Err("Cannot pass a remote object to a different runtime".into()),
        Value::List(l) => Json::Array(l.borrow().iter().map(|v| encode(worker,v,depth+1)).collect::<Result<Vec<_>>>()?),
        Value::Map(m) => json!({"map":m.borrow().iter().map(|(k,v)| Ok((k.clone(),encode(worker,v,depth+1)?))).collect::<Result<serde_json::Map<String,Json>>>()?}),
        _ => return Err("Unsupported Payjar value for foreign runtime".into()),
    })
}
fn decode(worker: &Shared, value: Json) -> Result<Value> {
    Ok(match value {
        Json::Null => Value::Null,
        Json::Bool(b) => Value::Bool(b),
        Json::String(s) => Value::Str(s),
        Json::Number(n) => Value::Float(n.as_f64().ok_or("Invalid foreign number")?),
        Json::Object(ref o) if o.contains_key("int") => Value::Int(o["int"].as_str()
            .ok_or("Invalid foreign integer")?.parse().map_err(|_| "Foreign integer outside i64 range")?),
        Json::Object(ref o) if o.contains_key("ref") => {
            let id = o["ref"].as_u64().ok_or("Invalid remote handle")?;
            let lease = {
                let w = worker.borrow();
                matches!(w.language.as_str(), "python" | "rust" | "ruby" | "php" | "c" | "cpp" | "go" | "java").then(|| Rc::new(RemoteLease {
                    id, pending: w.pending_releases.clone(),
                }))
            };
            Value::Foreign(Remote { worker: worker.clone(), id, _lease: lease })
        },
        _ => return Err("Invalid bridge value".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn runtime_qualified_imports_resolve_collisions_without_fallback() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path();
        let managed = project.join(".pjpm/foreign/python");
        let registry = project.join(".pjpm/packages/collisionfixture/1.0.0");
        fs::create_dir_all(&managed).unwrap();
        fs::create_dir_all(registry.join(".pjpm-runtime")).unwrap();
        fs::write(managed.join("collisionfixture.py"), "VALUE = 42\n").unwrap();
        fs::write(project.join(".pjpm/foreign.json"),
            r#"{"collisionfixture":{"language":"python","module":"collisionfixture"}}"#).unwrap();
        fs::write(project.join("pjpm.lock"),
            r#"{"packages":[{"name":"collisionfixture","version":"1.0.0"}]}"#).unwrap();
        fs::write(registry.join(".pjpm-bridge.json"),
            r#"{"language":"rust","module":"collisionfixture"}"#).unwrap();

        let mut manager = BridgeManager::default();
        assert!(manager.import(project, "collisionfixture").unwrap_err().contains("ambiguous import"));
        let Value::Foreign(module) = manager.import(project, "python:collisionfixture").unwrap()
            else { panic!("expected managed Python module") };
        assert_eq!(module.get("VALUE").as_int(), 42);
        assert!(manager.import(project, "rust:collisionfixture").unwrap_err().contains("missing or unsafe native library"));
        fs::remove_file(registry.join(".pjpm-bridge.json")).unwrap();
        assert!(manager.import(project, "registry:collisionfixture").unwrap_err().contains("no prepared runtime"));
        // Selecting Python explicitly must not fall through to a broken registry entry.
        let Value::Foreign(again) = manager.import(project, "python:collisionfixture").unwrap()
            else { panic!("expected Python module") };
        assert!(module.same(&again));
    }

    #[test]
    fn explicit_environment_worker_is_separate_and_excludes_project_cwd() {
        let root = tempfile::tempdir().unwrap();
        let project = root.path();
        fs::write(project.join("payjar_cwd_only_fixture.py"), "VALUE = 42\n").unwrap();
        let mut manager = BridgeManager::default();
        let Value::Foreign(managed) = manager.import(project, "collections").unwrap()
            else { panic!("expected managed Python module") };
        let Value::Foreign(environment) = manager.import(project, "python:collections").unwrap()
            else { panic!("expected environment Python module") };
        assert!(!managed.same(&environment));
        assert!(manager.import(project, "python:payjar_cwd_only_fixture").is_err());
    }

    #[test]
    fn python_remote_leases_follow_clones_and_independent_decodes() {
        let root = tempfile::tempdir().unwrap();
        let mut manager = BridgeManager::default();
        let Value::Foreign(module) = manager.import(root.path(), "collections").unwrap()
            else { panic!("module") };
        let Value::Foreign(first) = module.get("deque") else { panic!("deque") };
        let copy = first.clone();
        let Value::Foreign(second) = module.get("deque") else { panic!("deque") };
        assert!(first.same(&second));
        let id = first.id;
        drop(first);
        drop(second);
        // Flush the independently acquired lease; the clone still owns one.
        assert!(module.request(json!({"op":"display"})).is_ok());
        assert!(copy.request(json!({"op":"display"})).is_ok());
        drop(copy);
        assert!(module.request(json!({"op":"display"})).is_ok());
        let stale = module.worker.borrow_mut().request(json!({"op":"display","object":id}));
        assert!(stale.unwrap_err().contains("KeyError"));
        let Value::Foreign(fresh) = module.get("deque") else { panic!("deque") };
        assert_ne!(fresh.id, id);
    }

    #[test]
    fn python_stdlib_and_remote_identity() {
        let root = tempfile::tempdir().unwrap();
        let mut manager = BridgeManager::default();
        let Value::Foreign(module) = manager.import(root.path(), "collections").unwrap() else { panic!("module") };
        let obj = module.member_call("deque", &[Value::List(Rc::new(RefCell::new(vec![Value::Int(7)])))]);
        let Value::Foreign(obj) = obj else { panic!("deque") };
        obj.member_call("append", &[Value::Int(8)]);
        assert_eq!(obj.len().as_int(), 2);
        assert_eq!(obj.iter().map(|v| v.as_int()).collect::<Vec<_>>(), vec![7,8]);
        let Value::Foreign(again) = manager.import(root.path(), "collections").unwrap() else { panic!("module") };
        assert!(module.same(&again));
        assert!(manager.import(root.path(), "not_a_real_payjar_module").is_err());
        let worker = module.worker.clone();
        drop(manager);
        assert!(worker.borrow_mut().child.try_wait().unwrap().is_some());
        assert!(worker.borrow_mut().request(json!({"op":"display"})).is_err());
    }
}
