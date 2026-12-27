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
import init, { version, label, manifest, profile_to_lml } from "./pkg/kaleidl_wasm.js";
await init();

version();                                    // the core version
label(profileText, documentJson, labelsJson); // labels map JSON by element id
manifest(profileText, documentJson, labelsJson); // every label's full record (see below)
profile_to_lml(profileText);                  // canonical LML realization
```

* `profileText` — the profile source, LML or the YAML realization
  (detected by a `schema:` line)
* `documentJson` — `{"root": element}` or a bare element, the testsuite
  vectors' shape (`id`, `type`, `context`, `number`, `children`)
* `labelsJson` — optional host label catalog (JSON message id → Fluent
  pattern); pass `undefined`/`null` for none
* `label` returns the labels map `{ "id": { "assignment": …, "reference": … } }`
  as a JSON string; errors are thrown as `JsValue` strings
* `manifest` takes the same inputs and returns the label manifest
  (kaleidl/kaleidl-rs#85): `{ "id": { "assignment", "reference",
  "hierarchical", "sequence_value", "position", "labeller_id" } }` keyed
  by element id in document order — the provenance behind each label
  (the ancestor-chain path, the raw sequence value, the 1-based
  position, the assigning labeller), the same record the `manifest` bin
  and the Ruby CLI's `--format manifest` print

Publishing the npm package (name, version, registry flow) is an owner
decision still open on kaleidl/kaleidl-rs#79.
