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
pkg.profile_to_lml(profileText);                     // canonical LML realization

// Compile once, label many (kaleidl/kaleidl-rs#92): the compiled text
// carries the `kaleidl-profile-compiled/1` envelope; the grammar is skipped.
const compiled = pkg.compile_profile(profileText);
pkg.label_compiled(compiled, documentJson, labelsJson);
pkg.manifest_compiled(compiled, documentJson, labelsJson);

// Relabel a changed subtree from a session (kaleidl/kaleidl-rs#91): the
// document is labeled once; relabel(path, subtreeJson) edits that
// labeling and returns the manifest JSON of the edited document.
const session = new pkg.Session(compiled, documentJson, labelsJson);
session.relabel(new Uint32Array([1, 0]), subtreeJson); // path = child indices from the root
session.manifest();

// The CLDR package from memory (kaleidl/kaleidl-rs#102): a browser has no
// filesystem, so the host fetches the rhoella-cldr artifacts it needs and
// registers them — every read stays checksum-verified against the manifest.
pkg.load_cldr_data_text(manifestJsonText);            // the package's manifest.json
pkg.set_cldr_artifact("plural-rules.json", text);     // one artifact per manifest path
```

* `profileText` — the profile source, LML or the YAML realization
  (detected by a `schema:` line)
* `documentJson` — `{"root": element}` or a bare element, the testsuite
  vectors' shape (`id`, `type`, `context`, `number`, `children`)
* `labelsJson` — optional host label catalog (JSON message id → Fluent
  pattern); pass `undefined`/`null` for none
* `label` returns the labels map `{ "id": { "assignment": …, "reference": … } }`
  as a JSON string; errors are thrown as `JsValue` strings
* `compile_profile` / `label_compiled` / `manifest_compiled` — the compiled-profile cache (kaleidl/kaleidl-rs#86, kaleidl/kaleidl-rs#92): the same bytes the core's `profile_to_compiled` writes, so a browser compiles once (an LML edit no longer pays the grammar) and labels each document or edit from the compiled text; a foreign schema tag or an invalid cache is refused exactly as in Rust
* `manifest` takes the same inputs and returns the label manifest
  (kaleidl/kaleidl-rs#85): `{ "id": { "assignment", "reference",
  "hierarchical", "sequence_value", "position", "labeller_id" } }` keyed
  by element id in document order — the provenance behind each label
  (the ancestor-chain path, the raw sequence value, the 1-based
  position, the assigning labeller), the same record the `manifest` bin
  and the Ruby CLI's `--format manifest` print

## npm package

The generated `wasm/pkg` directory is an npm package: `wasm/npm-package.json`
is the manifest (name `kaleidl-wasm`, ESM entry `kaleidl_wasm.js`, types
`kaleidl_wasm.d.ts`, the `.wasm` beside them) and the crate's version is
written into its placeholder `version` by CI and by the `release-wasm`
workflow, which publishes it to npm via Trusted Publishing (the npm
package registers kaleidl/kaleidl-rs, workflow `release-wasm.yml`, as its
trusted publisher). CI uploads the same directory as the
`kaleidl-wasm-pkg` artifact.

```js
import init, { label } from "kaleidl-wasm";

await init();
const labels = label(profileText, documentJson);   // JSON by element id
```
