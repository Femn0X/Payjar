#include <jni.h>
#include <stdint.h>
#include <limits.h>
#include "payjar.h"

static void fail(JNIEnv *env, const char *message) {
    if ((*env)->ExceptionCheck(env)) return;
    jclass type = (*env)->FindClass(env, "java/lang/IllegalStateException");
    if (type) (*env)->ThrowNew(env, type, message);
}

static jbyteArray copy(JNIEnv *env, pj_bytes bytes) {
    if (bytes.len > INT_MAX) {
        fail(env, "Payjar result exceeds JVM array size");
        return NULL;
    }
    jbyteArray array = (*env)->NewByteArray(env, (jsize)bytes.len);
    if (array && bytes.len)
        (*env)->SetByteArrayRegion(env, array, 0, (jsize)bytes.len, (const jbyte*)bytes.data);
    return array;
}

static void be32(uint8_t *out, int32_t value) {
    uint32_t n = (uint32_t)value;
    out[0] = (uint8_t)(n >> 24);
    out[1] = (uint8_t)(n >> 16);
    out[2] = (uint8_t)(n >> 8);
    out[3] = (uint8_t)n;
}

JNIEXPORT jobjectArray JNICALL Java_payjar_Payjar_execute(
    JNIEnv *env, jclass type, jbyteArray source, jboolean statements, jbyteArray workspace) {
    (void)type;
    if (!source || pj_abi_version() != 1) {
        fail(env, "invalid source or unsupported Payjar ABI");
        return NULL;
    }
    pj_engine *engine = pj_engine_new();
    if (!engine) {
        fail(env, "cannot allocate Payjar engine");
        return NULL;
    }
    jbyte *src = NULL, *files = NULL;
    pj_result *result = NULL;
    jobjectArray output = NULL;
    jsize source_len = (*env)->GetArrayLength(env, source);
    if (source_len) {
        src = (*env)->GetByteArrayElements(env, source, NULL);
        if (!src) goto cleanup;
    }
    if (workspace) {
        jsize files_len = (*env)->GetArrayLength(env, workspace);
        if (files_len) {
            files = (*env)->GetByteArrayElements(env, workspace, NULL);
            if (!files) goto cleanup;
        }
        result = pj_run_workspace(engine, (const uint8_t*)src, (size_t)source_len,
                                  (const uint8_t*)files, (size_t)files_len);
    } else {
        result = pj_run(engine, (const uint8_t*)src, (size_t)source_len, statements ? 1 : 0);
    }
    if (!result) {
        fail(env, "Payjar returned no result");
        goto cleanup;
    }
    uint8_t status[8];
    be32(status, pj_result_kind(result));
    be32(status + 4, pj_result_exit_code(result));
    pj_bytes values[] = {{status, sizeof(status)}, pj_result_stdout(result),
                         pj_result_stderr(result), pj_result_message(result)};
    jclass byte_array = (*env)->FindClass(env, "[B");
    if (!byte_array) goto cleanup;
    output = (*env)->NewObjectArray(env, 4, byte_array, NULL);
    if (!output) goto cleanup;
    for (jsize i = 0; i < 4; ++i) {
        jbyteArray value = copy(env, values[i]);
        if (!value || (*env)->ExceptionCheck(env)) { output = NULL; goto cleanup; }
        (*env)->SetObjectArrayElement(env, output, i, value);
        (*env)->DeleteLocalRef(env, value);
        if ((*env)->ExceptionCheck(env)) { output = NULL; goto cleanup; }
    }

cleanup:
    if (files) (*env)->ReleaseByteArrayElements(env, workspace, files, JNI_ABORT);
    if (src) (*env)->ReleaseByteArrayElements(env, source, src, JNI_ABORT);
    if (result) pj_result_free(result);
    pj_engine_free(engine);
    return output;
}
