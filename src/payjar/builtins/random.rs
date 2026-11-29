//! random built-ins.
use crate::payjar::Value;

pub fn eval_random_builtin(name: &str, args: Vec<Value>) -> Value {
    fn rng() -> u64 {
        let mut b = [0u8; 8];
        if let Err(error) = getrandom::getrandom(&mut b) {
            crate::payjar::sdk::fail(format!("random: operating-system RNG unavailable: {error}"));
        }
        u64::from_le_bytes(b)
    }
    fn sample_below(width: u128) -> u128 {
        let domain = 1u128 << 64;
        if !(1..=domain).contains(&width) {
            crate::payjar::sdk::fail("random: invalid sampling range".into());
        }
        let limit = domain - domain % width;
        loop {
            let value = u128::from(rng());
            if value < limit { return value % width; }
        }
    }
    fn unit_float() -> f64 {
        (rng() >> 11) as f64 / ((1u64 << 53) as f64)
    }
    match name {
        "randint"   => { need!(args,2); let lo=args[0].as_int();let hi=args[1].as_int(); if lo>hi{crate::payjar::sdk::fail(format!("random.randint: lo>hi"));} { let width = (i128::from(hi) - i128::from(lo) + 1) as u128; Value::Int((i128::from(lo) + sample_below(width) as i128) as i64) } }
        "random"    => Value::Float(unit_float()),
        "randFloat" => { need!(args,2); let lo=args[0].as_float();let hi=args[1].as_float(); { if !lo.is_finite() || !hi.is_finite() || lo > hi { crate::payjar::sdk::fail("random.randFloat: expected finite ordered bounds".into()); } let fraction = unit_float(); Value::Float(lo * (1.0 - fraction) + hi * fraction) } }
        "choice"    => { need!(args,1); if let Value::List(ref l)=args[0]{ let b=l.borrow(); if b.is_empty(){crate::payjar::sdk::fail(format!("random.choice: empty list"));} b[sample_below(b.len() as u128) as usize].clone() }else{crate::payjar::sdk::fail(format!("random.choice: need list"));} }
        "shuffle"   => { need!(args,1); if let Value::List(ref l)=args[0]{ let mut b=l.borrow_mut(); for i in (1..b.len()).rev(){let j=sample_below((i+1) as u128) as usize;b.swap(i,j);} Value::Null }else{crate::payjar::sdk::fail(format!("random.shuffle: need list"));} }
        "seed"      => Value::Null,
        _ => { crate::payjar::sdk::fail(format!("random.{}() not found", name)); }
    }
}
