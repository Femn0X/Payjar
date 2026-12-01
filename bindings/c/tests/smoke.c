#include "payjar.h"
#include <assert.h>
#include <stdio.h>
#include <string.h>

static int equals(pj_bytes bytes, const char *expected) {
    size_t len = strlen(expected);
    return bytes.len == len && (len == 0 || memcmp(bytes.data, expected, len) == 0);
}

static pj_result *run(pj_engine *engine, const char *source, int32_t kind, const char *expected) {
    pj_result *result = pj_run(engine, (const uint8_t *)source, strlen(source), 1);
    assert(result != NULL);
    assert(pj_result_kind(result) == kind);
    assert(equals(pj_result_stdout(result), expected));
    return result;
}

typedef struct { pj_engine *engine; int calls; } callback_context;

static int32_t host_callback(void *context, const uint8_t *request, size_t request_len, pj_bytes *response) {
    callback_context *state = context;
    ++state->calls;
    assert(pj_engine_reset(state->engine) == PJ_INVALID_ARGUMENT);
    assert(pj_engine_configure(state->engine, 0, NULL, 0) == PJ_INVALID_ARGUMENT);
    assert(pj_engine_set_step_limit(state->engine, 1, 0) == PJ_INVALID_ARGUMENT);
    pj_result *nested = pj_run(state->engine, NULL, 0, 1);
    assert(pj_result_kind(nested) == PJ_INVALID_ARGUMENT);
    pj_result_free(nested);
    pj_engine_free(state->engine); /* Must not free the live engine. */
    const char *expected = "{\"args\":[21],\"function\":\"double\",\"package\":\"Demo\"}";
    assert(request_len == strlen(expected) && memcmp(request, expected, request_len) == 0);
    static const uint8_t answer[] = "42";
    response->data = answer;
    response->len = sizeof(answer) - 1;
    return 0;
}

int main(void) {
    assert(pj_abi_version() == 1);
    assert(pj_version().len > 0);
    pj_engine *a = pj_engine_new(), *b = pj_engine_new();
    assert(a != NULL && b != NULL);
    pj_result_free(run(a, "let x:Int = 40;", PJ_OK, ""));
    pj_result_free(run(b, "let x:Int = 7;", PJ_OK, ""));
    pj_result *held = run(a, "x = x + 2; println(x);", PJ_OK, "42\n");
    pj_result_free(run(a, "println(1); sqrt(-1);", PJ_RUNTIME, "1\n"));
    assert(equals(pj_result_stdout(held), "42\n"));
    pj_result_free(held);
    pj_result_free(run(a, "#", PJ_LEX, ""));
    pj_result_free(run(a, "}", PJ_PARSE, ""));
    pj_result_free(run(a, "readFile(\"secret\");", PJ_UNSUPPORTED, ""));
    pj_result *exit_result = run(a, "exit(7);", PJ_EXIT_REQUESTED, "");
    assert(pj_result_exit_code(exit_result) == 7);
    pj_result_free(exit_result);
    pj_result_free(run(a, "try { throw \"boom\"; } except (e) { println(e); }", PJ_OK, "boom\n"));
    pj_result_free(run(a, "println(x);", PJ_OK, "42\n"));
    assert(pj_engine_configure(a, 0, (const uint8_t *)"hello\n", 6) == PJ_OK);
    pj_result_free(run(a, "println(readln(\"input: \"));", PJ_OK, "input: hello\n"));
    const uint8_t bad[] = {0xff};
    pj_result *invalid = pj_run(a, bad, sizeof(bad), 1);
    assert(pj_result_kind(invalid) == PJ_INVALID_ARGUMENT);
    pj_result_free(invalid);
    invalid = pj_run(a, NULL, 1, 1);
    assert(pj_result_kind(invalid) == PJ_INVALID_ARGUMENT);
    pj_result_free(invalid);
    invalid = pj_run(a, (const uint8_t *)"x", 1024 * 1024 + 1, 1);
    assert(pj_result_kind(invalid) == PJ_INVALID_ARGUMENT);
    pj_result_free(invalid);
    invalid = pj_run(NULL, NULL, 0, 0);
    assert(pj_result_kind(invalid) == PJ_INVALID_ARGUMENT);
    pj_result_free(invalid);
    assert(pj_engine_reset(a) == PJ_OK);
    pj_result_free(run(a, "let x:Int = 3; println(x);", PJ_OK, "3\n"));
    pj_result_free(run(b, "println(x);", PJ_OK, "7\n"));
    const char *entry = "main.pj";
    const char *files = "{\"main.pj\":\"import Demo; public class main(@self) { println(answer()); }\","
                        "\"Demo/init.pj\":\"package Demo; func answer() -> Int { return 73; }\"}";
    pj_result *workspace = pj_run_workspace(a, (const uint8_t *)entry, strlen(entry),
                                            (const uint8_t *)files, strlen(files));
    assert(workspace != NULL);
    assert(pj_result_kind(workspace) == PJ_OK);
    assert(equals(pj_result_stdout(workspace), "73\n"));
    pj_result_free(workspace);
    const char *bad_json = "[]";
    workspace = pj_run_workspace(a, (const uint8_t *)entry, strlen(entry),
                                 (const uint8_t *)bad_json, strlen(bad_json));
    assert(pj_result_kind(workspace) == PJ_INVALID_ARGUMENT);
    pj_result_free(workspace);
    callback_context state = { a, 0 };
    const char *allow = "{\"Demo\":[\"double\"]}";
    const char *host_code = "println(hostCall(\"Demo\", \"double\", [21]));";
    pj_result *host_result = pj_run_with_host(a, (const uint8_t *)host_code, strlen(host_code), 1,
                                             (const uint8_t *)allow, strlen(allow), host_callback, &state);
    assert(host_result != NULL && pj_result_kind(host_result) == PJ_OK);
    assert(state.calls == 1 && equals(pj_result_stdout(host_result), "42\n"));
    pj_result_free(host_result);
    pj_result_free(run(a, "println(42);", PJ_OK, "42\n"));
    pj_result_free(run(a, host_code, PJ_UNSUPPORTED, ""));
    assert(state.calls == 1);
    assert(pj_engine_set_step_limit(a, 1, 100) == PJ_OK);
    pj_result *limited = run(a, "println(7); while (1) {}", PJ_RUNTIME, "7\n");
    assert(pj_result_message(limited).len > 0);
    pj_result_free(limited);
    pj_result_free(run(a, "println(42);", PJ_OK, "42\n"));
    assert(pj_engine_set_step_limit(a, 0, 0) == PJ_OK);
    pj_engine_free(a);
    pj_engine_free(b);
    pj_engine_free(NULL);
    pj_result_free(NULL);
    puts("C ABI execution, state, ownership and errors passed");
    return 0;
}
