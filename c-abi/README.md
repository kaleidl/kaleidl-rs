# kaleidl C ABI (`kaleidl-c`)

A stable C ABI for the kaleidl core (kaleidl/kaleidl-rs#138): JSON in,
JSON out behind three C entry points, so non-Rust ecosystems — Java
FFM, Go cgo, .NET P/Invoke, PHP FFI — call the same MN 112 labeling
engine as the native runtimes.

The crate is standalone (`c-abi/Cargo.toml`, package `kaleidl-c`,
`crate-type = ["cdylib", "staticlib", "rlib"]`) and depends on the
`kaleidl` core crate plus `serde_json` only. Its version moves in
lockstep with the core at release time (the core's
`tests/version_lockstep.rs` fails if the manifests drift). Prebuilt
libraries and the header for each release platform are attached to the
GitHub Releases; Rust drops the cdylib crate type on musl targets, so
the musl archives carry the staticlib only.

## Build

```sh
cargo build --manifest-path c-abi/Cargo.toml --release
```

Artifacts under `c-abi/target/release/`:

| Platform | cdylib | staticlib |
| --- | --- | --- |
| Linux | `libkaleidl_c.so` | `libkaleidl_c.a` |
| macOS | `libkaleidl_c.dylib` | `libkaleidl_c.a` |
| Windows (MSVC) | `kaleidl_c.dll` | `kaleidl_c.lib` |

The public header is [`include/kaleidl.h`](include/kaleidl.h).

Static link (Linux — add the system libraries Rust's std requires):

```sh
cc -I c-abi/include app.c c-abi/target/release/libkaleidl_c.a \
   -lpthread -ldl -lm -o app
```

macOS:

```sh
cc -I c-abi/include app.c c-abi/target/release/libkaleidl_c.a -o app
```

The C smoke test (version, label, label_report, lint_document, error
paths, ownership):

```sh
cc -I c-abi/include c-abi/tests/smoke.c \
   c-abi/target/release/libkaleidl_c.a -lpthread -ldl -lm -o /tmp/kaleidl-smoke
/tmp/kaleidl-smoke
```

Rust tests covering every op and the error envelope:

```sh
cargo test --manifest-path c-abi/Cargo.toml
```

## C API

```c
const char *kaleidl_version(void);
char *kaleidl_call(const char *op, const char *request_json);
void kaleidl_free(char *ptr);
```

- `kaleidl_version()` returns the ABI version (the crate version) as a
  **static** NUL-terminated string. Never free it.
- `kaleidl_call(op, request_json)` takes two NUL-terminated UTF-8
  strings and returns a **heap-allocated**, NUL-terminated UTF-8 JSON
  response envelope. The caller owns it and releases it with
  `kaleidl_free`. Returns `NULL` when `op` or `request_json` is `NULL`.
- `kaleidl_free(ptr)` releases a string returned by `kaleidl_call`.
  `kaleidl_free(NULL)` is a no-op. Never pass the `kaleidl_version()`
  string.

Calls are independent and carry no shared state beyond the core's
read-only built-ins, so they may run concurrently. A panic in the
engine is caught before the boundary and reported as a `KALEIDL_ERROR`
envelope; it never unwinds into C.

## Response envelope

Every response is a JSON object:

```json
{"ok":true,"result":<value>}
```

```json
{"ok":false,"error":{"code":"KALEIDL_PARSE_ERROR","message":"..."}}
```

The error codes are the core's diagnostics mapping:

| Code | Meaning |
| --- | --- |
| `KALEIDL_PARSE_ERROR` | A profile, request or document could not be parsed (malformed JSON, invalid LML/YAML syntax, wrong or missing schema, a document element without a `type`, …). |
| `KALEIDL_RESOLUTION_ERROR` | A profile references a declaration that does not exist (loaders' unresolved references, a labeller's undefined context or sequence, a catalog message referencing an unknown message, a `%target` naming no labeled element, …). |
| `KALEIDL_SEQUENCE_EXHAUSTED` | A sequence cannot produce the requested position (e.g. a `CharacterSequence` with `expansion_rule: "none"` past its end). |
| `KALEIDL_ERROR` | Everything else: an unknown op, a missing or wrong-typed request field, an unknown profile `format`, or a core failure not classified above. |

`verify` mismatches are **not** errors: a label that differs is a
successful response (`"ok":true`, `"conformant":false`). Input problems
(a malformed request, a missing `expected`, an unparseable profile) are
error envelopes.

## Request fields

Every op except `sequences` and `lint_document` reads these common
fields from the request JSON object. An empty (or whitespace-only)
request string is treated as `{}`.

| Field | Type | Meaning |
| --- | --- | --- |
| `profile` | string | The profile source text. Required by every op except `sequences` and `lint_document`. |
| `format` | string | How `profile` is realized: `"lml"` (default), `"yaml"`, or `"compiled"` (the cache form `compile` returns). |
| `document` | object or JSON string | The content tree: `{"root": <element>}` or a bare `<element>`. An element is a JSON object with a `type`, optional `id`, `context`, `definition`, `number`, `target` and `children` (recursively the same shape). Required by `label`, `manifest`, `verify`, `lint_document` and `label_report`. |
| `labels` | object | Optional host label catalog: message id → Fluent pattern, with the reserved `_locale` entry selecting the CLDR plural locale (the CLI's `--catalog`). Used by `label`, `manifest`, `verify` and `label_report`. |
| `expected` | object or JSON string | Required by `verify` (see below). |

`document` and `expected` may be given inline as a JSON object or as a
JSON string that parses to one.

## Ops

| Op | Request fields | Result |
| --- | --- | --- |
| `label` | `profile`, `format?`, `document`, `labels?` | `{"labels": {id: record}, "anchors": {id: anchor}}` |
| `manifest` | `profile`, `format?`, `document`, `labels?` | `{id: record}` (the label manifest object) |
| `verify` | `profile`, `format?`, `document`, `labels?`, `expected` | `{"conformant": bool, "mismatches": [...]}` |
| `lint` | `profile`, `format?` | `{"findings": [...]}` (profile lint) |
| `lint_document` | `document` | `{"findings": [...]}` (document lint) |
| `label_report` | `profile`, `format?`, `document`, `labels?` | `{"labels": {...}, "anchors": {...}, "errors": [...]}` |
| `validate` | `profile`, `format?` | `{"valid": true, "instances": N}` |
| `compile` | `profile`, `format?` | `{"compiled": "..."}` |
| `to_lml` | `profile`, `format?` | `{"lml": "..."}` |
| `sequences` | none | `{"builtins": [...]}` |

Each op's exact response shape is documented below.

### `label`

Request: `profile`, optional `format`, `document`, optional `labels`.

Response `result`:

```json
{
  "labels": {
    "scope": {
      "assignment": "1",
      "reference": "Clause 1",
      "hierarchical": "1",
      "sequence_value": "1",
      "position": 1,
      "labeller_id": "clause_labeller",
      "anchor": null
    }
  },
  "anchors": {}
}
```

`labels` is keyed by element id in document order (an id keeps its
first position and takes its last label); each entry is the full
provenance record — `assignment` (the CLI's `label --format json`
assignment), `reference`, `hierarchical`, `sequence_value`, `position`,
`labeller_id` and `anchor` (the label manifest record; the optional
members are `null` when absent). `anchors` maps each element id that
carries an anchor to its document-unique anchor string
(kaleidl/kaleidl-rs#136), in document order; it is `{}` when no
labeller declares an `anchor` pattern.

### `manifest`

Request: `profile`, optional `format`, `document`, optional `labels`.

Response `result` is the label manifest object — every labeled
element's full record keyed by element id in document order:

```json
{
  "scope": {
    "assignment": "1",
    "reference": "Clause 1",
    "hierarchical": "1",
    "sequence_value": "1",
    "position": 1,
    "labeller_id": "clause_labeller",
    "anchor": null
  }
}
```

Each record is the label manifest record the CLI's `manifest` JSON
output carries (kaleidl/kaleidl-rs#136 adds `anchor`, null when the
labeller declares no anchor).

### `verify`

Request: `profile`, optional `format`, `document`, optional `labels`,
`expected`.

`expected` is a JSON object mapping element id to an expected label:

- a **string** pins the `assignment` form only (`{"c1": "Clause 1"}`), or
- an **object** with `assignment` and/or `reference` checks whichever
  fields it carries (`{"c1": {"assignment": "Clause 1", "reference": "Clause 1"}}`).

Semantics:

- For each element the engine labels, in document order: when `expected`
  names it, the fields the entry carries are compared; when `expected`
  does not name it, both `assignment` and `reference` are compared
  against absent (`null`).
- For each `expected` id the engine does not label (including ids that
  are not in the document), the fields the entry carries are compared
  against `null`.

Response `result`:

```json
{
  "conformant": false,
  "mismatches": [
    {
      "element": "scope",
      "field": "assignment",
      "expected": "9",
      "actual": "1"
    }
  ]
}
```

Each mismatch names the `element`, the `field` (`"assignment"` or
`"reference"`), the `expected` value (`null` when absent) and the
`actual` value (`null` when the element is not labeled). `conformant` is
`true` exactly when `mismatches` is empty.

### `lint`

Request: `profile`, optional `format`.

Response `result` (profile lint — the CLI's `lint --format json`
findings array):

```json
{
  "findings": [
    {
      "code": "labeller_without_template",
      "severity": "error",
      "instance": "dead_labeller",
      "message": "labeller \"dead_labeller\" has no label template — ..."
    }
  ]
}
```

Findings are ordered most severe first, then by instance and code.
`instance` is `null` when the finding names none. The check codes are
`unreachable_instance`, `context_without_labeller`,
`labeller_without_template` (the only `error`),
`duplicate_labeller_id` and `sequence_shadows_builtin`.

### `lint_document`

Request: `document` (no profile, no `format`).

The content tree checked without a profile — the CLI's `lint-document
--format json` (kaleidl/kaleidl-rs#136).

Response `result`:

```json
{
  "findings": [
    {
      "code": "duplicate_element_id",
      "severity": "error",
      "element": "x",
      "message": "Element id 'x' is used by more than one element."
    }
  ]
}
```

Findings are in depth-first pre-order of the tree, and per element in the
fixed order `missing_element_id` (warning), `duplicate_element_id`
(error), `self_target` (error), `dangling_target` (error). `element` is
`null` when the finding names none (a missing element id). A clean tree
returns `{"findings": []}`.

### `label_report`

Request: `profile`, optional `format`, `document`, optional `labels`.

Error-tolerant labeling (the core's `Engine::label_report`,
kaleidl/kaleidl-rs#136): every element that can be labeled is, and each
element that cannot is reported in `errors` instead of failing the run.

Response `result`:

```json
{
  "labels": {
    "c1": {
      "assignment": "1",
      "reference": "1",
      "hierarchical": "1",
      "sequence_value": "1",
      "position": 1,
      "labeller_id": "clause_labeller",
      "anchor": null
    }
  },
  "anchors": {},
  "errors": [
    {
      "element": "b1",
      "code": "KALEIDL_ERROR",
      "message": "unknown label context condition type: \"element_count_gte\""
    }
  ]
}
```

`labels` and `anchors` have the `label` op's shape (full manifest records
including `anchor`, and anchors keyed by element id, in document order);
elements that failed are omitted from both. `errors` is in document/plan
order; each entry is `{element, code, message}` with the core's
`KALEIDL_*` code — `element` is the failing element's id, or `null` for a
planning failure (e.g. a sequence exhausted while planning, which leaves
`labels` and `anchors` empty). With no errors the response equals the
`label` op's `{labels, anchors}`.

Profile loading, request-shape, document-parsing and engine-construction
failures (e.g. a labeller with no context) are error envelopes, as for
`label`.

### `validate`

Request: `profile`, optional `format`.

Response `result` when the profile loads:

```json
{"valid": true, "instances": 128}
```

A profile that does not load is an error envelope with the loader's
code (`KALEIDL_PARSE_ERROR` or `KALEIDL_RESOLUTION_ERROR`) — the JSON
form of the CLI's `validate` failure.

### `compile`

Request: `profile`, optional `format`.

Response `result`:

```json
{"compiled": "{\"schema\":\"kaleidl-profile-compiled/1\",\"instances\":[...]}"}
```

`compiled` is the cache-form JSON string; pass it back as `profile`
with `"format": "compiled"` to skip the grammar.

### `to_lml`

Request: `profile`, optional `format`.

Response `result`:

```json
{"lml": "LabelStyle \"ISOIECLabelStyle\" {\n  ...\n}\n"}
```

The canonical LML realization of the profile.

### `sequences`

Request: `{}`.

Response `result`:

```json
{
  "builtins": [
    "DecimalNumericSequence",
    "ArabicNumericSequence",
    "..."
  ]
}
```

The built-in MN 112 default sequence instance names
(`kaleidl::builtin_sequence_names()`), in the declaration order of
`builtins.json`.

## Anchors

The anchor surface of kaleidl/kaleidl-rs#136 is carried through: `label`
and `label_report` return `"anchors"` keyed by element id (the
document-unique anchor string, `{}` when no labeller declares an `anchor`
pattern), and every manifest record in `labels` / `manifest` carries
`"anchor"` (null when absent).

## Example

```c
#include <stdio.h>
#include "kaleidl.h"

int main(void) {
    const char *request =
        "{\"profile\":\"LabelStyle \\\"S\\\" {\\n"
        "  name = \\\"S\\\"\\n"
        "  labellers = [\\\"id:clause_labeller\\\"]\\n"
        "  contexts = [Ctx]\\n"
        "  templates = [T]\\n"
        "  sequences = [DecimalNumericSequence]\\n"
        "}\\n"
        "LabelContext \\\"Ctx\\\" { name = \\\"document\\\" }\\n"
        "LabelTemplate \\\"T\\\" { pattern = \\\"Clause %n\\\" }\\n"
        "Labeller \\\"L\\\" {\\n"
        "  id = \\\"clause_labeller\\\"\\n"
        "  context = ref:(Ctx)\\n"
        "  type = \\\"clause\\\"\\n"
        "  sequence = ref:(DecimalNumericSequence)\\n"
        "  template = ref:(T)\\n"
        "}\\n\","
        "\"document\":{\"root\":{\"type\":\"document\",\"id\":\"doc\","
        "\"context\":\"Ctx\","
        "\"children\":[{\"type\":\"clause\",\"id\":\"c1\"}]}}}";
    char *response = kaleidl_call("label", request);
    if (response == NULL) {
        return 1;
    }
    printf("%s\n", response);
    kaleidl_free(response);
    return 0;
}
```
