//! host time built-ins.
use crate::payjar::Value;
use std::time::Duration;

pub fn eval_time_builtin(name: &str, args: Vec<Value>) -> Value {
    use std::time::{SystemTime, UNIX_EPOCH};
    match name {
        "now"   => Value::Float(SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_secs_f64()).unwrap_or(0.0)),
        "nowMs" => Value::Int(SystemTime::now().duration_since(UNIX_EPOCH).map(|d|d.as_millis() as i64).unwrap_or(0)),
        "sleep" => { need!(args,1); let seconds = args[0].as_float(); let duration = Duration::try_from_secs_f64(seconds).unwrap_or_else(|_| crate::payjar::sdk::fail("time.sleep: invalid duration".into())); std::thread::sleep(duration); Value::Null }
        "sleepMs"=>{ need!(args,1); let millis = u64::try_from(args[0].as_int()).unwrap_or_else(|_| crate::payjar::sdk::fail("time.sleepMs: invalid duration".into())); std::thread::sleep(Duration::from_millis(millis)); Value::Null }
        "format"=> {
            // time.format(timestamp_secs, "format_string") — basic formatting
            need!(args,1);
            let secs = args[0].as_int() as u64;
            // Manual UTC breakdown (no chrono dep)
            let s = secs % 60; let m = (secs/60)%60; let h=(secs/3600)%24;
            let days = secs/86400;
            let y400=days/146097; let r=days%146097;
            let y100=r/36524; let r=r%36524;
            let y4=r/1461; let r=r%1461;
            let y1=r/365; let r=r%365;
            let year=y400*400+y100*100+y4*4+y1+1970;
            let leap=(year%4==0&&year%100!=0)||(year%400==0);
            let months=[31u64,if leap{29}else{28},31,30,31,30,31,31,30,31,30,31];
            let mut month=1u64; let mut day=r+1;
            for mlen in &months{ if day>*mlen{day-=mlen;month+=1;}else{break;} }
            Value::Str(format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}",year,month,day,h,m,s))
        }
        "timestamp" => {
            // Parse "YYYY-MM-DD HH:MM:SS" → unix seconds (very basic)
            need!(args,1);
            let _s = args[0].to_string_repr();
            // Just return 0 for now — full parsing needs chrono
            pj_eprintln!("time.timestamp: use time.now() for current timestamp; parsing not yet supported");
            Value::Int(0)
        }
        _ => { crate::payjar::sdk::fail(format!("time.{}() not found", name)); }
    }
}
