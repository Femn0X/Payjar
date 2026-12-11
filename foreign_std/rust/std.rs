//! No third-party crates. The worker passes valid borrowed UTF-8 byte buffers.
use std::{cmp::Ordering, slice};

#[no_mangle]
pub extern "C" fn pjstd_abi_version() -> u32 { 1 }
#[no_mangle]
pub extern "C" fn pjstd_sqrt(x: f64) -> f64 { x.sqrt() }
#[no_mangle]
pub extern "C" fn pjstd_sin(x: f64) -> f64 { x.sin() }
#[no_mangle]
pub extern "C" fn pjstd_cos(x: f64) -> f64 { x.cos() }
#[no_mangle]
pub extern "C" fn pjstd_tan(x: f64) -> f64 { x.tan() }
#[no_mangle]
pub extern "C" fn pjstd_floor(x: f64) -> f64 { x.floor() }
#[no_mangle]
pub extern "C" fn pjstd_ceil(x: f64) -> f64 { x.ceil() }
#[no_mangle]
pub extern "C" fn pjstd_abs(x: f64) -> f64 { x.abs() }
#[no_mangle]
pub extern "C" fn pjstd_log(x: f64) -> f64 { x.ln() }
#[no_mangle]
pub extern "C" fn pjstd_exp(x: f64) -> f64 { x.exp() }
#[no_mangle]
pub extern "C" fn pjstd_pow(x: f64, y: f64) -> f64 { x.powf(y) }
#[no_mangle]
pub extern "C" fn pjstd_hypot(x: f64, y: f64) -> f64 { x.hypot(y) }
#[no_mangle]
pub extern "C" fn pjstd_byte_len(_s: *const u8, n: usize) -> usize { n }

/// Safety: pointers must be nonnull, valid for their supplied byte lengths.
#[no_mangle]
pub unsafe extern "C" fn pjstd_compare(a: *const u8, n: usize, b: *const u8, m: usize) -> i32 {
    match slice::from_raw_parts(a, n).cmp(slice::from_raw_parts(b, m)) {
        Ordering::Less => -1, Ordering::Equal => 0, Ordering::Greater => 1,
    }
}
/// Safety: pointers must be nonnull, valid for their supplied byte lengths.
#[no_mangle]
pub unsafe extern "C" fn pjstd_find(a: *const u8, n: usize, b: *const u8, m: usize) -> i64 {
    if m == 0 { return 0; }
    let haystack = slice::from_raw_parts(a, n);
    let needle = slice::from_raw_parts(b, m);
    haystack.windows(m).position(|w| w == needle).map_or(-1, |i| i as i64)
}
/// Safety: pointers must be nonnull, valid for their supplied byte lengths.
#[no_mangle]
pub unsafe extern "C" fn pjstd_starts_with(a: *const u8, n: usize, b: *const u8, m: usize) -> i32 {
    slice::from_raw_parts(a, n).starts_with(slice::from_raw_parts(b, m)) as i32
}
/// Safety: pointers must be nonnull, valid for their supplied byte lengths.
#[no_mangle]
pub unsafe extern "C" fn pjstd_ends_with(a: *const u8, n: usize, b: *const u8, m: usize) -> i32 {
    slice::from_raw_parts(a, n).ends_with(slice::from_raw_parts(b, m)) as i32
}
