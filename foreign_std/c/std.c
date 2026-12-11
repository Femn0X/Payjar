#include "../payjar_std.h"
#include <math.h>
#include <string.h>

uint32_t pjstd_abi_version(void) { return 1; }
double pjstd_sqrt(double x) { return sqrt(x); }
double pjstd_sin(double x) { return sin(x); }
double pjstd_cos(double x) { return cos(x); }
double pjstd_tan(double x) { return tan(x); }
double pjstd_floor(double x) { return floor(x); }
double pjstd_ceil(double x) { return ceil(x); }
double pjstd_abs(double x) { return fabs(x); }
double pjstd_log(double x) { return log(x); }
double pjstd_exp(double x) { return exp(x); }
double pjstd_pow(double x, double y) { return pow(x, y); }
double pjstd_hypot(double x, double y) { return hypot(x, y); }
size_t pjstd_byte_len(const char *s, size_t n) { (void)s; return n; }
int32_t pjstd_compare(const char *a, size_t n, const char *b, size_t m) {
    size_t common = n < m ? n : m;
    int result = memcmp(a, b, common);
    return result ? (result > 0 ? 1 : -1) : (n > m) - (n < m);
}
int64_t pjstd_find(const char *a, size_t n, const char *b, size_t m) {
    if (!m) return 0;
    if (m > n) return -1;
    for (size_t i = 0; i <= n - m; ++i)
        if (a[i] == b[0] && memcmp(a + i, b, m) == 0) return (int64_t)i;
    return -1;
}
int32_t pjstd_starts_with(const char *a, size_t n, const char *b, size_t m) {
    return n >= m && memcmp(a, b, m) == 0;
}
int32_t pjstd_ends_with(const char *a, size_t n, const char *b, size_t m) {
    return n >= m && memcmp(a + n - m, b, m) == 0;
}
