# kaleidl-wasm

WebAssembly bindings for the kaleidl core — wasm-bindgen bindings, JSON
in and JSON out in the testsuite vectors' shapes. The CI `wasm` job
builds the crate for `wasm32-unknown-unknown` and generates the npm
package under `wasm/pkg` (artifact `kaleidl-wasm-pkg`).

## Build

```sh
cargo test --manifest-path wasm/Cargo.toml        # the JSON helpers, natively
cargo build --manifest-path wasm/Cargo.toml --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir wasm/pkg \
  wasm/target/wasm32-unknown-unknown/release/kaleidl_wasm.wasm
```

`wasm-bindgen` must match the `wasm-bindgen` crate version in
`wasm/Cargo.lock` (the CI step installs exactly that version).

## API (`wasm/pkg/kaleidl_wasm.js`)

```js
import init, * as pkg from "./pkg/kaleidl_wasm.js";
await init();

pkg.version();                                       // the core version
pkg.label(profileText, documentJson, labelsJson);    // labels map JSON by element id
pkg.manifest(profileText, documentJson, labelsJson); // every label's full record (see below)
pkg.manifest_jsonld(profileText, documentJson, labelsJson); // JSON-LD label manifest
pkg.profile_to_lml(profileText);                     // canonical LML realization
pkg.lint_document_json(documentJson);                // document-lint findings array
pkg.label_report_json(profileText, documentJson, labelsJson); // { labels, anchors, errors }

// Compile once, label many (kaleidl/kaleidl-rs#92): the compiled text
// carries the `kaleidl-profile-compiled/1` envelope; the grammar is skipped.
const compiled = pkg.compile_profile(profileText);
pkg.label_compiled(compiled, documentJson, labelsJson);
pkg.manifest_compiled(compiled, documentJson, labelsJson);
pkg.manifest_jsonld_compiled(compiled, documentJson, labelsJson);

// LML modules from an in-memory file map (kaleidl/kaleidl-rs#154): files
// maps POSIX-style paths relative to `basePath` to LML source text;
// `basePath` is the virtual directory of the entry source ("." when the
// keys are relative to the entry file's directory). The result is the
// same compiled envelope compile_profile returns.
const files = { "base.lml": baseText, "sub/x.lml": extraText };
const compiledModules = pkg.compile_profile_with_imports(entryText, ".", JSON.stringify(files));

// Relabel a changed subtree from a session (kaleidl/kaleidl-rs#91): the
// document is labeled once; relabel(path, subtreeJson) edits that
// labeling and returns the manifest JSON of the edited document.
const session = new pkg.Session(compiled, documentJson, labelsJson);
session.relabel(new Uint32Array([1, 0]), subtreeJson); // path = child indices from the root
session.manifest();
session.manifest_jsonld();                            // the JSON-LD label manifest

// The CLDR package from memory (kaleidl/kaleidl-rs#102): a browser has no
// filesystem, so the host fetches the rhoella-cldr artifacts it needs and
// registers them — every read stays checksum-verified against the manifest.
pkg.load_cldr_data_text(manifestJsonText);            // the package's manifest.json
pkg.set_cldr_artifact("plural-rules.json", text);     // one artifact per manifest path
```

* `profileText` — the profile source, LML or the YAML realization
  (detected by a `schema:` line), or a compiled profile envelope
  (`kaleidl-profile-compiled/1`): `label`, `manifest`, `profile_to_lml`
  and `label_report_json` all accept the compiled form beside the
  sources
* `documentJson` — `{"root": element}` or a bare element, the testsuite
  vectors' shape (`id`, `type`, `context`, `number`, `children`)
* `labelsJson` — optional host label catalog (JSON message id → Fluent
  pattern); pass `undefined`/`null` for none
* `label` returns the labels map `{ "id": { "assignment": …, "reference": … } }`
  as a JSON string; errors are thrown as `JsValue` strings
