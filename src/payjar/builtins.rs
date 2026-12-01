//! Built-in module facade. Platform implementations are compiled only when enabled.
//! The existing Rust paths and Payjar language dispatch remain compatible.
use super::{AstNode, Env, PJObject, Value};
use std::{cell::RefCell, rc::Rc};

macro_rules! need {
    ($args:expr, $n:expr) => {
        if $args.len() != $n {
            $crate::payjar::sdk::fail(format!("Expected {} arg(s), got {}", $n, $args.len()));
        }
    };
}

mod math;
pub use math::eval_math_builtin;
mod complex_math;
pub use complex_math::eval_cmath_builtin;
mod json;
pub use json::eval_json_builtin;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
mod host_os;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub use host_os::eval_os_builtin;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
mod host_system;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub use host_system::eval_sys_builtin;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
mod host_time;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
pub use host_time::eval_time_builtin;
mod base64_codec;
pub use base64_codec::eval_base64_builtin;
mod hash;
pub use hash::eval_hash_builtin;
mod regex_ops;
pub use regex_ops::eval_regex_builtin;
#[cfg(all(feature = "native-random", not(target_family = "wasm")))]
mod random;
#[cfg(all(feature = "native-random", not(target_family = "wasm")))]
pub use random::eval_random_builtin;
#[cfg(all(feature = "desktop", not(target_family = "wasm")))]
mod gui;
#[cfg(all(feature = "desktop", not(target_family = "wasm")))]
pub use gui::eval_gui_builtin;
#[cfg(all(feature = "network", not(target_family = "wasm")))]
mod network;
#[cfg(all(feature = "network", not(target_family = "wasm")))]
pub use network::eval_net_builtin;
mod general;
pub use general::eval_builtin_or_func;

#[cfg(all(feature = "database", not(target_family = "wasm")))]
pub use super::sqlite3::eval_sqlite3_builtin;

fn eval_toml_builtin(name:&str,args:Vec<Value>)->Value{
    match name{
        ""=>Value::Null,
        _=>{super::sdk::fail(format!("toml.{}() not found", name));}
    }
}

fn eval_yaml_builtin(name:&str,args:Vec<Value>)->Value{
    match name{
        ""=>Value::Null,
        _=>{super::sdk::fail(format!("yaml.{}() not found", name));}
    }
}

pub fn eval_builtin_module_method(
    module: &str, name: &str, arg_nodes: &[AstNode],
    env: &mut Env, self_obj: Option<Rc<RefCell<PJObject>>>,
) -> Option<Value> {
    if matches!(module, "os" | "system" | "io" | "time" | "random" | "gui" | "sqlite3" | "sqllite3" | "net")
        || (module == "json" && matches!(name, "readFile" | "writeFile"))
        || (module == "hash" && name == "sha256File")
    {
        super::sdk::deny_if_embedded(&format!("{module}.{name}"));
    }
    let args: Vec<Value> = arg_nodes.iter().map(|a| super::eval(env, a, self_obj.clone())).collect();
    match module {
        "math"               => Some(eval_math_builtin(name, args)),
        "cmath"              => Some(eval_cmath_builtin(name, args)),
        "json"               => Some(eval_json_builtin(name, args)),
        #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
        "os"                 => Some(eval_os_builtin(name, args)),
        #[cfg(not(all(feature = "native-host", not(target_family = "wasm"))))]
        "os" => super::sdk::unavailable(module),
        #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
        "system"             => Some(eval_sys_builtin(name, args)),
        #[cfg(not(all(feature = "native-host", not(target_family = "wasm"))))]
        "system" => super::sdk::unavailable(module),
        #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
        "time"               => Some(eval_time_builtin(name, args)),
        #[cfg(not(all(feature = "native-host", not(target_family = "wasm"))))]
        "time" => super::sdk::unavailable(module),
        "base64"             => Some(eval_base64_builtin(name, args)),
        "hash"               => Some(eval_hash_builtin(name, args)),
        #[cfg(all(feature = "native-random", not(target_family = "wasm")))]
        "random"             => Some(eval_random_builtin(name, args)),
        #[cfg(not(all(feature = "native-random", not(target_family = "wasm"))))]
        "random" => super::sdk::unavailable(module),
        "regex"              => Some(eval_regex_builtin(name, args)),
        #[cfg(all(feature = "desktop", not(target_family = "wasm")))]
        "gui"                => Some(eval_gui_builtin(name, args)),
        #[cfg(not(all(feature = "desktop", not(target_family = "wasm"))))]
        "gui" => super::sdk::unavailable(module),
        #[cfg(all(feature = "database", not(target_family = "wasm")))]
        "sqlite3" | "sqllite3"=> Some(eval_sqlite3_builtin(name, args)),
        #[cfg(not(all(feature = "database", not(target_family = "wasm"))))]
        "sqlite3" | "sqllite3" => super::sdk::unavailable(module),
        #[cfg(all(feature = "network", not(target_family = "wasm")))]
        "net"                => Some(eval_net_builtin(name, args)),
        #[cfg(not(all(feature = "network", not(target_family = "wasm"))))]
        "net" => super::sdk::unavailable(module),
        "toml"               => Some(eval_toml_builtin(name,args)),
        "yaml"|"yml"         => Some(eval_yaml_builtin(name,args)),
        _ => None,
    }
}

// Native regression tests for platform-facing helpers. No network is used.
#[cfg(test)]
mod boundary_tests {
    use super::*;
    #[cfg(all(feature = "native-random", not(target_family = "wasm")))]
    #[test]
    fn random_signed_range_boundaries() {
        for (lo, hi) in [(i64::MIN, i64::MAX), (i64::MIN, i64::MIN), (i64::MAX, i64::MAX), (-10, 10)] {
            for _ in 0..64 {
                let v = eval_random_builtin("randint", vec![Value::Int(lo), Value::Int(hi)]).as_int();
                assert!((lo..=hi).contains(&v));
            }
        }
    }
    #[cfg(all(feature = "network", not(target_family = "wasm")))]
    #[test]
    fn malformed_percent_escape_does_not_assume_utf8() {
        let v = eval_net_builtin("urlDecode", vec![Value::Str("%€".into())]);
        assert_eq!(v.to_string_repr(), "%€");
    }
}
