//! base64 codec built-ins.
use crate::payjar::Value;

pub fn eval_base64_builtin(name: &str, args: Vec<Value>) -> Value {
    use base64::{Engine as _, engine::general_purpose::STANDARD};
    match name {
        "encode" => {
            need!(args,1);
            let bytes = args[0].to_string_repr().into_bytes();
            Value::Str(STANDARD.encode(&bytes))
        }
        "decode" => {
            need!(args,1);
            let s = args[0].to_string_repr();
            match STANDARD.decode(s.trim()) {
                Ok(b)  => Value::Str(String::from_utf8_lossy(&b).to_string()),
                Err(e) => { crate::payjar::sdk::fail(format!("base64.decode error: {}", e)); }
            }
        }
        "encodeBytes" => {
            need!(args,1);
            if let Value::List(l) = &args[0] {
                let bytes: Vec<u8> = l.borrow().iter().map(|v| u8::try_from(v.as_int()).unwrap_or_else(|_| crate::payjar::sdk::fail("base64.encodeBytes: byte must be in 0..=255".into()))).collect();
                Value::Str(STANDARD.encode(&bytes))
            } else { crate::payjar::sdk::fail(format!("base64.encodeBytes: need list")); }
        }
        _ => { crate::payjar::sdk::fail(format!("base64.{}() not found", name)); }
    }
}