* `compile_profile` / `label_compiled` / `manifest_compiled` — the compiled-profile cache (kaleidl/kaleidl-rs#86, kaleidl/kaleidl-rs#92): the same bytes the core's `profile_to_compiled` writes, so a browser compiles once (an LML edit no longer pays the grammar) and labels each document or edit from the compiled text; a foreign schema tag or an invalid cache is refused exactly as in Rust
* `compile_profile_with_imports(profileSource, basePath, filesJson)` compiles an LML module that imports other LML modules (kaleidl/kaleidl-rs#154): `filesJson` is a JSON object mapping POSIX-style paths relative to `basePath` to LML source text (`{"base.lml": "…", "sub/x.lml": "…"}`); `basePath` is the virtual directory of the entry source (`"."` for keys relative to the entry file's directory). Imports resolve relative to the importing file's directory, depth-first in file order, normalized lexically; a diamond loads once, a cycle is an error, an `override` replaces the same-named instance in place, and missing, absolute or escaping paths are errors. The result is the same `kaleidl-profile-compiled/1` envelope as `compile_profile`, so `label_compiled`, `manifest_compiled`, `Session` and `label_report_json` work on it unchanged
* `manifest` takes the same inputs and returns the label manifest
  (kaleidl/kaleidl-rs#85): `{ "id": { "assignment", "reference",
  "hierarchical", "sequence_value", "position", "labeller_id",
  "anchor" } }` keyed by element id in document order — the provenance
  behind each label (the ancestor-chain path, the raw sequence value,
  the 1-based position, the assigning labeller, the element's anchor
  or null), the same record the `manifest` bin and the Ruby CLI's
  `--format manifest` print
* `manifest_jsonld(profileText, documentJson, labelsJson)` /
  `manifest_jsonld_compiled(compiled, documentJson, labelsJson)`
  (kaleidl/kaleidl-rs#161) return the JSON-LD label manifest
  (`kaleidl-label-manifest-jsonld/1`): the `@context`, `@type:
  LabelManifest`, `schema` and `labels` envelope whose `ElementLabel`
  entries (`@type`, `element`, `assignment`, `reference`,
  `hierarchical`, `sequence_value`, `position`, `labeller_id`,
  `anchor`) are the manifest's records in document order, pretty-printed
  with a trailing newline; `Session::manifest_jsonld()` returns the
  same for the session's current document
* `lint_document_json(documentJson)` lints the content tree without a
  profile (kaleidl/kaleidl-rs#148): the findings array
  `[{ "code", "severity", "element", "message" }]` — `missing_element_id`,
  `duplicate_element_id`, `self_target`, `dangling_target` — in
  depth-first pre-order and the core's per-element rule order, the
  exact shape and order of `vectors/expected/document-lint.json`
* `label_report_json(profileText, documentJson, labelsJson)` runs the
  error-tolerant labeling (kaleidl/kaleidl-rs#148): the report
  `{ "labels": { "id": { "assignment", "reference" } }, "anchors":
  { "id": "anchor" }, "errors": [{ "element", "code", "message" }] }`
  — the labels and anchors of the elements that rendered, in document
  order, and the errors in document/plan order — the exact shape of
  `vectors/expected/label-report.json`

## npm distribution

The npm distribution of the wasm core is the bare `kaleidl` package
(kaleidl/kaleidl-ts) — the package is called `kaleidl`, unscoped, and
carries the wasm bindings as its `kaleidl/wasm` export
(kaleidl/kaleidl-rs#79). There is no separate `kaleidl-wasm` npm
package: the kaleidl-ts release workflow builds the core at its pinned
`WASM_CORE_REF` into the published package's `wasm/` directory.

```js
import init, { label } from "kaleidl/wasm";

await init();
const labels = label(profileText, documentJson);   // JSON by element id
```

CI still uploads the generated `wasm/pkg` directory as the
`kaleidl-wasm-pkg` artifact, and the site and the testsuite consume it
as a directory (`KALEIDL_WASM_PKG`).
