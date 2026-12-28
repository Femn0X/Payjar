//! Expression evaluation, separate from statement execution and package loading.
use super::{AstNode, NodeType, Env, PJObject, PJField, Value, Complex, Scope, builtins, jit, sdk, runtime_error, make_pending_task, resolve_task, call_func_with_vals, same_class};
use std::{cell::RefCell, rc::Rc};

pub fn eval(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Value {
    let _depth = sdk::enter_depth();
    sdk::tick();
    match node.typ {
        NodeType::Int   => Value::Int(node.int_val),
        NodeType::Float => Value::Float(node.fval),
        NodeType::Imaginary => Value::Comp(Complex::new(0.0, node.fval)),
        NodeType::Str   => Value::Str(node.str_val.clone().unwrap_or_default()),

        NodeType::TemplateStr => {
            let mut result = String::new();
            for part in &node.template_parts {
                let part = eval(env, part, self_obj.clone()).to_string_repr();
                sdk::check_value_size(result.len().saturating_add(part.len()));
                result.push_str(&part);
            }
            Value::Str(result)
        }

        NodeType::VarAccess => {
            let name = node.name.as_deref().unwrap();
            if name == "self" {
                if let Some(ref obj) = self_obj { return Value::Object(Rc::clone(obj)); }
            }
            Scope::get(&env.scope, name)
        }

        NodeType::Await => {
            let v = eval(env, node.left.as_ref().unwrap(), self_obj);
            resolve_task(env, v)
        }

        NodeType::Readln => {
            let prompt = eval(env, node.expr.as_ref().unwrap(), self_obj);
            Value::Str(sdk::read_line(&prompt.to_string_repr()))
        }

        NodeType::Readi => {
            let prompt = eval(env, node.expr.as_ref().unwrap(), self_obj);
            Value::Int(sdk::read_line(&prompt.to_string_repr()).trim().parse().unwrap_or(0))
        }

        NodeType::Readf => {
            let prompt = eval(env, node.expr.as_ref().unwrap(), self_obj);
            Value::Float(sdk::read_line(&prompt.to_string_repr()).trim().parse().unwrap_or(0.0))
        }

        NodeType::Index => eval_index(env, node, self_obj),

        NodeType::Throw => {
            let value = eval(env, node.expr.as_ref().unwrap(), self_obj);
            runtime_error(value.to_string_repr())
        }

        NodeType::Match => {
            let arm = select_match_arm(env, node, self_obj.clone());
            let result = arm.expr.as_deref().unwrap_or_else(|| runtime_error("Runtime Error: match expression requires a value".into()));
            eval(env, result, self_obj)
        }

        NodeType::BinaryOp => eval_binary(env, node, self_obj),

        NodeType::UnaryOp => eval_unary(env, node, self_obj),

        NodeType::LogicalOp => eval_logical(env, node, self_obj),

        NodeType::FuncCall => {
            let arg_vals: Vec<Value> = node.args.iter()
                .map(|a| eval(env, a, self_obj.clone()))
                .collect();
            let name = node.name.as_deref().unwrap();
            #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
            if let Some(Value::Foreign(remote)) = Scope::lookup(&env.scope, name) {
                return remote.call(&arg_vals);
            }
            builtins::eval_builtin_or_func(env, name, arg_vals, self_obj)
        }

        NodeType::ObjectCreation => eval_object_creation(env, node, self_obj),

        NodeType::MemberAccess => eval_member(env, node, self_obj),


        NodeType::Dict => {
            use rustc_hash::FxHashMap;
            let mut map: FxHashMap<String, Value> = FxHashMap::default();
            // args are interleaved: [key_node, val_node, key_node, val_node, ...]
            let mut i = 0;
            while i + 1 < node.args.len() {
                let key = node.args[i].str_val.clone().unwrap_or_default();
                let val = eval(env, &node.args[i + 1], self_obj.clone());
                map.insert(key, val);
                i += 2;
            }
            Value::Map(Rc::new(RefCell::new(map)))
        }

        NodeType::Array | NodeType::Generic => {
            let items: Vec<Value> = node.args.iter()
                .map(|a| eval(env, a, self_obj.clone()))
                .collect();
            Value::List(Rc::new(RefCell::new(items)))
        }

        NodeType::FuncDef | NodeType::ClassDef => Value::Null,
        _ => Value::Null,
    }
}

/// Evaluate the subject once, then test alternatives and guards in source order.
/// Only the selected arm is executed. Pattern comparison is type-aware rather
/// than using the coercing arithmetic equality operator.
pub(super) fn select_match_arm<'a>(
    env: &mut Env,
    node: &'a AstNode,
    self_obj: Option<Rc<RefCell<PJObject>>>,
) -> &'a AstNode {
    let subject = eval(env, node.expr.as_deref().unwrap(), self_obj.clone());
    for arm in &node.body {
        sdk::tick();
        let matched = arm.args.is_empty() || arm.args.iter().any(|pattern| {
            sdk::tick();
            if pattern.typ == NodeType::MemberAccess {
                let name = pattern.object.as_deref().unwrap().name.as_deref().unwrap();
                let variant = pattern.name.as_deref().unwrap();
                if !env.enums.get(name).is_some_and(|variants| variants.iter().any(|v| v == variant)) {
                    runtime_error(format!("Runtime Error: unknown enum match pattern {name}.{variant}"));
                }
            }
            let value = eval(env, pattern, self_obj.clone());
            match (&subject, &value) {
                (Value::Int(a), Value::Int(b)) => a == b,
                (Value::Bool(a), Value::Int(b)) => i64::from(*a as u8) == *b,
                (Value::Float(a), Value::Float(b)) => a == b,
                (Value::Str(a), Value::Str(b)) => a == b,
                (Value::Enum(a, av), Value::Enum(b, bv)) => a == b && av == bv,
                _ => false,
            }
        });
        if matched && arm.left.as_deref().map_or(true, |guard| eval(env, guard, self_obj.clone()).truthy()) {
            return arm;
        }
    }
    runtime_error("Runtime Error: no matching arm".into())
}

