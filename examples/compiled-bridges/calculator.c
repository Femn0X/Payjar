#include "payjar_native_bridge.h"
#include <string.h>

/* Minimal zero-argument example. Use a JSON parser for general requests. */
PAYJAR_BRIDGE_EXPORT int32_t payjar_call_v1(
    const uint8_t *data, size_t len, payjar_reply_v1 reply, void *ctx) {
    const char request[] = "{\"method\": \"answer\", \"args\": []}";
    if (len == sizeof(request)-1 && memcmp(data, request, len) == 0) {
        const uint8_t result[] = "42";
        reply(ctx, result, sizeof(result)-1);
        return 0;
    }
    const uint8_t error[] = "\"unknown method or arguments\"";
    reply(ctx, error, sizeof(error)-1);
    return 1;
}
