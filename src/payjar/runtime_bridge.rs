//! Language-independent foreign runtime transport and remote values.
use super::{Value, runtime_error};
use serde_json::{Value as Json, json};
use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, String>;
type Shared = Rc<RefCell<Worker>>;

/// Adapters only supply a worker and runtime executable; all IPC and values
/// are shared. The evaluator is independent of the set of adapters.
trait RuntimeAdapter {
    fn language(&self) -> &'static str;
    fn executable(&self) -> &'static str;
    fn override_env(&self) -> &'static str;
    fn suffix(&self) -> &'static str;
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

struct Worker {
    child: Child,
    input: Option<Sender<String>>,
    output: Receiver<Result<Json>>,
    serial: u64,
    language: String,
    failed: bool,
    _script: tempfile::TempPath,
}
impl Worker {
    fn start(adapter: &dyn RuntimeAdapter, project: &Path, root: &Path) -> Result<Self> {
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
        if adapter.language() == "python" { command.arg("-I"); }
        let mut child = command.arg(&*script).arg(root)
            .current_dir(project).stdin(Stdio::piped()).stdout(Stdio::piped())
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
            for line in BufReader::new(stdout).lines() {
                let line = match line {
                    Ok(line) => line,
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
            language: adapter.language().into(), failed: false, _script: script })
    }
    fn terminate(&mut self) {
        self.failed = true;
        self.input.take();
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
    fn request(&mut self, mut q: Json) -> Result<Json> {
        super::sdk::deny_if_embedded("foreign runtime request");
        if self.failed { return Err(format!("{} runtime is no longer available", self.language)); }
        self.serial += 1;
        q["id"] = json!(self.serial);
        let sent = self.input.as_ref().is_some_and(|s| s.send(q.to_string()).is_ok());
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
}
impl Drop for Worker {
    fn drop(&mut self) {
        if !self.failed {
            if let Some(s) = self.input.take() {
                let _ = s.send(json!({"op":"shutdown"}).to_string());
            }
            let until = Instant::now() + Duration::from_millis(200);
            while Instant::now() < until {
                if matches!(self.child.try_wait(), Ok(Some(_))) { return; }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        self.terminate();
    }
}

#[derive(Default)]
pub struct BridgeManager {
    workers: HashMap<String, Shared>,
}
impl BridgeManager {
    pub fn import(&mut self, project: &Path, name: &str) -> Result<Value> {
        super::sdk::deny_if_embedded("foreign package import");
        let path = project.join(".pjpm/foreign.json");
        let metadata: Json = if path.is_file() {
            serde_json::from_str(&fs::read_to_string(&path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("Invalid foreign package metadata: {e}"))?
        } else { json!({}) };
        let project = project.canonicalize().map_err(|e| e.to_string())?;
        let (base, suffix) = name.split_once('.').unwrap_or((name, ""));
        let mut registry_root = None;
        let mut registry_record = None;
        let lock_path = project.join("pjpm.lock");
        if lock_path.is_file() {
            let lock: Json = serde_json::from_str(&fs::read_to_string(&lock_path).map_err(|e| e.to_string())?)
                .map_err(|e| format!("Invalid pjpm.lock: {e}"))?;
            if let Some(entry) = lock["packages"].as_array().and_then(|p| p.iter().find(|r| r["name"].as_str() == Some(base))) {
                let version = entry["version"].as_str().ok_or("Missing locked version")?;
                if version.is_empty() || matches!(version, "." | "..")
                    || !version.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b,b'.'|b'_'|b'-'|b'+')) {
                    return Err("Invalid locked version".into());
                }
                let cache = project.join(".pjpm/packages");
                let dir = cache.join(base).join(version);
                if dir.is_dir() {
                    let actual = dir.canonicalize().map_err(|e| e.to_string())?;
                    if !actual.starts_with(&cache) { return Err("Registry package escapes cache".into()); }
                    let marker = actual.join(".pjpm-bridge.json");
                    if marker.is_file() {
                        registry_record = Some(serde_json::from_str::<Json>(&fs::read_to_string(marker).map_err(|e| e.to_string())?)
                            .map_err(|e| format!("Invalid registry bridge metadata: {e}"))?);
                        registry_root = Some(actual.join(".pjpm-runtime"));
                    }
                }
            }
        }
        let record = registry_record.as_ref().or_else(|| metadata.get(base));
        let (language, module, stdlib) = if let Some(record) = record {
            (record["language"].as_str().ok_or("Missing package language")?,
             record["module"].as_str().ok_or("Missing package import name")?, false)
        } else { ("python", base, true) };
        let adapters: [&dyn RuntimeAdapter; 3] = [&Python, &Node, &Lua];
        let adapter = adapters.into_iter().find(|a| a.language() == language)
            .ok_or_else(|| format!("No runtime adapter for {language}"))?;
        let separator = adapter.submodule_separator();
        let module = if suffix.is_empty() { module.to_string() }
            else { format!("{module}{separator}{}", suffix.replace('.', separator)) };
        if !module.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '@'))
            || module.split('/').any(|p| p.is_empty() || p == "." || p == "..") {
            return Err("Invalid foreign module name".into());
        }
        let root = registry_root.unwrap_or_else(|| project.join(".pjpm/foreign").join(language));
        let key = format!("{}:{}", root.display(), language);
        if !self.workers.contains_key(&key) {
            self.workers.insert(key.clone(), Rc::new(RefCell::new(Worker::start(adapter, &project, &root)?)));
        }
        let worker = self.workers[&key].clone();
        let result = worker.borrow_mut().request(json!({"op":"import","module":module,"stdlib":stdlib}));
        decode(&worker, result?)
    }
}

#[derive(Clone)]
pub struct Remote {
    worker: Shared,
    id: u64,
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
        Json::Object(ref o) if o.contains_key("ref") => Value::Foreign(Remote {
            worker: worker.clone(), id: o["ref"].as_u64().ok_or("Invalid remote handle")?,
        }),
        _ => return Err("Invalid bridge value".into()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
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
    }
}
