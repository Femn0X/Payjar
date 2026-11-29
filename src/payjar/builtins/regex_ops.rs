//! regex ops built-ins.
use crate::payjar::Value;
use std::{cell::RefCell, rc::Rc};

pub fn eval_regex_builtin(name: &str, args: Vec<Value>) -> Value {
    use regex::Regex;
    match name {
        "test" => {
            need!(args,2);
            let pat = args[0].to_string_repr(); let txt = args[1].to_string_repr();
            let re = Regex::new(&pat).unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("regex.test: invalid pattern '{}': {}",pat,e));});
            Value::Int(if re.is_match(&txt){1}else{0})
        }
        "match" => {
            need!(args,2);
            let pat = args[0].to_string_repr(); let txt = args[1].to_string_repr();
            let re = Regex::new(&pat).unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("regex.match: {}",e));});
            match re.find(&txt) { Some(m) => Value::Str(m.as_str().to_string()), None => Value::Null }
        }
        "matchGroup" => {
            // regex.matchGroup(pattern, text) → list of capture groups
            need!(args,2);
            let pat = args[0].to_string_repr(); let txt = args[1].to_string_repr();
            let re = Regex::new(&pat).unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("regex.matchGroup: {}",e));});
            match re.captures(&txt) {
                None => Value::Null,
                Some(caps) => {
                    let groups: Vec<Value> = caps.iter().map(|m| match m {
                        Some(s) => Value::Str(s.as_str().to_string()),
                        None    => Value::Null,
                    }).collect();
                    Value::List(Rc::new(RefCell::new(groups)))
                }
            }
        }
        "findAll" => {
            need!(args,2);
            let pat = args[0].to_string_repr(); let txt = args[1].to_string_repr();
            let re = Regex::new(&pat).unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("regex.findAll: {}",e));});
            let items: Vec<Value> = re.find_iter(&txt).map(|m| Value::Str(m.as_str().to_string())).collect();
            Value::List(Rc::new(RefCell::new(items)))
        }
        "findAllGroups" => {
            need!(args,2);
            let pat = args[0].to_string_repr(); let txt = args[1].to_string_repr();
            let re = Regex::new(&pat).unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("regex.findAllGroups: {}",e));});
            let items: Vec<Value> = re.captures_iter(&txt).map(|caps| {
                let groups: Vec<Value> = caps.iter().map(|m| match m {
                    Some(s) => Value::Str(s.as_str().to_string()), None => Value::Null,
                }).collect();
                Value::List(Rc::new(RefCell::new(groups)))
            }).collect();
            Value::List(Rc::new(RefCell::new(items)))
        }
        "replace" => {
            need!(args,3);
            let pat = args[0].to_string_repr(); let rep = args[1].to_string_repr(); let txt = args[2].to_string_repr();
            let re = Regex::new(&pat).unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("regex.replace: {}",e));});
            Value::Str(re.replace(&txt, rep.as_str()).to_string())
        }
        "replaceAll" => {
            need!(args,3);
            let pat = args[0].to_string_repr(); let rep = args[1].to_string_repr(); let txt = args[2].to_string_repr();
            let re = Regex::new(&pat).unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("regex.replaceAll: {}",e));});
            Value::Str(re.replace_all(&txt, rep.as_str()).to_string())
        }
        "split" => {
            need!(args,2);
            let pat = args[0].to_string_repr(); let txt = args[1].to_string_repr();
            let re = Regex::new(&pat).unwrap_or_else(|e|{crate::payjar::sdk::fail(format!("regex.split: {}",e));});
            let parts: Vec<Value> = re.split(&txt).map(|s| Value::Str(s.to_string())).collect();
            Value::List(Rc::new(RefCell::new(parts)))
        }
        "valid" => {
            need!(args,1);
            Value::Int(if Regex::new(&args[0].to_string_repr()).is_ok(){1}else{0})
        }
        _ => { crate::payjar::sdk::fail(format!("regex.{}() not found", name)); }
    }
}
