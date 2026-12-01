//! host os built-ins.
use crate::payjar::Value;
use std::{cell::RefCell, fs, process::Command, rc::Rc};

pub fn eval_os_builtin(name: &str, args: Vec<Value>) -> Value {
    match name {
        "getcwd"  => Value::Str(std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default()),
        "chdir"   => { need!(args,1); std::env::set_current_dir(args[0].to_string_repr()).unwrap_or_else(|error| crate::payjar::sdk::fail(format!("os.chdir: {error}"))); Value::Null }
        "getenv"  => { need!(args,1); Value::Str(std::env::var(args[0].to_string_repr()).unwrap_or_default()) }
        "setenv"  => { need!(args,2); unsafe { std::env::set_var(args[0].to_string_repr(), args[1].to_string_repr()); } Value::Null }
        "listdir" => {
            let path = if args.is_empty() { ".".to_string() } else { args[0].to_string_repr() };
            let entries: Vec<Value> = fs::read_dir(&path).unwrap_or_else(|e| {
                crate::payjar::sdk::fail(format!("os.listdir: {}", e));
            }).map(|entry| {
                let entry = entry.unwrap_or_else(|error| crate::payjar::sdk::fail(format!("os.listdir: {error}")));
                Value::Str(entry.file_name().to_string_lossy().to_string())
            })
            .collect();
            Value::List(Rc::new(RefCell::new(entries)))
        }
        "exists"   => { need!(args,1); Value::Int(if std::path::Path::new(&args[0].to_string_repr()).exists(){1}else{0}) }
        "isFile"   => { need!(args,1); Value::Int(if std::path::Path::new(&args[0].to_string_repr()).is_file(){1}else{0}) }
        "isDir"    => { need!(args,1); Value::Int(if std::path::Path::new(&args[0].to_string_repr()).is_dir(){1}else{0}) }
        "mkdir"    => { need!(args,1); fs::create_dir_all(args[0].to_string_repr()).unwrap_or_else(|error| crate::payjar::sdk::fail(format!("os.mkdir: {error}"))); Value::Null }
        "remove"   => { need!(args,1); fs::remove_file(args[0].to_string_repr()).unwrap_or_else(|error| crate::payjar::sdk::fail(format!("os.remove: {error}"))); Value::Null }
        "rmdir"    => { need!(args,1); fs::remove_dir_all(args[0].to_string_repr()).unwrap_or_else(|error| crate::payjar::sdk::fail(format!("os.rmdir: {error}"))); Value::Null }
        "rename"   => { need!(args,2); fs::rename(args[0].to_string_repr(), args[1].to_string_repr()).unwrap_or_else(|error| crate::payjar::sdk::fail(format!("os.rename: {error}"))); Value::Null }
        "copy"     => { need!(args,2); fs::copy(args[0].to_string_repr(), args[1].to_string_repr()).unwrap_or_else(|error| crate::payjar::sdk::fail(format!("os.copy: {error}"))); Value::Null }
        "system"   => { need!(args,1); let r = Command::new("sh").arg("-c").arg(args[0].to_string_repr()).status().map(|s| s.code().unwrap_or(-1)).unwrap_or(-1); Value::Int(r as i64) }
        "popen"    => { need!(args,1); let out = Command::new("sh").arg("-c").arg(args[0].to_string_repr()).output().unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("os.popen: {}",e));}); Value::Str(String::from_utf8_lossy(&out.stdout).trim_end().to_string()) }
        "exit"     => { let code=if !args.is_empty(){args[0].as_int() as i32}else{0}; crate::payjar::sdk::requested_exit(code); }
        "args"     => { let a: Vec<Value>=std::env::args().map(Value::Str).collect(); Value::List(Rc::new(RefCell::new(a))) }
        "pathJoin" => { if args.is_empty(){return Value::Str(String::new());} let mut p=std::path::PathBuf::from(args[0].to_string_repr()); for a in &args[1..]{p.push(a.to_string_repr());} Value::Str(p.display().to_string()) }
        "basename" => { need!(args,1); Value::Str(std::path::Path::new(&args[0].to_string_repr()).file_name().map(|n|n.to_string_lossy().to_string()).unwrap_or_default()) }
        "dirname"  => { need!(args,1); Value::Str(std::path::Path::new(&args[0].to_string_repr()).parent().map(|p|p.display().to_string()).unwrap_or_default()) }
        "absPath"  => { need!(args,1); Value::Str(fs::canonicalize(args[0].to_string_repr()).map(|p|p.display().to_string()).unwrap_or_else(|_|args[0].to_string_repr())) }
        _ => { crate::payjar::sdk::fail(format!("os.{}() not found", name)); }
    }
}
