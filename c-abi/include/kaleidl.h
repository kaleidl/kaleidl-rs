/*
 * kaleidl C ABI — the MN 112 (LADL) labeling engine behind three C entry
 * points (kaleidl/kaleidl-rs#138).
 *
 * Link against the kaleidl-c cdylib (libkaleidl_c.so, libkaleidl_c.dylib,
 * kaleidl_c.dll) or the staticlib (libkaleidl_c.a, kaleidl_c.lib).
 *
 * All strings are NUL-terminated UTF-8. Every string returned by
 * kaleidl_call() is heap-allocated and owned by the caller: release it
 * with kaleidl_free() (kaleidl_free(NULL) is a no-op). The string
 * kaleidl_version() returns is static — never free it.
 *
 * The response envelope is
 *
 *   {"ok":true,"result":<value>}
 *   {"ok":false,"error":{"code":"KALEIDL_*","message":"..."}}
 *
 * with the codes KALEIDL_PARSE_ERROR, KALEIDL_RESOLUTION_ERROR,
 * KALEIDL_SEQUENCE_EXHAUSTED and KALEIDL_ERROR. The ops and their exact
 * request/response shapes are documented in c-abi/README.md.
 */
#ifndef KALEIDL_H
#define KALEIDL_H

#ifdef __cplusplus
extern "C" {
#endif

/* The ABI version (the crate version in c-abi/Cargo.toml). Static storage:
 * do not free. */
const char *kaleidl_version(void);

/*
 * Dispatches `op` with the JSON request `request_json`.
 *
 *   op            the op name: "label", "manifest", "verify", "lint",
 *                 "lint_document", "label_report", "validate", "compile",
 *                 "to_lml" or "sequences"
 *   request_json  a JSON object request (see c-abi/README.md)
 *
 * Returns a heap-allocated JSON response envelope to release with
 * kaleidl_free(), or NULL when op or request_json is NULL.
 */
char *kaleidl_call(const char *op, const char *request_json);

/*
 * Releases a string returned by kaleidl_call(). NULL is a no-op.
 * Never pass kaleidl_version()'s string.
 */
void kaleidl_free(char *ptr);

#ifdef __cplusplus
}
#endif

#endif /* KALEIDL_H */
