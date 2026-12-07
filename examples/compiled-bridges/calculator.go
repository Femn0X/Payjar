package main

/*
#include <stdint.h>
#include <stddef.h>
typedef void (*payjar_reply_v1)(void*, const uint8_t*, size_t);
static inline void deliver(payjar_reply_v1 reply, void *ctx, const uint8_t *data, size_t n) {
    reply(ctx, data, n);
}
*/
import "C"

import (
    "encoding/json"
    "math"
    "os"
    "os/exec"
    "strings"
    "unsafe"
)

type request struct {
    Method string            `json:"method"`
    Args   []json.RawMessage `json:"args"`
}

//export payjar_call_v1
func payjar_call_v1(data *C.uint8_t, size C.size_t, reply C.payjar_reply_v1, ctx unsafe.Pointer) (status C.int32_t) {
    send := func(value any, code C.int32_t) C.int32_t {
        payload, err := json.Marshal(value)
        if err != nil {
            payload = []byte("\"JSON encoding failed\"")
            code = 1
        }
        C.deliver(reply, ctx, (*C.uint8_t)(unsafe.Pointer(&payload[0])), C.size_t(len(payload)))
        return code
    }
    defer func() {
        if recover() != nil {
            status = send("Go bridge panic", 1)
        }
    }()
    if size == 0 || size > 8*1024*1024 || data == nil {
        return send("invalid request size", 1)
    }
    var q request
    if err := json.Unmarshal(C.GoBytes(unsafe.Pointer(data), C.int(size)), &q); err != nil {
        return send(err.Error(), 1)
    }
    switch q.Method {
    case "answer":
        if len(q.Args) == 0 {
            return send(42, 0)
        }
    case "payjarAnswer":
        if len(q.Args) == 0 {
            executable := os.Getenv("PAYJAR_EXECUTABLE")
            if executable == "" {
                return send("PAYJAR_EXECUTABLE is not configured", 1)
            }
            cmd := exec.Command(executable, "run", "--bin", "helper")
            cmd.Stderr = os.Stderr
            output, err := cmd.Output()
            if err != nil {
                return send(err.Error(), 1)
            }
            return send(strings.TrimSpace(string(output)), 0)
        }
    case "add":
        if len(q.Args) == 2 {
            var a, b int64
            if string(q.Args[0]) == "null" || string(q.Args[1]) == "null" ||
                json.Unmarshal(q.Args[0], &a) != nil || json.Unmarshal(q.Args[1], &b) != nil {
                return send("add expects two integers", 1)
            }
            if (b > 0 && a > math.MaxInt64-b) || (b < 0 && a < math.MinInt64-b) {
                return send("integer overflow", 1)
            }
            return send(a+b, 0)
        }
    }
    return send("unknown method or arguments", 1)
}

func main() {}