fn eval_index(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Value {
    let lst = eval(env, node.left.as_ref().unwrap(), self_obj.clone());
    let idx = eval(env, node.right.as_ref().unwrap(), self_obj);
    match lst {
        #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
        Value::Foreign(r) => r.index(&idx),
        Value::List(ref l) => {
            let items = l.borrow();
            let mut i = idx.as_int();
            if i < 0 { i = items.len() as i64 + i; }
            if i < 0 || i >= items.len() as i64 {
                runtime_error(format!("Runtime Error: List index {} out of range", i));
            }
            items[i as usize].clone()
        }
        Value::Str(ref s) => {
            let chars: Vec<char> = s.chars().collect();
            let mut i = idx.as_int();
            if i < 0 { i = chars.len() as i64 + i; }
            if i < 0 || i >= chars.len() as i64 {
                runtime_error(format!("Runtime Error: String index out of range"));
            }
            Value::Str(chars[i as usize].to_string())
        }
        Value::Map(ref m) => {
            let key = idx.to_string_repr();
            m.borrow().get(&key).cloned().unwrap_or_else(|| {
                runtime_error(format!("Runtime Error: Map key '{}' not found", key));
            })
        }
        _ => { runtime_error(format!("Runtime Error: Cannot index into that type")); }
    }
}

fn eval_binary(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Value {
    // Fast path for pure integer constants. It avoids constructing
    // intermediate Values; unsupported or overflowing expressions
    // retain the interpreter's normal semantics.
    // Embedded execution must account for each expression node.
    if !sdk::active() {
        if let Some(value) = jit::try_eval_integer_constant(node) { return Value::Int(value); }
    }
    let lv = eval(env, node.left.as_ref().unwrap(), self_obj.clone());
    let rv = eval(env, node.right.as_ref().unwrap(), self_obj);
    let op = node.str_val.as_deref().unwrap();
    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
    if matches!(lv, Value::Foreign(_)) || matches!(rv, Value::Foreign(_)) {
        let equal = match (&lv, &rv) {
            (Value::Foreign(a), Value::Foreign(b)) => a.same(b),
            _ => false,
        };
        match op {
            "==" => return Value::Int(if equal { 1 } else { 0 }),
            "!=" => return Value::Int(if equal { 0 } else { 1 }),
            _ => {
                if let Value::Foreign(remote) = &lv { return remote.binary(op, &rv, false); }
                if let Value::Foreign(remote) = &rv { return remote.binary(op, &lv, true); }
                runtime_error(format!("Unsupported foreign object operator '{op}'"))
            }
        }
    }
    let is_comp = matches!(lv, Value::Comp(_)) || matches!(rv, Value::Comp(_));
    if op == "+" {
        if matches!(lv, Value::Str(_)) || matches!(rv, Value::Str(_)) {
            let left = lv.to_string_repr();
            let right = rv.to_string_repr();
            sdk::check_value_size(left.len().saturating_add(right.len()));
            return Value::Str(left + &right);
        }
        if is_comp {
            let (l, r) = (lv.as_complex(), rv.as_complex());
            return Value::Comp(Complex::new(l.real + r.real, l.imag + r.imag));
        }
        if matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)) {
            return Value::Float(lv.as_float() + rv.as_float());
        }
        let (l, r) = (lv.as_int(), rv.as_int());
        return match l.checked_add(r) {
            Some(v) => Value::Int(v),
            None    => Value::Float(l as f64 + r as f64),
        };
    }
    match op {
        "-" => {
            if is_comp {
                let (l, r) = (lv.as_complex(), rv.as_complex());
                return Value::Comp(Complex::new(l.real - r.real, l.imag - r.imag));
            }
            if matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)) {
                return Value::Float(lv.as_float() - rv.as_float());
            }
            let (l, r) = (lv.as_int(), rv.as_int());
            match l.checked_sub(r) {
                Some(v) => Value::Int(v),
                None    => Value::Float(l as f64 - r as f64),
            }
        }
        "*" => {
            if is_comp {
                let (l, r) = (lv.as_complex(), rv.as_complex());
                return Value::Comp(Complex::new(
                    l.real * r.real - l.imag * r.imag,
                    l.real * r.imag + l.imag * r.real,
                ));
            }
            if matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)) {
                return Value::Float(lv.as_float() * rv.as_float());
            }
            let (l, r) = (lv.as_int(), rv.as_int());
            match l.checked_mul(r) {
                Some(v) => Value::Int(v),
                None    => Value::Float(l as f64 * r as f64),
            }
        }
        "/" => {
            if is_comp {
                let (l, r) = (lv.as_complex(), rv.as_complex());
                let denom = r.real * r.real + r.imag * r.imag;
                if denom == 0.0 { runtime_error(format!("Runtime Error: Division by zero")); }
                return Value::Comp(Complex::new(
                    (l.real * r.real + l.imag * r.imag) / denom,
                    (l.imag * r.real - l.real * r.imag) / denom,
                ));
            }
            if rv.as_float() == 0.0 { runtime_error(format!("Runtime Error: Division by zero")); }
            Value::Float(lv.as_float() / rv.as_float())
        }
        "%" => {
            if rv.as_int() == 0 { runtime_error(format!("Runtime Error: Modulo by zero")); }
            Value::Int(lv.as_int().checked_rem(rv.as_int()).unwrap_or(0))
        }
        // Bugfix: these used to always compare via as_int() (even
        // for two Floats), so e.g. `3.9 > 3.1` silently truncated
        // both sides to `3` first and evaluated to false. Now
        // Floats compare as floats, and Complex numbers -- which
        // have no natural total order -- support == / != but give
        // a clear error on </>/<=/>= instead of a meaningless
        // real-part-only comparison.
        "==" => {
            if let (Value::Str(ls), Value::Str(rs)) = (&lv, &rv) {
                Value::Int(if ls == rs { 1 } else { 0 })
            } else if let (Value::Enum(lt, lvar), Value::Enum(rt, rvar)) = (&lv, &rv) {
                Value::Int(if lt == rt && lvar == rvar { 1 } else { 0 })
            } else if is_comp {
                let (l, r) = (lv.as_complex(), rv.as_complex());
                Value::Int(if l.real == r.real && l.imag == r.imag { 1 } else { 0 })
            } else if matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)) {
                Value::Int(if lv.as_float() == rv.as_float() { 1 } else { 0 })
            } else { Value::Int(if lv.as_int() == rv.as_int() { 1 } else { 0 }) }
        }
        "!=" => {
            if let (Value::Str(ls), Value::Str(rs)) = (&lv, &rv) {
                Value::Int(if ls != rs { 1 } else { 0 })
            } else if let (Value::Enum(lt, lvar), Value::Enum(rt, rvar)) = (&lv, &rv) {
                Value::Int(if lt != rt || lvar != rvar { 1 } else { 0 })
            } else if is_comp {
                let (l, r) = (lv.as_complex(), rv.as_complex());
                Value::Int(if l.real != r.real || l.imag != r.imag { 1 } else { 0 })
            } else if matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)) {
                Value::Int(if lv.as_float() != rv.as_float() { 1 } else { 0 })
            } else { Value::Int(if lv.as_int() != rv.as_int() { 1 } else { 0 }) }
        }
        "<" | ">" | "<=" | ">=" => {
            if is_comp {
                runtime_error(format!("Runtime Error: '{}' is not supported between complex numbers (no natural ordering)", op));
            }
            let b = if matches!(lv, Value::Float(_)) || matches!(rv, Value::Float(_)) {
                let (l, r) = (lv.as_float(), rv.as_float());
                match op { "<" => l < r, ">" => l > r, "<=" => l <= r, _ => l >= r }
            } else {
                let (l, r) = (lv.as_int(), rv.as_int());
                match op { "<" => l < r, ">" => l > r, "<=" => l <= r, _ => l >= r }
            };
            Value::Int(if b { 1 } else { 0 })
        }
        _    => { runtime_error(format!("Runtime Error: Unknown operator '{}'", op)); }
    }
}

