# kaleidl Java binding (FFM)

Zero-dependency Java binding for the kaleidl C ABI (kaleidl/kaleidl-rs#138),
using the Foreign Function &amp; Memory API (`java.lang.foreign`), final in
JDK 22. No third-party libraries are required.

## Build the native library and run the smoke test

From the repository root:

```sh
cargo build --manifest-path c-abi/Cargo.toml
mkdir -p /tmp/kaleidl-java
javac --release 22 -d /tmp/kaleidl-java \
    bindings/java/src/org/kaleidl/Kaleidl.java \
    bindings/java/test/KaleidlTest.java
java --enable-native-access=ALL-UNNAMED -cp /tmp/kaleidl-java KaleidlTest
```

The binding locates the native library through the `KALEIDL_C_LIB` environment
variable (a path to the cdylib), or — when unset — `libkaleidl_c.so` /
`libkaleidl_c.dylib` / `kaleidl_c.dll` under `c-abi/target/release` or
`c-abi/target/debug` (relative to the working directory, or to
`bindings/java`):

```sh
KALEIDL_C_LIB=/path/to/libkaleidl_c.so java --enable-native-access=ALL-UNNAMED \
    -cp /tmp/kaleidl-java KaleidlTest
```

## API

`org.kaleidl.Kaleidl` (in `src/org/kaleidl/Kaleidl.java`):

| Method | Op | Request |
| --- | --- | --- |
| `version()` | — | returns the ABI version string |
| `call(op, requestJson)` | any | the generic dispatcher; returns the response envelope JSON (or `null` for a `null` argument) |
| `label(profile, document[, labelsJson])` | `label` | LML profile source, document JSON, optional host label catalog JSON |
| `manifest(profile, document[, labelsJson])` | `manifest` | LML profile source, document JSON, optional label catalog JSON |
| `verify(profile, document, expectedJson[, labelsJson])` | `verify` | LML profile source, document JSON, expected labels JSON object/string, optional label catalog JSON |
| `lint(profile)` | `lint` | LML profile source |
| `lintDocument(document)` | `lint_document` | document JSON (no profile) |
| `labelReport(profile, document[, labelsJson])` | `label_report` | LML profile source, document JSON, optional label catalog JSON |
| `validate(profile)` | `validate` | LML profile source |
| `compile(profile)` | `compile` | LML profile source |
| `toLml(profile)` | `to_lml` | LML profile source |
| `sequences()` | `sequences` | the built-in sequence names |

Every method returns the JSON response envelope **as a string**; parse it with
your JSON library of choice. The convenience methods assume an LML profile
(`format` defaults to `"lml"`); for YAML or compiled profiles build the request
yourself and call `Kaleidl.call("label", requestJson)` with
`"format": "yaml"` / `"format": "compiled"`. A `document` (or `labelsJson` /
`expectedJson`) argument that starts with `{` or `[` is embedded as JSON;
anything else is quoted as a JSON string.

The envelope and every op's exact request and response shape are documented in
[`../../c-abi/README.md`](../../c-abi/README.md):

```json
{"ok":true,"result":{"labels":{"c1":{"assignment":"Clause 1","reference":"Clause 1","hierarchical":"1","sequence_value":"1","position":1,"labeller_id":"clause_labeller","anchor":null}},"anchors":{}}}
```

```json
{"ok":false,"error":{"code":"KALEIDL_PARSE_ERROR","message":"..."}}
```

```java
import org.kaleidl.Kaleidl;

String response = Kaleidl.label(profileLml, documentJson, null);
if (response.contains("\"ok\":true")) {
    System.out.println(response);
} else {
    System.err.println(response);
}
```
