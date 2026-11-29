//! hash built-ins.
use crate::payjar::Value;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
use std::fs;

pub fn eval_hash_builtin(name: &str, args: Vec<Value>) -> Value {
    use sha2::{Sha256, Sha512, Digest};
    use md5::Md5; // Legacy checksum compatibility, not suitable for security.
    match name {
        "sha256" => {
            need!(args,1);
            let mut h = Sha256::new(); h.update(args[0].to_string_repr().as_bytes());
            Value::Str(format!("{:x}", h.finalize()))
        }
        "sha512" => {
            need!(args,1);
            let mut h = Sha512::new(); h.update(args[0].to_string_repr().as_bytes());
            Value::Str(format!("{:x}", h.finalize()))
        }
        "md5" => {
            need!(args,1);
            let mut h = Md5::new(); h.update(args[0].to_string_repr().as_bytes());
            Value::Str(format!("{:x}", h.finalize()))
        }
        #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
        "sha256File" => {
            need!(args,1);
            let path = args[0].to_string_repr();
            let data = fs::read(&path).unwrap_or_else(|e| { crate::payjar::sdk::fail(format!("hash.sha256File: {}", e)); });
            let mut h = Sha256::new(); h.update(&data);
            Value::Str(format!("{:x}", h.finalize()))
        }
        _ => { crate::payjar::sdk::fail(format!("hash.{}() not found", name)); }
    }
}
