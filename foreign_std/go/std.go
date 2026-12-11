package main

/*
#include <stdint.h>
#include <stddef.h>
*/
import "C"

import (
    "math"
    "strings"
)

//export pjstd_abi_version
func pjstd_abi_version() C.uint32_t { return 1 }

//export pjstd_sqrt
func pjstd_sqrt(x C.double) C.double { return C.double(math.Sqrt(float64(x))) }

//export pjstd_sin
func pjstd_sin(x C.double) C.double { return C.double(math.Sin(float64(x))) }

//export pjstd_cos
func pjstd_cos(x C.double) C.double { return C.double(math.Cos(float64(x))) }

//export pjstd_tan
func pjstd_tan(x C.double) C.double { return C.double(math.Tan(float64(x))) }

//export pjstd_floor
func pjstd_floor(x C.double) C.double { return C.double(math.Floor(float64(x))) }

//export pjstd_ceil
func pjstd_ceil(x C.double) C.double { return C.double(math.Ceil(float64(x))) }

//export pjstd_abs
func pjstd_abs(x C.double) C.double { return C.double(math.Abs(float64(x))) }

//export pjstd_log
func pjstd_log(x C.double) C.double { return C.double(math.Log(float64(x))) }

//export pjstd_exp
func pjstd_exp(x C.double) C.double { return C.double(math.Exp(float64(x))) }

//export pjstd_pow
func pjstd_pow(x, y C.double) C.double { return C.double(math.Pow(float64(x), float64(y))) }

//export pjstd_hypot
func pjstd_hypot(x, y C.double) C.double { return C.double(math.Hypot(float64(x), float64(y))) }

// The worker limits each frame to 8 MiB, so size_t fits C.int here.
func str(p *C.char, n C.size_t) string { return C.GoStringN(p, C.int(n)) }

//export pjstd_byte_len
func pjstd_byte_len(p *C.char, n C.size_t) C.size_t { return C.size_t(len(str(p, n))) }

//export pjstd_compare
func pjstd_compare(a *C.char, n C.size_t, b *C.char, m C.size_t) C.int32_t {
    return C.int32_t(strings.Compare(str(a, n), str(b, m)))
}

//export pjstd_find
func pjstd_find(a *C.char, n C.size_t, b *C.char, m C.size_t) C.int64_t {
    return C.int64_t(strings.Index(str(a, n), str(b, m)))
}

//export pjstd_starts_with
func pjstd_starts_with(a *C.char, n C.size_t, b *C.char, m C.size_t) C.int32_t {
    if strings.HasPrefix(str(a, n), str(b, m)) { return 1 }
    return 0
}

//export pjstd_ends_with
func pjstd_ends_with(a *C.char, n C.size_t, b *C.char, m C.size_t) C.int32_t {
    if strings.HasSuffix(str(a, n), str(b, m)) { return 1 }
    return 0
}

func main() {}
