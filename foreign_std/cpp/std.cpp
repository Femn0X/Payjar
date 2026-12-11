#include "../payjar_std.h"
#include <cmath>
#include <string_view>

uint32_t pjstd_abi_version() { return 1; }
double pjstd_sqrt(double x) { return std::sqrt(x); }
double pjstd_sin(double x) { return std::sin(x); }
double pjstd_cos(double x) { return std::cos(x); }
double pjstd_tan(double x) { return std::tan(x); }
double pjstd_floor(double x) { return std::floor(x); }
double pjstd_ceil(double x) { return std::ceil(x); }
double pjstd_abs(double x) { return std::fabs(x); }
double pjstd_log(double x) { return std::log(x); }
double pjstd_exp(double x) { return std::exp(x); }
double pjstd_pow(double x, double y) { return std::pow(x, y); }
double pjstd_hypot(double x, double y) { return std::hypot(x, y); }
size_t pjstd_byte_len(const char *s, size_t n) { return std::string_view(s, n).size(); }
int32_t pjstd_compare(const char *a, size_t n, const char *b, size_t m) {
    int result = std::string_view(a, n).compare(std::string_view(b, m));
    return (result > 0) - (result < 0);
}
int64_t pjstd_find(const char *a, size_t n, const char *b, size_t m) {
    auto i = std::string_view(a, n).find(std::string_view(b, m));
    return i == std::string_view::npos ? -1 : static_cast<int64_t>(i);
}
int32_t pjstd_starts_with(const char *a, size_t n, const char *b, size_t m) {
    return n >= m && std::string_view(a, m) == std::string_view(b, m);
}
int32_t pjstd_ends_with(const char *a, size_t n, const char *b, size_t m) {
    return n >= m && std::string_view(a + n - m, m) == std::string_view(b, m);
}
