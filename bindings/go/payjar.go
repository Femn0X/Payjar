// Package payjar embeds the restricted Payjar interpreter through C ABI v1.
// Calls are independent and do not share engines or guest state.
package payjar

/*
#cgo CFLAGS: -I${SRCDIR}/../c/include
#cgo LDFLAGS: -lpayjar_c
#include "payjar.h"
#include <stdlib.h>
*/
import "C"

import (
    "fmt"
    "runtime"
    "unsafe"
)

// Result contains copied output and diagnostics from an execution.
type Result struct {
    Kind int
    ExitCode int
    Stdout string
    Stderr string
    Message string
}

func (r Result) OK() bool { return r.Kind == 0 }

func copyBytes(b C.pj_bytes) string {
    if b.len == 0 { return "" }
    return string(unsafe.Slice((*byte)(unsafe.Pointer(b.data)), int(b.len)))
}

func execute(source string, statements bool, workspace *string) (Result, error) {
    // All operations on the engine, including free, occur on one OS thread.
    runtime.LockOSThread()
    defer runtime.UnlockOSThread()
    if C.pj_abi_version() != 1 { return Result{}, fmt.Errorf("unsupported Payjar ABI") }
    engine := C.pj_engine_new()
    if engine == nil { return Result{}, fmt.Errorf("cannot allocate Payjar engine") }
    defer C.pj_engine_free(engine)
    input := C.CBytes([]byte(source))
    defer C.free(input)
    var result *C.pj_result
    if workspace != nil {
        data := C.CBytes([]byte(*workspace))
        defer C.free(data)
        result = C.pj_run_workspace(engine, (*C.uint8_t)(input), C.size_t(len(source)),
            (*C.uint8_t)(data), C.size_t(len(*workspace)))
    } else {
        var mode C.uint8_t
        if statements { mode = 1 }
        result = C.pj_run(engine, (*C.uint8_t)(input), C.size_t(len(source)), mode)
    }
    if result == nil { return Result{}, fmt.Errorf("Payjar returned no result") }
    defer C.pj_result_free(result)
    return Result{
        Kind: int(C.pj_result_kind(result)),
        ExitCode: int(C.pj_result_exit_code(result)),
        Stdout: copyBytes(C.pj_result_stdout(result)),
        Stderr: copyBytes(C.pj_result_stderr(result)),
        Message: copyBytes(C.pj_result_message(result)),
    }, nil
}

// Run executes a full Payjar program in a fresh restricted engine.
func Run(source string) (Result, error) { return execute(source, false, nil) }

// RunStatements executes a statement fragment in a fresh restricted engine.
func RunStatements(source string) (Result, error) { return execute(source, true, nil) }

// RunWorkspace executes an entry in an in-memory JSON map of file paths to source.
func RunWorkspace(entry, filesJSON string) (Result, error) {
    return execute(entry, false, &filesJSON)
}
