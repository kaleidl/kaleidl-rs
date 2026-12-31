/*
 * C smoke test for the kaleidl C ABI (kaleidl/kaleidl-rs#138).
 *
 * Compiled with cc against the staticlib and run in CI:
 *
 *   cc -I c-abi/include c-abi/tests/smoke.c \
 *      c-abi/target/release/libkaleidl_c.a -lpthread -ldl -lm \
 *      -o /tmp/kaleidl-smoke
 *   /tmp/kaleidl-smoke
 *
 * Exercises the version, a successful label, the error paths, and the
 * NULL-input / ownership contract.
 */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "kaleidl.h"

static const char *PROFILE =
    "LabelStyle \"SmokeStyle\" {\n"
    "  name = \"Smoke\"\n"
    "  labellers = [\"id:clause_labeller\"]\n"
    "  contexts = [DocumentContext]\n"
    "  templates = [ClauseTemplate]\n"
    "  sequences = [DecimalNumericSequence]\n"
    "}\n"
    "LabelContext \"DocumentContext\" {\n"
    "  name = \"document\"\n"
    "}\n"
    "LabelTemplate \"ClauseTemplate\" {\n"
    "  pattern = \"Clause %n\"\n"
    "}\n"
    "Labeller \"ClauseLabeller\" {\n"
    "  id = \"clause_labeller\"\n"
    "  context = ref:(DocumentContext)\n"
    "  type = \"clause\"\n"
    "  sequence = ref:(DecimalNumericSequence)\n"
    "  template = ref:(ClauseTemplate)\n"
    "}\n";

static const char *DOCUMENT =
    "{\"root\":{\"type\":\"document\",\"id\":\"doc\","
    "\"context\":\"DocumentContext\","
    "\"children\":[{\"type\":\"clause\",\"id\":\"c1\"}]}}";

static int failures = 0;

static void check(int condition, const char *name, const char *detail) {
    if (condition) {
        printf("ok - %s\n", name);
    } else {
        printf("not ok - %s%s%s\n", name, detail ? ": " : "",
               detail ? detail : "");
        failures += 1;
    }
}

/* JSON-escapes `text` into `out` (which must have room for 2x + 1). */
static void json_escape(const char *text, char *out, size_t out_size) {
    size_t j = 0;
    for (size_t i = 0; text[i] != '\0' && j + 6 < out_size; i++) {
        unsigned char c = (unsigned char)text[i];
        switch (c) {
        case '"':
            out[j++] = '\\';
            out[j++] = '"';
            break;
        case '\\':
            out[j++] = '\\';
            out[j++] = '\\';
            break;
        case '\n':
            out[j++] = '\\';
            out[j++] = 'n';
            break;
        case '\r':
            out[j++] = '\\';
            out[j++] = 'r';
            break;
        case '\t':
            out[j++] = '\\';
            out[j++] = 't';
            break;
        default:
            out[j++] = (char)c;
            break;
        }
    }
    out[j] = '\0';
}

int main(void) {
    const char *version = kaleidl_version();
    check(version != NULL && version[0] != '\0', "version is a non-empty string",
          version);

    char escaped_profile[2048];
    char request[4096];
    json_escape(PROFILE, escaped_profile, sizeof escaped_profile);
    snprintf(request, sizeof request, "{\"profile\":\"%s\",\"document\":%s}",
             escaped_profile, DOCUMENT);

    /* A successful label. */
    char *response = kaleidl_call("label", request);
    check(response != NULL, "label returns a response", NULL);
    if (response != NULL) {
        check(strstr(response, "\"ok\":true") != NULL,
              "label envelope is ok", response);
        check(strstr(response, "\"c1\"") != NULL,
              "label response names the element", response);
        check(strstr(response, "\"assignment\":\"Clause 1\"") != NULL,
              "label response carries the assignment", response);
        check(strstr(response, "\"reference\":\"Clause 1\"") != NULL,
              "label response carries the reference", response);
        check(strstr(response, "\"anchors\":{}") != NULL,
              "label response carries the anchors member", response);
        kaleidl_free(response);
    }

    /* label_report: the labels, anchors and per-element errors. */
    char *report = kaleidl_call("label_report", request);
    check(report != NULL && strstr(report, "\"ok\":true") != NULL,
          "label_report succeeds", report);
    if (report != NULL) {
        check(strstr(report, "\"assignment\":\"Clause 1\"") != NULL,
              "label_report carries the label", report);
        check(strstr(report, "\"anchors\":{}") != NULL,
              "label_report carries the anchors member", report);
        check(strstr(report, "\"errors\":[]") != NULL,
              "clean label_report has no errors", report);
        kaleidl_free(report);
    }

    /* lint_document checks the tree alone, no profile. */
    char lint_request[4096];
    snprintf(lint_request, sizeof lint_request, "{\"document\":%s}", DOCUMENT);
    char *lint = kaleidl_call("lint_document", lint_request);
    check(lint != NULL && strstr(lint, "\"ok\":true") != NULL &&
              strstr(lint, "\"findings\":[]") != NULL,
          "lint_document reports the clean document", lint);
    kaleidl_free(lint);

    /* The error path: an unknown op is a KALEIDL_ERROR envelope. */
    char *error = kaleidl_call("no_such_op", "{}");
    check(error != NULL, "unknown op returns a response", NULL);
    if (error != NULL) {
        check(strstr(error, "\"ok\":false") != NULL,
              "unknown op envelope is not ok", error);
        check(strstr(error, "\"code\":\"KALEIDL_ERROR\"") != NULL,
              "unknown op reports KALEIDL_ERROR", error);
        kaleidl_free(error);
    }

    /* A malformed profile is a KALEIDL_PARSE_ERROR envelope. */
    char *parse = kaleidl_call("validate", "{\"profile\":\"not a profile\"}");
    check(parse != NULL, "invalid profile returns a response", NULL);
    if (parse != NULL) {
        check(strstr(parse, "\"ok\":false") != NULL,
              "invalid profile envelope is not ok", parse);
        check(strstr(parse, "\"code\":\"KALEIDL_PARSE_ERROR\"") != NULL,
              "invalid profile reports KALEIDL_PARSE_ERROR", parse);
        kaleidl_free(parse);
    }

    /* NULL input is a NULL response; freeing NULL is a no-op. */
    check(kaleidl_call(NULL, "{}") == NULL, "NULL op returns NULL", NULL);
    check(kaleidl_call("label", NULL) == NULL, "NULL request returns NULL", NULL);
    kaleidl_free(NULL);

    /* The sequences op needs no profile. */
    char *sequences = kaleidl_call("sequences", "{}");
    check(sequences != NULL && strstr(sequences, "\"ok\":true") != NULL &&
              strstr(sequences, "DecimalNumericSequence") != NULL,
          "sequences lists the built-in sequences", sequences);
    kaleidl_free(sequences);

    if (failures == 0) {
        printf("all C ABI smoke checks passed\n");
        return 0;
    }
    printf("%d C ABI smoke check(s) failed\n", failures);
    return 1;
}
