//! general built-ins.
use crate::payjar::{Complex, Env, PJObject, Value, call_func_with_vals};
use std::{cell::RefCell, rc::Rc};
use super::eval_math_builtin;
#[cfg(all(feature = "native-random", not(target_family = "wasm")))]
use super::eval_random_builtin;
#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
use std::fs;

pub fn eval_builtin_or_func(
    env: &mut Env, name: &str, args: Vec<Value>,
    self_obj: Option<Rc<RefCell<PJObject>>>,
) -> Value {
    if matches!(name, "readFile" | "writeFile" | "appendFile" | "randint" | "randFloat" | "choice" | "shuffle" | "seed") {
        crate::payjar::sdk::deny_if_embedded(name);
    }
    match name {
        // Python-inspired dir(): list visible names, or fields/methods of an object.
        "dir" => visible_names(env, args),
        "hostCall" => crate::payjar::sdk::host_call(args),
        "toStr" | "str" => { need!(args,1); Value::Str(args[0].to_string_repr()) }
        "repr" => { need!(args,1); match &args[0] { #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))] Value::Foreign(r) => Value::Str(r.repr()), Value::Str(s) => Value::Str(format!("{:?}", s)), _ => Value::Str(args[0].to_string_repr()) } }
        "toInt"   => { need!(args,1); match &args[0]{ Value::Str(s)=>Value::Int(s.trim().parse().unwrap_or(0)), v=>Value::Int(v.as_int()) } }
        "toFloat" => { need!(args,1); Value::Float(args[0].as_float()) }
        "toComplex" => { need!(args,2); Value::Comp(Complex::new(args[0].as_float(), args[1].as_float())) }
        "pow" => eval_math_builtin(name, args),
        "print"   => { if args.len()>1{crate::payjar::sdk::fail(format!("print() 0-1 arg"));} if let Some(v)=args.get(0){print_display_value(env, v);} Value::Null }
        "println" => { if args.len()>1{crate::payjar::sdk::fail(format!("println() 0-1 arg"));} if let Some(v)=args.get(0){print_display_value(env, v);} pj_println!(); Value::Null }
        "len"     => { need!(args,1); match &args[0]{ #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))] Value::Foreign(r)=>r.len(), Value::Str(s)=>Value::Int(s.chars().count() as i64), Value::List(l)=>Value::Int(l.borrow().len() as i64), _=>Value::Int(0) } }
        "strLen" | "charAt" | "strSlice" | "strContains" | "strReplace" | "strSplit" | "strTrim" | "strUpper" | "strLower" | "strStartsWith" | "strEndsWith" => string_builtin(name, args),
        #[cfg(all(feature = "native-host", not(target_family = "wasm")))]
        "readFile" | "writeFile" | "appendFile" => filesystem_builtin(name, args),
        "exit"          => { crate::payjar::sdk::requested_exit(if !args.is_empty(){args[0].as_int() as i32}else{0}); }
        "listLen"       => { need!(args,1); match &args[0]{ Value::List(l)=>Value::Int(l.borrow().len() as i64), _=>Value::Int(0) } }
        "typeOf"        => { need!(args,1); let type_name = match &args[0]{ Value::Int(_)=>"int".to_string(), Value::Bool(_)=>"bool".to_string(), Value::Float(_)=>"float".to_string(), Value::Str(_)=>"str".to_string(), Value::Null=>"null".to_string(), Value::Object(object)=>object.borrow().class_name.clone(), Value::List(_)=>"Array".to_string(), Value::Comp(_)=>"complex".to_string(), Value::Map(_)=>"map".to_string(), Value::Task(_)=>"task".to_string(), Value::Enum(_,_)=>"enum".to_string(), #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))] Value::Foreign(_)=>"foreign".to_string() }; Value::Str(type_name) }
        "readi" => { need!(args,1); Value::Int(crate::payjar::sdk::read_line(&args[0].to_string_repr()).trim().parse().unwrap_or(0)) }
        "readf" => { need!(args,1); Value::Float(crate::payjar::sdk::read_line(&args[0].to_string_repr()).trim().parse().unwrap_or(0.0)) }
        "readln" => { let prompt = if args.len()==1 { args[0].to_string_repr() } else { String::new() }; Value::Str(crate::payjar::sdk::read_line(&prompt)) }
        "range"         => { let(start,end,step)=match args.len(){1=>(0,args[0].as_int(),1),2=>(args[0].as_int(),args[1].as_int(),1),3=>(args[0].as_int(),args[1].as_int(),args[2].as_int()),_=>{crate::payjar::sdk::fail(format!("range() 1-3 args"));}}; if step==0{crate::payjar::sdk::fail(format!("range: step!=0"));} let mut items=Vec::new();let mut i=start; while if step>0{i<end}else{i>end}{crate::payjar::sdk::tick(); crate::payjar::sdk::check_value_size(items.len().saturating_add(1).saturating_mul(std::mem::size_of::<Value>())); items.push(Value::Int(i)); let Some(next) = i.checked_add(step) else { break; }; i = next;} Value::List(Rc::new(RefCell::new(items))) }
        _ => {
            if matches!(name,"abs"|"sqrt"|"cbrt"|"floor"|"ceil"|"round"|"sum"|"min"|"max"|"ln"|"log"|"log2"|"log10"|"sin"|"cos"|"tan"|"asin"|"acos"|"atan"|"atan2"|"sinh"|"cosh"|"tanh"|"exp"|"hypot"|"sign"|"clamp"|"lerp"|"isNan"|"isInf"|"toRad"|"toDeg"|"trunc"|"fract"|"gcd"|"lcm"){ return eval_math_builtin(name, args); }
            if matches!(name,"randint"|"randFloat"|"choice"|"shuffle"|"seed") {
                #[cfg(all(feature = "native-random", not(target_family = "wasm")))]
                { return eval_random_builtin(name, args); }
                #[cfg(not(all(feature = "native-random", not(target_family = "wasm"))))]
                { crate::payjar::sdk::unavailable(name); }
            }
            let func = env.funcs.get(name).cloned();
            if let Some(f) = func {
                if f.is_async() { return crate::payjar::make_pending_task(f, args, None); }
                return call_func_with_vals(env, &f, args, None);
            }
            if let Some(ref so) = self_obj {
                let method = so.borrow().find_method(name).cloned();
                if let Some(m) = method {
                    if m.is_async() { return crate::payjar::make_pending_task(m, args, Some(Rc::clone(so))); }
                    return call_func_with_vals(env, &m, args, Some(Rc::clone(so)));
                }
            }
            crate::payjar::sdk::fail(format!("Runtime Error: Undefined function '{}'", name));
        }
    }
}

/// Print an object through its public, synchronous, zero-argument `fmt()` method
/// when it defines one. Keep `Value::print` as the fallback so existing object
/// output remains unchanged for classes without a formatter.
fn print_display_value(env: &mut Env, value: &Value) {
    if let Value::Object(object) = value {
        let formatter = object.borrow().find_method("fmt").cloned();
        if let Some(method) = formatter.filter(|method| {
            !method.is_private()
                && !method.is_async()
                && method.is_method()
                && method.params.as_slice() == ["self"]
        }) {
            let formatted = call_func_with_vals(env, &method, Vec::new(), Some(Rc::clone(object)));
            formatted.print();
            return;
        }
    }
    value.print();
}

fn visible_names(env: &Env, args: Vec<Value>) -> Value {

    if args.len() > 1 {
        crate::payjar::sdk::fail(format!("dir() takes 0 or 1 argument"));
    }
    let mut names: Vec<String> = if args.is_empty() {
        let mut visible = std::collections::BTreeSet::new();
        visible.extend(crate::payjar::Scope::visible_names(&env.scope));
        visible.extend(env.funcs.keys().cloned());
        visible.extend(env.classes.keys().cloned());
        visible.extend(env.enums.keys().cloned());
        // Builtins are dispatched directly rather than stored in Env::funcs.
        visible.extend([
            "abs", "appendFile", "ceil", "charAt", "clamp", "cos", "dir",
            "exit", "floor", "indexOf", "len", "listLen", "max", "min",
            "pow", "print", "printerr", "println", "range", "readFile",
            "readf", "readi", "readln", "round", "sin", "sqrt", "strContains",
            "strEndsWith", "strLen", "strSlice", "strSplit", "strStartsWith",
            "strTrim", "toFloat", "toInt", "toStr", "typeOf", "writeFile",
        ].into_iter().map(str::to_string));
        visible.into_iter().collect()
    } else {
        match &args[0] {
            Value::Object(object) => {
                let object = object.borrow();
                let mut names = std::collections::BTreeSet::new();
                names.extend(object.fields.iter().map(|field| field.name.clone()));
                names.extend(object.class_def.methods.iter().filter_map(|method| method.name.clone()));
                names.into_iter().collect()
            }
            Value::Map(map) => {
                let map = map.borrow();
                map.keys().cloned().collect::<std::collections::BTreeSet<_>>().into_iter().collect()
            }
            // Primitive and list values have no per-instance named attributes in PayJar.
            _ => Vec::new(),
        }
    };
    names.sort();
    Value::List(Rc::new(RefCell::new(names.into_iter().map(Value::Str).collect())))
}

fn string_builtin(name: &str, args: Vec<Value>) -> Value {
    match name {
        "strLen"  => { need!(args,1); if let Value::Str(s)=&args[0]{Value::Int(s.chars().count() as i64)}else{crate::payjar::sdk::fail(format!("strLen: string"));} }
        "charAt"  => { need!(args,2); if let Value::Str(s)=&args[0]{ let ch:Vec<char>=s.chars().collect(); let mut i=args[1].as_int(); if i<0{i=ch.len() as i64+i;} if i<0||i>=ch.len() as i64{crate::payjar::sdk::fail(format!("charAt: out of range"));} Value::Str(ch[i as usize].to_string()) }else{crate::payjar::sdk::fail(format!("charAt: string"));} }
        "strSlice"      => { if args.len()<2{crate::payjar::sdk::fail(format!("strSlice: 2-3 args"));} if let Value::Str(s)=&args[0]{ let ch:Vec<char>=s.chars().collect();let n=ch.len() as i64; let mut a=args[1].as_int();let mut b=if args.len()>=3{args[2].as_int()}else{n}; if a<0{a=n+a;} if b<0{b=n+b;} a=a.clamp(0,n);b=b.clamp(0,n);if a>b{a=b;} Value::Str(ch[a as usize..b as usize].iter().collect()) }else{crate::payjar::sdk::fail(format!("strSlice: string"));} }
        "strContains"   => { need!(args,2); if let(Value::Str(s),Value::Str(p))=(&args[0],&args[1]){Value::Int(if s.contains(p.as_str()){1}else{0})}else{crate::payjar::sdk::fail(format!("strContains: strings"));} }
        "strReplace"    => { need!(args,3); if let(Value::Str(s),Value::Str(f),Value::Str(t))=(&args[0],&args[1],&args[2]){Value::Str(s.replace(f.as_str(),t.as_str()))}else{crate::payjar::sdk::fail(format!("strReplace: strings"));} }
        "strSplit"      => { need!(args,2); if let(Value::Str(s),Value::Str(d))=(&args[0],&args[1]){ let items:Vec<Value>=if d.is_empty(){s.chars().map(|c|Value::Str(c.to_string())).collect()}else{s.split(d.as_str()).map(|p|Value::Str(p.to_string())).collect()}; Value::List(Rc::new(RefCell::new(items))) }else{crate::payjar::sdk::fail(format!("strSplit: strings"));} }
        "strTrim"       => { need!(args,1); if let Value::Str(s)=&args[0]{Value::Str(s.trim().to_string())}else{crate::payjar::sdk::fail(format!("strTrim: string"));} }
        "strUpper"      => { need!(args,1); if let Value::Str(s)=&args[0]{Value::Str(s.to_uppercase())}else{crate::payjar::sdk::fail(format!("strUpper: string"));} }
        "strLower"      => { need!(args,1); if let Value::Str(s)=&args[0]{Value::Str(s.to_lowercase())}else{crate::payjar::sdk::fail(format!("strLower: string"));} }
        "strStartsWith" => { need!(args,2); if let(Value::Str(s),Value::Str(p))=(&args[0],&args[1]){Value::Int(if s.starts_with(p.as_str()){1}else{0})}else{crate::payjar::sdk::fail(format!("strStartsWith: strings"));} }
        "strEndsWith"   => { need!(args,2); if let(Value::Str(s),Value::Str(p))=(&args[0],&args[1]){Value::Int(if s.ends_with(p.as_str()){1}else{0})}else{crate::payjar::sdk::fail(format!("strEndsWith: strings"));} }
        _ => unreachable!("string builtin dispatch invariant"),
    }
}

#[cfg(all(feature = "native-host", not(target_family = "wasm")))]
fn filesystem_builtin(name: &str, args: Vec<Value>) -> Value {
    match name {
        "readFile"      => { need!(args,1); if let Value::Str(p)=&args[0]{Value::Str(fs::read_to_string(p).unwrap_or_default())}else{crate::payjar::sdk::fail(format!("readFile: string"));} }
        "writeFile"     => { need!(args,2); if let Value::Str(p)=&args[0]{ fs::write(p,args[1].to_string_repr()).unwrap_or_else(|_|{crate::payjar::sdk::fail(format!("writeFile: failed"));}); Value::Null }else{crate::payjar::sdk::fail(format!("writeFile: string"));} }
        "appendFile"    => { need!(args,2); if let Value::Str(p)=&args[0]{ use std::io::Write as _; let mut f=std::fs::OpenOptions::new().append(true).create(true).open(p).unwrap_or_else(|_|{crate::payjar::sdk::fail(format!("appendFile: failed"));}); f.write_all(args[1].to_string_repr().as_bytes()).unwrap_or_else(|e| crate::payjar::sdk::fail(format!("appendFile: {e}"))); Value::Null }else{crate::payjar::sdk::fail(format!("appendFile: string"));} }
        _ => unreachable!("filesystem builtin dispatch invariant"),
    }
}
