//! math built-ins.
use crate::payjar::Value;

pub fn eval_math_builtin(name: &str, args: Vec<Value>) -> Value {
    match name {
        "pi"  => return Value::Float(std::f64::consts::PI),
        "e"   => return Value::Float(std::f64::consts::E),
        "tau" => return Value::Float(std::f64::consts::TAU),
        "inf" => return Value::Float(f64::INFINITY),
        "nan" => return Value::Float(f64::NAN),
        _ => {}
    }
    match name {
        "abs"   => { need!(args,1); match &args[0]{ Value::Int(i)=>i.checked_abs().map(Value::Int).unwrap_or_else(|| Value::Float((*i as f64).abs())), Value::Comp(c)=>Value::Float(c.real.hypot(c.imag)), _=>Value::Float(args[0].as_float().abs()) } }
        "sqrt"  => { need!(args,1); let x=args[0].as_float(); if x<0.0{crate::payjar::sdk::fail(format!("math.sqrt: arg>=0"));} Value::Float(x.sqrt()) }
        "cbrt"  => { need!(args,1); Value::Float(args[0].as_float().cbrt()) }
        "ceil"  => { need!(args,1); Value::Float(args[0].as_float().ceil()) }
        "round" => { need!(args,1); Value::Float(args[0].as_float().round()) }
        "trunc" => { need!(args,1); Value::Float(args[0].as_float().trunc()) }
        "fract" => { need!(args,1); Value::Float(args[0].as_float().fract()) }
        "sign"  => { need!(args,1); let x=args[0].as_float(); if x>0.0{Value::Int(1)}else if x<0.0{Value::Int(-1)}else{Value::Int(0)} }
        "floor" => match args.len() {
            1 => Value::Float(args[0].as_float().floor()),
            2 => { let a=args[0].as_int(); let b=args[1].as_int(); if b==0{crate::payjar::sdk::fail(format!("math.floor: div by zero"));} a.checked_div_euclid(b).map(Value::Int).unwrap_or_else(|| Value::Float(a as f64 / b as f64)) }
            _ => { crate::payjar::sdk::fail(format!("math.floor() takes 1 or 2 args")); }
        },
        "pow"   => { need!(args,2); if let(Value::Int(b),Value::Int(e))=(&args[0],&args[1]){if *e>=0 { if let Ok(exp) = u32::try_from(*e) { if let Some(value) = b.checked_pow(exp) { return Value::Int(value); } } }} Value::Float(args[0].as_float().powf(args[1].as_float())) }
        "exp"   => { need!(args,1); Value::Float(args[0].as_float().exp()) }
        "ln"    => { need!(args,1); let x=args[0].as_float(); if x<=0.0{crate::payjar::sdk::fail(format!("math.ln: arg>0"));} Value::Float(x.ln()) }
        "log"   => { need!(args,2); let x=args[0].as_float(); let b=args[1].as_float(); if x<=0.0||b<=0.0||b==1.0{crate::payjar::sdk::fail(format!("math.log: invalid"));} Value::Float(x.log(b)) }
        "log2"  => { need!(args,1); let x=args[0].as_float(); if x<=0.0{crate::payjar::sdk::fail(format!("math.log2: arg>0"));} Value::Float(x.log2()) }
        "log10" => { need!(args,1); let x=args[0].as_float(); if x<=0.0{crate::payjar::sdk::fail(format!("math.log10: arg>0"));} Value::Float(x.log10()) }
        "sin"   => { need!(args,1); Value::Float(args[0].as_float().sin()) }
        "cos"   => { need!(args,1); Value::Float(args[0].as_float().cos()) }
        "tan"   => { need!(args,1); Value::Float(args[0].as_float().tan()) }
        "asin"  => { need!(args,1); Value::Float(args[0].as_float().asin()) }
        "acos"  => { need!(args,1); Value::Float(args[0].as_float().acos()) }
        "atan"  => { need!(args,1); Value::Float(args[0].as_float().atan()) }
        "atan2" => { need!(args,2); Value::Float(args[0].as_float().atan2(args[1].as_float())) }
        "sinh"  => { need!(args,1); Value::Float(args[0].as_float().sinh()) }
        "cosh"  => { need!(args,1); Value::Float(args[0].as_float().cosh()) }
        "tanh"  => { need!(args,1); Value::Float(args[0].as_float().tanh()) }
        "toRad" => { need!(args,1); Value::Float(args[0].as_float().to_radians()) }
        "toDeg" => { need!(args,1); Value::Float(args[0].as_float().to_degrees()) }
        "hypot" => { need!(args,2); Value::Float(args[0].as_float().hypot(args[1].as_float())) }
        "isNan" => { need!(args,1); Value::Int(if args[0].as_float().is_nan(){1}else{0}) }
        "isInf" => { need!(args,1); Value::Int(if args[0].as_float().is_infinite(){1}else{0}) }
        "min"   => { if args.is_empty(){crate::payjar::sdk::fail(format!("math.min: need args"));} let vals:Vec<f64>=if args.len()==1{if let Value::List(l)=&args[0]{l.borrow().iter().map(|v|v.as_float()).collect()}else{vec![args[0].as_float()]}}else{args.iter().map(|v|v.as_float()).collect()}; Value::Float(vals.into_iter().fold(f64::INFINITY,f64::min)) }
        "max"   => { if args.is_empty(){crate::payjar::sdk::fail(format!("math.max: need args"));} let vals:Vec<f64>=if args.len()==1{if let Value::List(l)=&args[0]{l.borrow().iter().map(|v|v.as_float()).collect()}else{vec![args[0].as_float()]}}else{args.iter().map(|v|v.as_float()).collect()}; Value::Float(vals.into_iter().fold(f64::NEG_INFINITY,f64::max)) }
        "sum" => sum_values(args),
        "clamp" => {
            need!(args,3);
            let (value, lower, upper) = (args[0].as_float(), args[1].as_float(), args[2].as_float());
            if lower.is_nan() || upper.is_nan() || lower > upper {
                crate::payjar::sdk::fail("math.clamp: expected ordered, non-NaN bounds".into());
            }
            Value::Float(value.clamp(lower, upper))
        }
        "lerp"  => { need!(args,3); let a=args[0].as_float();let b=args[1].as_float();let t=args[2].as_float(); Value::Float(a+(b-a)*t) }
        "gcd"   => { need!(args,2); let mut a=args[0].as_int().unsigned_abs();let mut b=args[1].as_int().unsigned_abs(); while b!=0{let t=b;b=a%b;a=t;} i64::try_from(a).map(Value::Int).unwrap_or_else(|_| Value::Float(a as f64)) }
        "lcm"   => { need!(args,2); let a=args[0].as_int().unsigned_abs();let b=args[1].as_int().unsigned_abs(); if a==0||b==0{return Value::Int(0);} let mut ga=a;let mut gb=b; while gb!=0{let t=gb;gb=ga%gb;ga=t;} { let value = (a/ga) as u128 * b as u128; i64::try_from(value).map(Value::Int).unwrap_or_else(|_| Value::Float(value as f64)) } }
        _ => { crate::payjar::sdk::fail(format!("math.{}() not found", name)); }
    }
}

fn sum_values(args: Vec<Value>) -> Value {
    if args.is_empty() { crate::payjar::sdk::fail("math.sum: need args".into()); }
    let values = if let [Value::List(list)] = args.as_slice() { list.borrow().clone() } else { args };
    // Preserve exact integer sums until the result exceeds the integer range.
    if values.iter().all(|value| matches!(value, Value::Int(_))) {
        let total: i128 = values.iter().map(|value| i128::from(value.as_int())).sum();
        return i64::try_from(total).map(Value::Int).unwrap_or_else(|_| Value::Float(total as f64));
    }
    let total: f64 = values.iter().map(Value::as_float).sum();
    if values.iter().all(|value| value.as_float().fract() == 0.0)
        && total.is_finite() && total >= i64::MIN as f64 && total < 9_223_372_036_854_775_808.0 {
        Value::Int(total as i64)
    } else {
        Value::Float(total)
    }
}
