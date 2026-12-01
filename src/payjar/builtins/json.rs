//! json built-ins.
use crate::payjar::Value;
use std::{cell::RefCell, rc::Rc};
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
use std::fs;

pub fn eval_json_builtin(name: &str, args: Vec<Value>) -> Value {
    match name {
        "stringify" => {
            if !(1..=2).contains(&args.len()) { crate::payjar::sdk::fail("json.stringify: expected 1 or 2 arguments".into()); }
            let pretty = args.get(1).is_some_and(|value| value.as_int() != 0);
            let j = val_to_json(&args[0], 0);
            let s = serialize_json(&j, pretty);
            Value::Str(s)
        }
        "parse" => {
            need!(args,1);
            let s = args[0].to_string_repr();
            match serde_json::from_str::<serde_json::Value>(&s) {
                Ok(j)  => json_to_val(&j),
                Err(e) => { crate::payjar::sdk::fail(format!("json.parse error: {}", e)); }
            }
        }
        #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
        "readFile" => {
            need!(args,1);
            let path = args[0].to_string_repr();
            let s = fs::read_to_string(&path).unwrap_or_else(|e| {
                crate::payjar::sdk::fail(format!("json.readFile: cannot read '{}': {}", path, e));
            });
            match serde_json::from_str::<serde_json::Value>(&s) {
                Ok(j)  => json_to_val(&j),
                Err(e) => { crate::payjar::sdk::fail(format!("json.readFile parse error: {}", e)); }
            }
        }
        #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
        "writeFile" => {
            if args.len() < 2 { crate::payjar::sdk::fail(format!("json.writeFile takes 2 args")); }
            let path = args[0].to_string_repr();
            let pretty = args.len() >= 3 && args[2].as_int() != 0;
            let j = val_to_json(&args[1], 0);
            let s = serialize_json(&j, pretty);
            fs::write(&path, s).unwrap_or_else(|e| {
                crate::payjar::sdk::fail(format!("json.writeFile: cannot write '{}': {}", path, e));
            });
            Value::Null
        }
        _ => { crate::payjar::sdk::fail(format!("json.{}() not found", name)); }
    }
}

fn val_to_json(v: &Value, depth: usize) -> serde_json::Value {
    // Match the bounded nesting of serde_json's default parser. This
    // also prevents recursive guest collections from exhausting the stack.
    if depth >= 128 {
        crate::payjar::sdk::fail("json: nesting limit exceeded (possibly cyclic value)".into());
    }
    match v {
        Value::Int(i)   => serde_json::Value::Number(serde_json::Number::from(*i)),
        Value::Bool(b) => serde_json::Value::Bool(*b),
        #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
        Value::Foreign(_) => crate::payjar::sdk::fail("json: foreign handles cannot be serialized implicitly".into()),
        Value::Float(f) => serde_json::Number::from_f64(*f)
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        Value::Str(s)   => serde_json::Value::String(s.clone()),
        Value::Null     => serde_json::Value::Null,
        Value::List(l)  => serde_json::Value::Array(l.borrow().iter().map(|value| val_to_json(value, depth + 1)).collect()),
        Value::Object(o)=> {
            let mut map = serde_json::Map::new();
            for f in &o.borrow().fields {
                map.insert(f.name.clone(), val_to_json(&f.val, depth + 1));
            }
            serde_json::Value::Object(map)
        }
        Value::Map(m) => {
            let mut map = serde_json::Map::new();
            for (k, v) in m.borrow().iter() {
                map.insert(k.clone(), val_to_json(v, depth + 1));
            }
            serde_json::Value::Object(map)
        }
        _ => serde_json::Value::Null,
    }
}
fn json_to_val(j: &serde_json::Value) -> Value {
    match j {
        serde_json::Value::Null      => Value::Null,
        serde_json::Value::Bool(b)   => Value::Int(if *b {1} else {0}),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() { Value::Int(i) }
            else { Value::Float(n.as_f64().unwrap_or(0.0)) }
        }
        serde_json::Value::String(s) => Value::Str(s.clone()),
        serde_json::Value::Array(a)  => Value::List(Rc::new(RefCell::new(a.iter().map(json_to_val).collect()))),
        serde_json::Value::Object(o) => {
            use rustc_hash::FxHashMap;
            let mut map: FxHashMap<String, Value> = FxHashMap::default();
            for (k, v) in o.iter() { map.insert(k.clone(), json_to_val(v)); }
            Value::Map(std::rc::Rc::new(std::cell::RefCell::new(map)))
        }
    }
}

fn serialize_json(value: &serde_json::Value, pretty: bool) -> String {
    let result = if pretty { serde_json::to_string_pretty(value) } else { serde_json::to_string(value) };
    result.unwrap_or_else(|error| crate::payjar::sdk::fail(format!("json serialization: {error}")))
}
