#include "payjar_native_bridge.h"
#include <string_view>

extern "C" PAYJAR_BRIDGE_EXPORT int32_t payjar_call_v1(
    const uint8_t *data, size_t len, payjar_reply_v1 reply, void *ctx) {
    const std::string_view request(reinterpret_cast<const char*>(data), len);
    const bool success = request == R"({"method": "answer", "args": []})";
    const std::string_view result = success ? "42" : "\"unknown method or arguments\"";
    reply(ctx, reinterpret_cast<const uint8_t*>(result.data()), result.size());
    return success ? 0 : 1;
}
