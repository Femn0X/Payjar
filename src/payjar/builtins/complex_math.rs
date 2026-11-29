//! complex math built-ins.
use crate::payjar::{Complex, Value};

pub fn eval_cmath_builtin(name: &str, args: Vec<Value>) -> Value {
    fn mk(r: f64, i: f64) -> Value { Value::Comp(Complex::new(r, i)) }
    fn unpack(v: &Value) -> (f64, f64) { let c = v.as_complex(); (c.real, c.imag) }
    match name {
        "complex" => { need!(args,2); mk(args[0].as_float(), args[1].as_float()) }
        "real"    => { need!(args,1); let (r,_)=unpack(&args[0]); Value::Float(r) }
        "imag"    => { need!(args,1); let (_,i)=unpack(&args[0]); Value::Float(i) }
        "abs"     => { need!(args,1); let (r,i)=unpack(&args[0]); Value::Float((r*r+i*i).sqrt()) }
        "phase"   => { need!(args,1); let (r,i)=unpack(&args[0]); Value::Float(i.atan2(r)) }
        "conj"    => { need!(args,1); let (r,i)=unpack(&args[0]); mk(r,-i) }
        "add"     => { need!(args,2); let (ar,ai)=unpack(&args[0]);let (br,bi)=unpack(&args[1]); mk(ar+br,ai+bi) }
        "sub"     => { need!(args,2); let (ar,ai)=unpack(&args[0]);let (br,bi)=unpack(&args[1]); mk(ar-br,ai-bi) }
        "mul"     => { need!(args,2); let (ar,ai)=unpack(&args[0]);let (br,bi)=unpack(&args[1]); mk(ar*br-ai*bi, ar*bi+ai*br) }
        "div"     => { need!(args,2); let (ar,ai)=unpack(&args[0]);let (br,bi)=unpack(&args[1]); let d=br*br+bi*bi; if d==0.0{crate::payjar::sdk::fail(format!("cmath.div: division by zero"));} mk((ar*br+ai*bi)/d,(ai*br-ar*bi)/d) }
        "sqrt"    => { need!(args,1); let (r,i)=unpack(&args[0]); let s = Complex::new(r,i).sqrt(); mk(s.real,s.imag) }
        "exp"     => { need!(args,1); let (r,i)=unpack(&args[0]); let er=r.exp(); mk(er*i.cos(),er*i.sin()) }
        "ln"      => { need!(args,1); let (r,i)=unpack(&args[0]); let m=(r*r+i*i).sqrt(); if m==0.0{crate::payjar::sdk::fail(format!("cmath.ln: zero"));} mk(m.ln(),i.atan2(r)) }
        "pow"     => { need!(args,2); let (ar,ai)=unpack(&args[0]);let (br,bi)=unpack(&args[1]); let r = Complex::new(ar,ai).powc(Complex::new(br,bi)); mk(r.real,r.imag) }
        "sin"     => { need!(args,1); let (r,i)=unpack(&args[0]); mk(r.sin()*i.cosh(), r.cos()*i.sinh()) }
        "cos"     => { need!(args,1); let (r,i)=unpack(&args[0]); mk(r.cos()*i.cosh(),-r.sin()*i.sinh()) }
        "polar"   => { need!(args,2); let r=args[0].as_float();let theta=args[1].as_float(); mk(r*theta.cos(),r*theta.sin()) }
        "toString"=> { need!(args,1); let (r,i)=unpack(&args[0]); Value::Str(Complex::new(r,i).to_display()) }
        _ => { crate::payjar::sdk::fail(format!("cmath.{}() not found", name)); }
    }
}
