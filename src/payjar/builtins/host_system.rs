//! host system built-ins.
use crate::payjar::Value;
use std::{cell::RefCell, io::{self, BufRead, Write}, rc::Rc};

pub fn eval_sys_builtin(name: &str, args: Vec<Value>) -> Value {
    match name {
        "platform" => Value::Str(std::env::consts::OS.to_string()),
        "arch"     => Value::Str(std::env::consts::ARCH.to_string()),
        "argv"     => { let a: Vec<Value>=std::env::args().map(Value::Str).collect(); Value::List(Rc::new(RefCell::new(a))) }
        "exit"     => { let code=if !args.is_empty(){args[0].as_int() as i32}else{0}; crate::payjar::sdk::requested_exit(code); }
        "version"  => Value::Str(format!("Payjar {}", env!("CARGO_PKG_VERSION"))),
        "stdin"    => { let mut l=String::new(); io::stdin().lock().read_line(&mut l).unwrap_or_else(|error| crate::payjar::sdk::fail(format!("system.stdin: {error}"))); if l.ends_with('\n'){l.pop();} Value::Str(l) }
        "stdout"   => { need!(args,1); pj_print!("{}",args[0].to_string_repr()); io::stdout().flush().unwrap_or_else(|error| crate::payjar::sdk::fail(format!("system.stdout: {error}"))); Value::Null }
        "stderr"   => { need!(args,1); pj_eprint!("{}",args[0].to_string_repr()); Value::Null }
        _ => { crate::payjar::sdk::fail(format!("sys.{}() not found", name)); }
    }
}