fn eval_unary(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Value {
    let v = eval(env, node.left.as_ref().unwrap(), self_obj);
    match node.str_val.as_deref().unwrap() {
        // Bugfix: this used to always do Value::Int(-v.as_int()),
        // so negating a Float truncated it to an integer first --
        // e.g. -3.5 evaluated to the Int -3 instead of the Float
        // -3.5. Now negation preserves the operand's type.
        "-" => match &v {
            Value::Float(f) => Value::Float(-f),
            Value::Comp(c)  => Value::Comp(Complex::new(-c.real, -c.imag)),
            _ => v.as_int().checked_neg().map(Value::Int).unwrap_or_else(|| Value::Float(-(v.as_int() as f64))),
        },
        "not"|"!" => Value::Int(if !v.truthy() { 1 } else { 0 }),
        _ => v,
    }
}

fn eval_logical(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Value {
    let lv = eval(env, node.left.as_ref().unwrap(), self_obj.clone());
    match node.str_val.as_deref().unwrap() {
        "and" => {
            if !lv.truthy() { Value::Int(0) }
            else {
                let rv = eval(env, node.right.as_ref().unwrap(), self_obj);
                Value::Int(if rv.truthy() { 1 } else { 0 })
            }
        }
        "or" => {
            if lv.truthy() { Value::Int(1) }
            else {
                let rv = eval(env, node.right.as_ref().unwrap(), self_obj);
                Value::Int(if rv.truthy() { 1 } else { 0 })
            }
        }
        _ => { runtime_error(format!("Runtime Error: Unknown logical op")); }
    }
}

fn eval_object_creation(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Value {
    let class_name = node.name.as_deref().unwrap();
    #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
    if !env.classes.contains_key(class_name) {
        if let Some(Value::Foreign(remote)) = Scope::lookup(&env.scope, class_name) {
            if !node.params.is_empty() { runtime_error("TypeError: foreign classes do not support Payjar type arguments".into()); }
            let args: Vec<Value> = node.args.iter().map(|a| eval(env, a, self_obj.clone())).collect();
            return remote.call(&args);
        }
    }
    let mut cls = env.classes.get(class_name).cloned().unwrap_or_else(|| {
        runtime_error(format!("Runtime Error: Undefined class '{}'", class_name));
    });
    if cls.params.len() != node.params.len() {
        runtime_error(format!("TypeError: class '{class_name}' expects {} type arguments, got {}", cls.params.len(), node.params.len()));
    }
    if !cls.params.is_empty() {
        let parameters = cls.params.clone();
        let arguments = &node.params;
        for field in &mut cls.fields {
            field.var_type = super::substitute_class_type(&field.var_type, &parameters, arguments);
        }
        // Object-local class metadata carries the concrete type arguments.
        cls.params = arguments.clone();
    }
    let fields: Vec<PJField> = cls.fields.iter().map(|fd| {
        let fv = if let Some(ref e) = fd.expr {
            let value = eval(env, e, None);
            if !cls.params.is_empty() && !super::value_matches_declared_type(&value, &fd.var_type) {
                runtime_error(format!("TypeError: field '{}' expects '{}'", fd.name.as_deref().unwrap_or("?"), fd.var_type));
            }
            value
        } else { Value::Null };
        PJField { name: fd.name.clone().unwrap(), val: fv, is_const: fd.is_const(), is_private: fd.is_private() }
    }).collect();
    let obj = Rc::new(RefCell::new(PJObject {
        class_name: class_name.to_string(),
        fields,
        class_def: cls.clone(),
    }));
    let arg_vals: Vec<Value> = node.args.iter()
        .map(|a| eval(env, a, self_obj.clone()))
        .collect();
    if let Some(ref ctor) = cls.constructor {
        if ctor.is_private() && !same_class(&self_obj, class_name) {
            runtime_error(format!("Runtime Error: constructor of '{}' is private and cannot be called from here", class_name));
        }
        call_func_with_vals(env, ctor, arg_vals, Some(Rc::clone(&obj)));
    } else if !node.args.is_empty() {
        runtime_error(format!("Runtime Error: Class '{}' has no constructor but got args", class_name));
    }
    Value::Object(obj)
}

fn eval_member(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>) -> Value {
    // `EnumName.VARIANT` -- checked *before* evaluating `node.object`
    // as an ordinary expression, since an enum type name (e.g.
    // `Color`) isn't a variable and evaluating it as one would just
    // fail with "Undefined variable".
    if let NodeType::VarAccess = node.object.as_ref().unwrap().typ {
        let obj_name = node.object.as_ref().unwrap().name.as_deref().unwrap();
        if let Some(variants) = env.enums.get(obj_name).cloned() {
            let member_name = node.name.as_deref().unwrap();
            if !variants.iter().any(|v| v == member_name) {
                runtime_error(format!(
                    "Runtime Error: enum '{}' has no variant '{}'", obj_name, member_name));
            }
            return Value::Enum(obj_name.to_string(), member_name.to_string());
        }
    }

    let obj_val = eval(env, node.object.as_ref().unwrap(), self_obj.clone());
    let member_name = node.name.as_deref().unwrap();
    match obj_val {
        #[cfg(all(feature = "foreign-runtime", not(target_family = "wasm")))]
        Value::Foreign(remote) => {
            if node.is_call() {
                let args: Vec<Value> = node.args.iter().map(|a| eval(env, a, self_obj.clone())).collect();
                remote.member_call(member_name, &args)
            } else { remote.get(member_name) }
        }
        // Java-style enum convenience methods: `Color.RED.name()` and
        // `Color.RED.ordinal()`.
        Value::Enum(ref enum_name, ref variant) => match member_name {
            "name" => Value::Str(variant.clone()),
            "ordinal" => {
                let variants = env.enums.get(enum_name).cloned().unwrap_or_default();
                let idx = variants.iter().position(|v| v == variant).unwrap_or(0);
                Value::Int(idx as i64)
            }
            _ => runtime_error(format!(
                "Runtime Error: enum '{}' has no member '{}'", enum_name, member_name)),
        },
        Value::List(ref l) => eval_list_member(env, node, self_obj, member_name, l),
        Value::Object(ref obj_rc) => eval_object_member(env, node, self_obj, member_name, obj_rc),
        _ => { runtime_error(format!("Runtime Error: Member access on non-object/list")); }
    }
}

fn eval_list_member(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>, member_name: &str, l: &Rc<RefCell<Vec<Value>>>) -> Value {
    if node.is_call() {
        let avals: Vec<Value> = node.args.iter()
            .map(|a| eval(env, a, self_obj.clone()))
            .collect();
        match member_name {
            "append" => {
                if avals.len() != 1 { runtime_error(format!("append() takes 1 arg")); }
                l.borrow_mut().push(avals.into_iter().next().unwrap());
                Value::Null
            }
            "pop" => {
                if avals.len() > 1 { runtime_error("pop() takes 0 or 1 argument".into()); }
                let mut items = l.borrow_mut();
                if items.is_empty() { runtime_error("Runtime Error: pop from empty list".into()); }
                let idx = match avals.first() {
                    Some(value) => usize::try_from(value.as_int()).ok().filter(|&i| i < items.len())
                        .unwrap_or_else(|| runtime_error("Runtime Error: pop index out of range".into())),
                    None => items.len() - 1,
                };
                items.remove(idx)
            }
            "remove" => {
                if avals.len() != 1 { runtime_error(format!("remove() takes 1 arg")); }
                let mut items = l.borrow_mut();
                let pos = items.iter().position(|v| match (v, &avals[0]) {
                    (Value::Str(a), Value::Str(b)) => a == b,
                    (a, b) => a.as_int() == b.as_int(),
                });
                match pos {
                    Some(i) => { items.remove(i); Value::Null }
                    None => { runtime_error(format!("Runtime Error: remove: value not in list")); }
                }
            }
            "len" | "length" => Value::Int(l.borrow().len() as i64),
            "contains" => {
                if avals.len() != 1 { runtime_error(format!("contains() takes 1 arg")); }
                let found = l.borrow().iter().any(|v| match (v, &avals[0]) {
                    (Value::Str(a), Value::Str(b)) => a == b,
                    (a, b) => a.as_int() == b.as_int(),
                });
                Value::Int(if found { 1 } else { 0 })
            }
            _ => { runtime_error(format!("Runtime Error: List has no method '{}'", member_name)); }
        }
    } else {
        match member_name {
            "len" | "length" => Value::Int(l.borrow().len() as i64),
            _ => { runtime_error(format!("Runtime Error: List has no field '{}'", member_name)); }
        }
    }
}

fn eval_object_member(env: &mut Env, node: &AstNode, self_obj: Option<Rc<RefCell<PJObject>>>, member_name: &str, obj_rc: &Rc<RefCell<PJObject>>) -> Value {
    if node.is_call() {
        let class_name = obj_rc.borrow().class_name.clone();
        if let Some(v) = builtins::eval_builtin_module_method(
            class_name.as_str(), member_name, &node.args, env, self_obj.clone())
        {
            return v;
        }
        let method = { let obj = obj_rc.borrow(); obj.find_method(member_name).cloned() };
        let method = method.unwrap_or_else(|| {
            runtime_error(format!("Runtime Error: Method '{}' not found on '{}'",
                member_name, obj_rc.borrow().class_name));
        });
        if method.is_private() && !same_class(&self_obj, &class_name) {
            runtime_error(format!("Runtime Error: Method '{}' is private on '{}' and cannot be called from here",
                member_name, class_name));
        }
        let avals: Vec<Value> = node.args.iter()
            .map(|a| eval(env, a, self_obj.clone()))
            .collect();
        if method.is_async() {
            make_pending_task(method, avals, Some(Rc::clone(obj_rc)))
        } else {
            call_func_with_vals(env, &method, avals, Some(Rc::clone(obj_rc)))
        }
    } else {
        let (field_val, is_private_field, class_name) = {
            let obj = obj_rc.borrow();
            let field = obj.find_field(member_name).unwrap_or_else(|| {
                runtime_error(format!("Runtime Error: Field '{}' not found", member_name));
            });
            (field.val.clone(), field.is_private, obj.class_name.clone())
        };
        if is_private_field && !same_class(&self_obj, &class_name) {
            runtime_error(format!("Runtime Error: Field '{}' is private on '{}' and cannot be accessed from here",
                member_name, class_name));
        }
        field_val
    }
}
