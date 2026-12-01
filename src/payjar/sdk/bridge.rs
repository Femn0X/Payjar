//! Explicit host capability registry. JSON-compatible values only.
use super::{abort, PayjarErrorKind};
use crate::payjar::Value;
use serde_json::{Value as Json, Number};
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

type Callback = dyn Fn(&[Json]) -> Result<Json, String>;

/// A collection of callbacks explicitly supplied by a trusted embedding host.
/// No discovery, import hooks, subprocesses or dynamic library loading occur.
#[derive(Clone, Default)]
pub struct HostPackages {
    functions: BTreeMap<(String, String), Rc<Callback>>,
}

impl HostPackages {
    pub fn register(&mut self, package: &str, function: &str,
                    callback: impl Fn(&[Json]) -> Result<Json, String> + 'static) -> Result<(), String> {
        fn valid(name: &str) -> bool {
            !name.is_empty() && name.len() <= 128 && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        }
        if !valid(package) || !valid(function) { return Err("invalid host package or function name".into()); }
        let key = (package.to_owned(), function.to_owned());
        if self.functions.contains_key(&key) { return Err("host function already registered".into()); }
        self.functions.insert(key, Rc::new(callback));
        Ok(())
    }
}

fn error(message: impl Into<String>) -> ! { abort(PayjarErrorKind::Runtime, message.into()) }

pub(super) fn call(packages: &HostPackages, args: Vec<Value>) -> Value {
    let [Value::Str(package), Value::Str(function), Value::List(values)] = args.as_slice() else {
        error("hostCall: expected package name, function name and argument list");
    };
    let Some(callback) = packages.functions.get(&(package.clone(), function.clone())) else {
        abort(PayjarErrorKind::Unsupported, format!("hostCall: {package}.{function} is not registered"));
    };
    let mut budget = Budget::new();
    let args: Vec<Json> = values.borrow().iter().map(|value| to_json(value, 0, &mut budget)).collect();
    let result = callback(&args).unwrap_or_else(|message| error(format!("hostCall {package}.{function}: {message}")));
    let mut budget = Budget::new();
    from_json(result, 0, &mut budget)
}

struct Budget { nodes: usize, bytes: usize }
impl Budget {
    fn new() -> Self { Self { nodes: 100_000, bytes: 8 * 1024 * 1024 } }
    fn node(&mut self, depth: usize) {
        if depth >= 64 || self.nodes == 0 { error("hostCall: value nesting or size limit exceeded"); }
        self.nodes -= 1;
    }
    fn text(&mut self, length: usize) {
        self.bytes = self.bytes.checked_sub(length)
            .unwrap_or_else(|| error("hostCall: text size limit exceeded"));
    }
}

fn to_json(value: &Value, depth: usize, budget: &mut Budget) -> Json {
    budget.node(depth);
    match value {
        Value::Null => Json::Null,
        Value::Int(n) => Json::Number(Number::from(*n)),
        Value::Bool(b) => Json::Bool(*b),
        Value::Float(n) => Json::Number(Number::from_f64(*n).unwrap_or_else(|| error("hostCall: non-finite number"))),
        Value::Str(s) => { budget.text(s.len()); Json::String(s.clone()) },
        Value::List(items) => Json::Array(items.borrow().iter().map(|v| to_json(v, depth+1, budget)).collect()),
        Value::Map(items) => Json::Object(items.borrow().iter().map(|(k,v)| { budget.text(k.len()); (k.clone(), to_json(v, depth+1, budget)) }).collect()),
        _ => error("hostCall: unsupported value type"),
    }
}

fn from_json(value: Json, depth: usize, budget: &mut Budget) -> Value {
    budget.node(depth);
    match value {
        Json::Null => Value::Null,
        Json::Bool(v) => Value::Int(i64::from(v)),
        Json::String(v) => { budget.text(v.len()); Value::Str(v) },
        Json::Number(v) => {
            if let Some(n) = v.as_i64() { Value::Int(n) }
            else if v.is_u64() { error("hostCall: integer outside signed 64-bit range") }
            else { Value::Float(v.as_f64().unwrap_or_else(|| error("hostCall: invalid number"))) }
        }
        Json::Array(v) => Value::List(Rc::new(RefCell::new(v.into_iter().map(|v| from_json(v, depth+1, budget)).collect()))),
        Json::Object(v) => Value::Map(Rc::new(RefCell::new(v.into_iter().map(|(k,v)| { budget.text(k.len()); (k, from_json(v, depth+1, budget)) }).collect()))),
    }
}
