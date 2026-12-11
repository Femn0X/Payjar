/* Payjar native std ABI v1. Strings are UTF-8 bytes with explicit lengths.
 * All pointers are borrowed for the duration of a call; no retained memory.
 * Numeric functions use IEEE 754 double. String indices are byte offsets. */
#ifndef PAYJAR_STD_H
#define PAYJAR_STD_H
#include <stddef.h>
#include <stdint.h>
#if defined(_WIN32)
#define PJSTD_EXPORT __declspec(dllexport)
#else
#define PJSTD_EXPORT __attribute__((visibility("default")))
#endif
#ifdef __cplusplus
extern "C" {
#endif
PJSTD_EXPORT uint32_t pjstd_abi_version(void);
PJSTD_EXPORT double pjstd_sqrt(double x);
PJSTD_EXPORT double pjstd_sin(double x);
PJSTD_EXPORT double pjstd_cos(double x);
PJSTD_EXPORT double pjstd_tan(double x);
PJSTD_EXPORT double pjstd_floor(double x);
PJSTD_EXPORT double pjstd_ceil(double x);
PJSTD_EXPORT double pjstd_abs(double x);
PJSTD_EXPORT double pjstd_log(double x);
PJSTD_EXPORT double pjstd_exp(double x);
PJSTD_EXPORT double pjstd_pow(double x, double y);
PJSTD_EXPORT double pjstd_hypot(double x, double y);
PJSTD_EXPORT size_t pjstd_byte_len(const char *s, size_t n);
PJSTD_EXPORT int32_t pjstd_compare(const char *a, size_t n, const char *b, size_t m);
PJSTD_EXPORT int64_t pjstd_find(const char *a, size_t n, const char *b, size_t m);
PJSTD_EXPORT int32_t pjstd_starts_with(const char *a, size_t n, const char *b, size_t m);
PJSTD_EXPORT int32_t pjstd_ends_with(const char *a, size_t n, const char *b, size_t m);
#ifdef __cplusplus
}
#endif
#endif
