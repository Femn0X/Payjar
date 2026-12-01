//! Native UTC calendar and clock functions.
use crate::payjar::{Value, sdk};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub fn eval_time_builtin(name: &str, args: Vec<Value>) -> Value {
    match name {
        "now" => {
            let seconds = match SystemTime::now().duration_since(UNIX_EPOCH) {
                Ok(duration) => duration.as_secs_f64(),
                Err(error) => -error.duration().as_secs_f64(),
            };
            Value::Float(seconds)
        }
        "nowMs" => {
            let millis = match SystemTime::now().duration_since(UNIX_EPOCH) {
                Ok(duration) => i64::try_from(duration.as_millis()).ok(),
                Err(error) => i64::try_from(error.duration().as_millis()).ok().and_then(i64::checked_neg),
            };
            Value::Int(millis.unwrap_or_else(|| sdk::fail("time.nowMs: timestamp out of range".into())))
        }
        "sleep" => {
            need!(args,1);
            let duration = Duration::try_from_secs_f64(args[0].as_float())
                .unwrap_or_else(|_| sdk::fail("time.sleep: invalid duration".into()));
            std::thread::sleep(duration);
            Value::Null
        }
        "sleepMs" => {
            need!(args,1);
            let millis = u64::try_from(args[0].as_int())
                .unwrap_or_else(|_| sdk::fail("time.sleepMs: invalid duration".into()));
            std::thread::sleep(Duration::from_millis(millis));
            Value::Null
        }
        "format" => {
            need!(args,1);
            Value::Str(format_timestamp(args[0].as_int()))
        }
        "timestamp" => {
            need!(args,1);
            let source = args[0].to_string_repr();
            Value::Int(parse_timestamp(&source).unwrap_or_else(|| {
                sdk::fail("time.timestamp: expected valid UTC YYYY-MM-DD HH:MM:SS".into())
            }))
        }
        _ => sdk::fail(format!("time.{name}() not found")),
    }
}

// Proleptic Gregorian calendar. Work in complete 400-year cycles starting
// in March so that leap days fall at the end of each year. Unix timestamps
// cover fewer than 1.1e14 days; the intermediate i64 values remain in range.
fn format_timestamp(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400) + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let march_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * march_month + 2) / 5 + 1;
    let month = march_month + if march_month < 10 { 3 } else { -9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    let clock = seconds.rem_euclid(86_400);
    let (hour, minute, second) = (clock / 3_600, (clock / 60) % 60, clock % 60);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

fn parse_timestamp(source: &str) -> Option<i64> {
    let bytes = source.as_bytes();
    if bytes.len() != 19 || bytes[4] != b'-' || bytes[7] != b'-'
        || bytes[10] != b' ' || bytes[13] != b':' || bytes[16] != b':' {
        return None;
    }
    let number = |start: usize, end: usize| {
        let field = bytes.get(start..end)?;
        if !field.iter().all(u8::is_ascii_digit) { return None; }
        std::str::from_utf8(field).ok()?.parse::<i64>().ok()
    };
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    let last_day = *month_days.get(usize::try_from(month - 1).ok()?)?;
    if day < 1 || day > last_day || hour > 23 || minute > 59 || second > 59 { return None; }
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let march_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * march_month + 2) / 5 + day - 1;
    let days = era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468;
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utc_calendar_roundtrips_leap_days_and_pre_epoch() {
        for (seconds, expected) in [
            (-1, "1969-12-31 23:59:59"),
            (0, "1970-01-01 00:00:00"),
            (68_169_600, "1972-02-29 00:00:00"),
            (951_782_400, "2000-02-29 00:00:00"),
            (4_107_542_400, "2100-03-01 00:00:00"),
        ] {
            assert_eq!(format_timestamp(seconds), expected);
            assert_eq!(parse_timestamp(expected), Some(seconds));
        }
        for invalid in ["2001-02-29 00:00:00", "2100-02-29 00:00:00", "2024-13-01 00:00:00", "2024-01-01 24:00:00", "2024-01-01 00:00:60", "é"] {
            assert_eq!(parse_timestamp(invalid), None);
        }
        assert!(!format_timestamp(i64::MIN).is_empty());
        assert!(!format_timestamp(i64::MAX).is_empty());
    }
}
