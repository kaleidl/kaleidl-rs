# kaleidl (Rust)

[![ci](https://github.com/kaleidl/kaleidl-rs/actions/workflows/ci.yml/badge.svg)](https://github.com/kaleidl/kaleidl-rs/actions/workflows/ci.yml)
[![crates.io](https://img.shields.io/crates/v/kaleidl)](https://crates.io/crates/kaleidl)
[![docs.rs](https://img.shields.io/docsrs/kaleidl)](https://docs.rs/kaleidl)
[![license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Kaleidl computes every clause, annex, figure, table, note and list label
of your document from one declarative profile: describe once how your
document family counts, walk your content tree through the engine, and
read back every label and cross-reference string. The same profile gives
the same labels in Ruby, Python, Rust and TypeScript.

This crate is the core engine — small, fast, and the reference the other
runtimes are checked against. It implements MN 112, the published
specification for document labeling (LADL). The same conformance vectors
drive every runtime: see [kaleidl.org](https://www.kaleidl.org) and the
[kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite)
(`RUNTIME-CONTRACT.md`).

## Installation

```sh
cargo add kaleidl
```

Label catalog resolution is the rhoella engine (rhoella/rhoella).
Fluent selector expressions fall back to the **CLDR cardinal plural
category** of the catalog's `_locale`; the CLDR tables live in the
sealed `rhoella-cldr` data package, loaded from the `RHOELLA_CLDR_DATA`
directory (or `rhoella::cldr_data::set_data_dir`). Without the data a
selector that needs a category fails loudly — never silently wrong.

```sh
git clone --depth 1 https://github.com/rhoella/rhoella-cldr.git
export RHOELLA_CLDR_DATA="$PWD/rhoella-cldr/data"
```

### Prebuilt CLI binaries

`cargo install kaleidl` installs only the `kaleidl` CLI: the developer
and vector-generation binaries (`gen_vectors`, `check_realization`,
`coverage`, `manifest`, `relabel`, `lint`, `bench`) are behind the
`tools` feature (`cargo install kaleidl --features tools`, or
`cargo build --bins --features tools` from a checkout).

Every release also publishes prebuilt archives on the
[GitHub Releases](https://github.com/kaleidl/kaleidl-rs/releases) page:

- the `kaleidl` CLI for `x86_64-unknown-linux-gnu`,
  `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-gnu`,
  `aarch64-unknown-linux-musl`, `x86_64-apple-darwin`,
  `aarch64-apple-darwin` and `x86_64-pc-windows-msvc`
  (`kaleidl-v<version>-<target>.tar.gz`, `.zip` on Windows);
- the WASI CLI (`kaleidl.wasm`, `wasm32-wasip1`);
- the C ABI libraries and header (`kaleidl-c-v<version>-<target>.tar.gz`,
  `.zip` on Windows): `libkaleidl_c.so`/`.dylib` + `libkaleidl_c.a` on
  Linux/macOS (musl targets carry the staticlib only, as Rust does not
  build cdylibs for musl) and `kaleidl_c.dll` + `kaleidl_c.lib` on
  Windows.

```sh
cargo binstall kaleidl    # prebuilt binary from the release assets
cargo install kaleidl     # or build from the crates.io source
```

The CLI archive names match `[package.metadata.binstall]` in
`Cargo.toml`, so cargo-binstall resolves them.

### Container image

The `kaleidl` CLI is also published as a multi-arch container image
(`linux/amd64`, `linux/arm64`) on GitHub Container Registry:

```sh
docker run --rm -v "$PWD:/work" ghcr.io/kaleidl/kaleidl:0.1.36 \
  label --format json profile.lml document.json
```

Images are tagged with the crate version, `latest` and `sha-<commit>`,
and carry SLSA provenance and an SPDX SBOM attestation
(`docker buildx imagetools inspect ghcr.io/kaleidl/kaleidl:0.1.36`).
The convention and flavor catalogues are embedded in the binary; when a
profile uses CLDR plural-category selectors, mount the `rhoella-cldr`
data and point `RHOELLA_CLDR_DATA` at it:

```sh
docker run --rm -v "$PWD:/work" -v /path/to/rhoella-cldr/data:/cldr:ro \
  -e RHOELLA_CLDR_DATA=/cldr ghcr.io/kaleidl/kaleidl:0.1.36 \
  label --format json profile.lml document.json
```

## Usage

```rust
use std::collections::HashMap;

use kaleidl::{load_profile, Engine, Element};

fn element(etype: &str, id: &str, context: &str) -> Element {
    Element {
        etype: etype.into(),
        id: id.into(),
        context: Some(context.into()),
        definition: None,
        number: None,
        children: Vec::new(),
    }
}

fn main() {
    // A profile says how your documents count (see the guide and the
    // examples).
    let profile = load_profile("iso_iec_label_style.yaml").unwrap();

    // An element carrying a `context` declares where a labeling scope
    // starts; descendants inherit the nearest one.
    let mut scope = element("clause", "scope", "ClauseContext");
    scope.add_child(element("subclause", "general", "ClauseContext"));
    let mut doc = element("document", "doc", "DocumentContext");
    doc.add_child(scope);

    let mut engine = Engine::new(profile, HashMap::new()).unwrap();
    engine.label(&doc).unwrap();

    let labels = engine.result().labels_by_element_id();
    println!("{}", labels["scope"].value);     // => 1
    println!("{}", labels["scope"].reference); // => Clause 1
    println!("{}", labels["general"].value);   // => 1.1
}
```

A runnable quickstart lives in [`examples/quickstart.rs`](examples/quickstart.rs)
(`cargo run --example quickstart`).
[`examples/flatten.rs`](examples/flatten.rs) prints a profile's canonical
flattened LML (`profile_to_lml`) — the composed form of an LML module:
`cargo run --example flatten -- <profile.lml>`.

`value` is the label on the element; `reference` is how other elements
cite it. Nested sections chain through their parents (`1.1`, `A.1.2`, …).
Every label is a full record — `value`, `reference`, `hierarchical` (the
ancestor-chain path), `sequence_value`, `position` and `labeller_id` —
and `result.manifest()` (or `result.manifest_json()`) gives every labeled
element's record keyed by element id, in document order: the provenance
behind each label, not only its two rendered forms.
`result.manifest_jsonld()` (or `result.manifest_jsonld_json()`) projects
the same records into the JSON-LD label manifest
(`kaleidl-label-manifest-jsonld/1`; see below).
The repository also carries the tools that generate and check the shared
worked documents: `gen_vectors`, `check_realization`, `coverage`,
`manifest` (the provenance of every label, printed as JSON), `bench`
(the timing table of the vector documents; `--relabel` the
full-label-vs-relabel table over the 200-clause synthetic standard of
the external benchmark), `relabel` (the fuzzer's incremental-relabel
check: the deterministic edit relabeled through `Session::relabel` and
held to a full label of the edited tree) and `lint` (the profile
lint: `kaleidl::lint(&profile)` / `Profile::lint()` — instances no path
from the style reaches, contexts no labeller labels in, labellers
without a template, duplicate labeller ids, sequences shadowing a
built-in; the bin prints one finding per line and exits 1 on an
`error`, and `--format json|sarif` (or `--sarif`) prints the findings
array or the Precono-projected SARIF 2.1.0 document).

A nightly coverage-guided fuzz job (`cargo +nightly fuzz run lml|yaml|label`
under `fuzz/`, kaleidl/kaleidl-testsuite#96) offers arbitrary bytes to the
LML and YAML loaders (a refusal is a `Result`; a profile that loads must
round-trip its canonical LML) and to the engine (a label, then the root
relabeled and held to a full label of the edited tree).

The same worked documents are run against every runtime on every change —
the labels are identical across platforms.

## Anchors, document lint and error-tolerant labeling

A labeller may declare an optional `anchor` inline template pattern
(`anchor = "clause-%h"` in LML, `anchor: "clause-%h"` in YAML). It uses
the same placeholder syntax and renderer as label templates — with `%self`
bound to the element's rendered local label — and assigns each labeled
element an anchor. Anchors are unique per document: the first occurrence
keeps the rendered string and collisions take `-2`, `-3`, … in document
order. An anchor that renders empty (or a labeller without `anchor`)
assigns none. Every `Label` carries `anchor` (also in `Label::manifest()`
and the manifest CLI output), `result.anchors_by_element_id()` is keyed
like `labels_by_element_id`, and `relabel` recomputes anchors so the
incremental result equals a fresh label of the edited tree.

`kaleidl::lint_document(&tree)` lints a content tree without a profile —
`missing_element_id` (warning), `duplicate_element_id`, `self_target` and
`dangling_target` (errors) in depth-first pre-order, per element in that
order — returning `DocumentFinding { code, severity, element, message }`.
`kaleidl::document_lint_diagnostics(&findings)` maps them to the Precono
codes `KALEIDL_MISSING_ELEMENT_ID`, `KALEIDL_DUPLICATE_ELEMENT_ID`,
`KALEIDL_SELF_TARGET` and `KALEIDL_DANGLING_TARGET` with the
`kaleidl.element` extension attribute, ready for `diagnostics_sarif`.

`Engine::label_report(&tree)` labels without failing the whole run on a
per-element error: planning failures yield an empty result and one
element-less error; otherwise each failing element is recorded as a
`LabelError { element, code, message }` (omitted from the result) and
rendering continues for the rest, producing the same result as `label()`
when no errors occur. `LabelError::diagnostic()` maps a failure onto its
`KALEIDL_*` Precono diagnostic.

The `kaleidl` CLI adds `diff OLD_PROFILE NEW_PROFILE DOCUMENT`
(`--format text|json`, comparing assignment, reference, hierarchical and
anchor per element id), `lint-document DOCUMENT`
(`--format text|json|sarif`), and `label-report [--catalog FILE]
[--compiled] [--format json|text] PROFILE DOCUMENT` — the error-tolerant
report: `--format json` (the default) prints the `{labels, anchors,
errors}` report as pretty JSON in the shape of
`vectors/expected/label-report.json` (labels and anchors in document
order, errors in document/plan order), `--format text` prints one line
per labeled element (`label`, id, assignment, reference, anchor) then
one per error (`error`, element, code, message), tab-separated, and the
command exits 0 even when the report carries errors.

## JSON-LD manifest (standards-as-data)

Every label already carries its provenance record. `result.manifest_jsonld()`
projects the label manifest into the `kaleidl-label-manifest-jsonld/1`
JSON-LD envelope — a deterministic, derived addressing layer for standards
pipelines and AI agents (W3C Web Annotation / SMART Information Model 2.0
style targeting), with each entry's `anchor` as a stable fragment
identifier. `result.manifest_jsonld_json()` returns the pretty-printed
form (2-space indent, trailing newline), as does the CLI:

```sh
kaleidl manifest --format jsonld PROFILE DOCUMENT   # or: kaleidl label --format jsonld PROFILE DOCUMENT
```

```json
{
  "@context": {
    "@vocab": "https://www.kaleidl.org/ns#",
    "labels": { "@container": "@list" }
  },
  "@type": "LabelManifest",
  "schema": "kaleidl-label-manifest-jsonld/1",
  "labels": [
    {
      "@type": "ElementLabel",
      "element": "scope",
      "assignment": "1",
      "reference": "Clause 1",
      "hierarchical": "1",
      "sequence_value": "1",
      "position": 1,
      "labeller_id": "clause_labeller",
      "anchor": null
    }
  ]
}
```

`labels` carries one `ElementLabel` per existing label-manifest entry, in
that manifest's order and under its rules (elements without an id are
omitted; a repeated id keeps its first position and takes the last
label). Entry members are the manifest's own — `assignment`, `reference`,
`hierarchical`, `sequence_value`, `position` (integer), `labeller_id`,
`anchor` (string or `null`, always present) — under the fixed key order
shown. An empty manifest still emits the envelope with `"labels": []`.
`manifest` keeps its JSON map as the default output; `--format jsonld`
selects the JSON-LD projection.

## Convention profiles

The convention and Metanorma flavor catalogues are also library
accessors: `kaleidl::conventions()` and `kaleidl::convention(id)` return
`Convention` records (`id`, `title`, `description`, `lml`, `yaml`) in
catalogue order over the embedded `conventions.json`
(`kaleidl-conventions/1`); `kaleidl::flavors()` and `kaleidl::flavor(id)`
return `Flavor` records in stable id order over the embedded
`flavors.json` (`kaleidl-flavors/1`). `kaleidl::parse_conventions` /
`kaleidl::parse_flavors` validate any catalogue source against the same
schema tags.

`kaleidl profile list [--json]` lists the convention profile library
vendored from kaleidl/kaleidl-testsuite `data/conventions.json`
(`kaleidl-conventions/1`): seven ready-made profiles — `ietf-rfc`,
`ieee-sa`, `legal`, `patents`, `academic`, `book` and `markdown-docs`.
Text prints one line per convention (`id`, `title`, `description`
tab-separated); `--json` prints a JSON array of `{id, title, description}`
entries in catalogue order.

`kaleidl init <convention> [--format lml|yaml] [--out FILE]` writes the
chosen convention's profile source to `FILE`, or to stdout when `--out`
is omitted; the default format is the LML realization and `--format yaml`
writes the YAML realization. Both load as valid profiles; an unknown
convention exits 2 naming the valid ids. Start a document family from:

```sh
kaleidl init ietf-rfc --out my-style.lml
```

### Metanorma flavor profiles

`kaleidl profile list --flavors [--json]` lists the 36 real Metanorma
flavor profiles vendored from kaleidl/kaleidl-testsuite `data/flavors.json`
(`kaleidl-flavors/1`) — `bipm`, `bsh`, `bsi`, … `wmo`, in catalogue id
order. Text prints one line per flavor (`id`, `title`, `description`
tab-separated, the description's whitespace collapsed to a single line);
`--json` prints a JSON array of `{id, title, description}` entries in
catalogue order. `profile list` lists the conventions by default and
`--conventions` / `--flavors` are mutually exclusive.

`kaleidl init --flavor <id> [--format lml|yaml] [--out FILE]` writes the
chosen flavor's LML source (default) or YAML realization to `FILE`, or
to stdout when `--out` is omitted; an unknown flavor exits 2 naming the
valid ids. Start a document family from a flavor with:

```sh
kaleidl init --flavor iso --out my-style.lml
```

## Profile validation

`load_profile` / `load_yaml` / `load_lml` enforce the MN 112 "Validation"
clause: a realization is rejected at load for invalid syntax, a wrong or
missing `schema` or required key, duplicate instance names, unknown model
types, malformed or unresolved `{ref:}` references, YAML aliases or
custom tags, and repeated mapping keys. Failures surface as `Error::Parse`
for shape rejections or `Error::Resolution` for an undefined reference.

## Compiled profiles

Parsing the LML realization runs the grammar — the slowest phase of a
cold run (about 100× the compiled form in the `bench` table). A profile
that does not change between runs can be compiled once and loaded
without the grammar (kaleidl/kaleidl-rs#86):

```rust
let bytes = kaleidl::profile_to_compiled(&profile)?;        // compact JSON
let again = kaleidl::load_profile_compiled(&bytes)?;        // the identical Profile
```

The form is an envelope — `kaleidl-profile-compiled/1` beside the
instance list — and `load_profile_compiled` refuses any other tag and
anything the loaders refuse (a duplicate name, a malformed or unresolved
`{ref:}`), so a stale or hand-edited cache never labels differently from
its source: the round trip is `Profile`-equal for every vector profile,
and a compiled profile reproduces the golden-tree labels byte-exact.

## LML modules from an in-memory map

An LML profile can spread across modules with `import "path"` and
whole-instance `override`s. Alongside the filesystem loaders
(`load_lml_file`, `load_lml_with_base`), the core resolves those imports
from a caller-supplied file map — the form a host without a filesystem
uses (kaleidl/kaleidl-rs#154):

```rust
use std::collections::HashMap;

let files: HashMap<String, String> = HashMap::from([
    ("base.lml".to_string(), base_source),
    ("sub/extra.lml".to_string(), extra_source),
]);
let profile = kaleidl::load_lml_with_imports(entry_source, ".", &files)?;
```

`files` maps POSIX-style paths relative to `base_path` to LML source
text; `base_path` is the virtual directory of the entry source (`"."`
when the keys are relative to the entry file's directory). Imports
resolve relative to the importing file's directory, depth-first in file
order, normalized lexically; a diamond loads once, a cycle is an error,
an `override` replaces the same-named instance in place (the instance
type must not change), and a missing path, an absolute path or a path
escaping `base_path` is an error.

## WebAssembly

`wasm/` is the `kaleidl-wasm` crate: wasm-bindgen bindings over the same
core, JSON in and JSON out in the testsuite vectors' shapes. `label(profile,
document_json, labels_json?)` returns the labels map keyed by element id
(`assignment` and `reference`), `manifest(profile, document_json,
labels_json?)` every label's full record (assignment, reference,
hierarchical path, sequence value, position, labeller id, anchor),
`manifest_jsonld(profile, document_json, labels_json?)` the JSON-LD label
manifest (`kaleidl-label-manifest-jsonld/1`) and
`manifest_jsonld_compiled(compiled, document_json, labels_json?)` the
same from a compiled profile,
`profile_to_lml(profile)` the canonical LML realization,
`lint_document_json(document_json)` the document-lint findings array
(`code`, `severity`, `element`, `message`), `label_report_json(profile,
document_json, labels_json?)` the error-tolerant report `{labels,
anchors, errors}`, `compile_profile(profile)` the compiled cache
envelope, `compile_profile_with_imports(profile_source, base_path,
files_json)` the compiled envelope of an LML module whose imports come
from an in-memory file map, `version()` the core version; the profile
source is LML or the YAML realization, and the profile-taking entry
points also accept a compiled profile envelope. Build with
`cargo build --manifest-path wasm/Cargo.toml --release --target wasm32-unknown-unknown`;
`cargo test --manifest-path wasm/Cargo.toml` runs the JSON helpers
natively against the golden vectors.

## C ABI and bindings

`c-abi/` is the `kaleidl-c` crate: a stable C ABI over the core — three
entry points (`kaleidl_version`, `kaleidl_call`, `kaleidl_free`), a JSON
response envelope, and the `label`, `manifest`, `verify`, `lint`,
`validate`, `compile`, `to_lml` and `sequences` ops — so non-Rust
ecosystems can drive the same engine (kaleidl/kaleidl-rs#138). See
[`c-abi/README.md`](c-abi/README.md) for the header
(`c-abi/include/kaleidl.h`), the ops and their exact shapes, and the C
smoke test; [`bindings/`](bindings/README.md) carries the Java FFM, Go
cgo and .NET P/Invoke bindings. Prebuilt C ABI libraries and the header
for each release platform are attached to the GitHub Releases. The
unified `kaleidl` CLI also builds for WASI
(`cargo build --target wasm32-wasip1 --bin kaleidl`) and the WASI
artifact is attached to each release.

## Verifying releases

Every release is tagged `v<version>` (annotated) on the release commit,
with a nested `bindings/go/v<version>` tag for the Go module, and has a
GitHub Release carrying the CHANGELOG section, the prebuilt CLI, WASI
and C ABI assets, a signed checksum manifest, and build provenance:

```sh
gh release download v<version> --repo kaleidl/kaleidl-rs
```

### Checksums and Sigstore signature

Each release attaches `SHA256SUMS` — the crates.io checksum of
`kaleidl-<version>.crate` followed by the SHA-256 of every release
asset, sorted by filename — and `SHA256SUMS.sigstore.json`, its keyless
Sigstore signature bundle made by cosign with the release workflow's
short-lived GitHub OIDC identity. Verify the signature against this
repository's workflow, then check the downloaded assets against the
manifest:

```sh
cosign verify-blob \
  --bundle SHA256SUMS.sigstore.json \
  --certificate-identity-regexp '^https://github.com/kaleidl/kaleidl-rs/' \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com \
  SHA256SUMS
sha256sum -c SHA256SUMS --ignore-missing
```

`--ignore-missing` skips the `kaleidl-<version>.crate` line, which is not
a release asset: the crate comes from crates.io, whose checksum the
manifest records.

### Build provenance

Each release also attaches `provenance-<version>.intoto.jsonl` beside the
cosign manifest: the combined GitHub artifact attestations of the
prebuilt archives and of the published `kaleidl-<version>.crate`, kept
as the exact JSON-lines output of `gh attestation download` (in-toto
SLSA build-provenance and CycloneDX SBOM bundles). The crate is
published through Trusted Publishing and is attested before upload; the
archives are attested by the release build. Verify a downloaded asset
against this repository:

```sh
gh attestation verify kaleidl-<version>-<target>.tar.gz --repo kaleidl/kaleidl-rs
gh attestation verify kaleidl-<version>.crate --repo kaleidl/kaleidl-rs
gh attestation verify kaleidl-<version>.crate --repo kaleidl/kaleidl-rs \
  --predicate-type https://cyclonedx.org/bom
```

To verify offline against the provenance asset, pass it with `--bundle`:

```sh
gh attestation verify kaleidl-<version>-<target>.tar.gz \
  --repo kaleidl/kaleidl-rs --bundle provenance-<version>.intoto.jsonl
```

Releases older than the archive attestation step carry only the crate's
attestations in `provenance-<version>.intoto.jsonl`; assets without an
attestation are skipped there.

## Links

- [Playground](https://www.kaleidl.org/playground) — try a profile in the browser
- [Performance](https://www.kaleidl.org/performance) — cross-runtime timings over the testsuite vectors
- [Explainable labels](https://www.kaleidl.org/labels/explained) — the provenance behind every label
- [Guide](https://www.kaleidl.org/guide) — write your first profile
- [Examples](https://github.com/kaleidl/kaleidl-testsuite) — shared profiles and worked documents
- The other runtimes: [kaleidl-ruby](https://github.com/kaleidl/kaleidl-ruby), [kaleidl-py](https://github.com/kaleidl/kaleidl-py), [kaleidl-ts](https://github.com/kaleidl/kaleidl-ts)

## License

MIT.
