#ifndef PAYJAR_H
#define PAYJAR_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* ABI version 1. Engine handles are thread-affine: create, use and free on
 * one thread, with no overlapping calls. Each returned result is owned by
 * the caller and independent of the engine. Free exactly once with the
 * corresponding library function. Do not pass stale or arbitrary pointers.
 * Engine operations reject active or unregistered engines; free on an active
 * engine is ignored. This is not validation of arbitrary foreign memory.
 * UTF-8 views use byte lengths, are not NUL terminated, and must not be freed.
 * Result views remain valid until pj_result_free; version view is static.
 * NULL with zero input length disables input; non-NULL with zero length is EOF.
 * Nonempty input buffers must be readable for their entire length during calls.
 */
typedef struct pj_engine pj_engine;
typedef struct pj_result pj_result;
typedef struct { const uint8_t *data; size_t len; } pj_bytes;

enum pj_status {
    PJ_OK = 0, PJ_LEX = 1, PJ_PARSE = 2, PJ_RUNTIME = 3,
    PJ_UNSUPPORTED = 4, PJ_EXIT_REQUESTED = 5, PJ_IO = 6,
    PJ_INTERNAL = 7, PJ_INVALID_ARGUMENT = 8
};

uint32_t pj_abi_version(void);
pj_bytes pj_version(void);
pj_engine *pj_engine_new(void);
void pj_engine_free(pj_engine *engine);
int32_t pj_engine_reset(pj_engine *engine);
/* Set a per-run cooperative step budget; enabled=0 disables it. */
int32_t pj_engine_set_step_limit(pj_engine *engine, uint8_t enabled, uint64_t steps);
int32_t pj_engine_configure(pj_engine *engine, uint8_t debug,
                            const uint8_t *input, size_t len);
pj_result *pj_run(pj_engine *engine, const uint8_t *source, size_t len,
                  uint8_t statements);
/* Additive ABI v1 extension: UTF-8 JSON object mapping paths to source strings. */
pj_result *pj_run_workspace(pj_engine *engine, const uint8_t *entry, size_t entry_len,
                            const uint8_t *files_json, size_t files_len);
/* Synchronous, per-run host capabilities. The callback receives JSON containing
 * package, function, args; return 0 and a UTF-8 JSON result, or nonzero and
 * UTF-8 error text. Response memory stays readable until next callback or
 * return from pj_run_with_host. Never reenter or free the active engine.
 * allowed_json is a JSON object mapping packages to arrays of function names.
 */
typedef int32_t (*pj_host_callback)(void *context, const uint8_t *request,
                                    size_t request_len, pj_bytes *response);
pj_result *pj_run_with_host(pj_engine *engine, const uint8_t *source, size_t source_len,
                            uint8_t statements, const uint8_t *allowed_json, size_t allowed_len,
                            pj_host_callback callback, void *context);
int32_t pj_result_kind(const pj_result *result);
int32_t pj_result_exit_code(const pj_result *result);
pj_bytes pj_result_stdout(const pj_result *result);
pj_bytes pj_result_stderr(const pj_result *result);
pj_bytes pj_result_message(const pj_result *result);
void pj_result_free(pj_result *result);

#ifdef __cplusplus
}
#endif
#endif
