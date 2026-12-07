/* Payjar foreign native bridge ABI v1. This is the module interface;
 * payjar.h is the inverse host SDK interface.
 * Both buffers are UTF-8 JSON. Reply synchronously exactly once; the host
 * copies the bytes before return. Never retain pointers or unwind across ABI.
 */
#ifndef PAYJAR_NATIVE_BRIDGE_H
#define PAYJAR_NATIVE_BRIDGE_H
#include <stddef.h>
#include <stdint.h>
#if defined(_WIN32)
#define PAYJAR_BRIDGE_EXPORT __declspec(dllexport)
#elif defined(__GNUC__)
#define PAYJAR_BRIDGE_EXPORT __attribute__((visibility("default")))
#else
#define PAYJAR_BRIDGE_EXPORT
#endif
#ifdef __cplusplus
extern "C" {
#endif
typedef void (*payjar_reply_v1)(void *ctx, const uint8_t *data, size_t len);
PAYJAR_BRIDGE_EXPORT int32_t payjar_call_v1(
    const uint8_t *data, size_t len, payjar_reply_v1 reply, void *ctx);
#ifdef __cplusplus
}
#endif
#endif
