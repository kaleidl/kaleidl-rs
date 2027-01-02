# Changelog

All notable changes to this project are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## [0.1.36] - 2027-01-02

### Added

- Signed release manifest (kaleidl/kaleidl-rs#193): `sign-release.yml`
  attaches `SHA256SUMS` — the crates.io checksum of
  `kaleidl-<version>.crate` followed by the sha256 of every release asset,
  sorted by filename — and its keyless Sigstore signature bundle
  (`SHA256SUMS.sigstore.json`) to every GitHub Release. `release.yml` calls
  it after the publish and binaries jobs; the signature is made with
  cosign and the workflow's GitHub OIDC identity and verified before
  upload, and `sign-release.yml` can also be dispatched by hand to backfill
  an existing release.

### Changed

- Dependency floors refreshed to the current published versions
  (kaleidl/kaleidl-rs#195): `rhoella` 0.3.83 (was 0.3.81), `parsanol`
  1.8.45 (was 1.8.44).
- Container image examples in `README.md` refreshed to 0.1.36;
  `docs/ossf-best-practices.md` carries the 0.1.36 release version.

## [0.1.35] - 2027-01-02

### Added

- Release assets (kaleidl/kaleidl-rs#181): the release workflow creates the
  annotated `v<version>` and `bindings/go/v<version>` tags and a GitHub
  Release carrying the CHANGELOG section; `binaries.yml` builds and attaches
  the `kaleidl` CLI for Linux x86_64/aarch64 (gnu + musl), macOS
  x86_64/aarch64, Windows x86_64 and `wasm32-wasip1`, plus the C ABI shared
  and static libraries and header; `release-notes.yml` backfills a release
  (tags, notes and assets) for an existing version without firing
  release-triggered workflows; `[package.metadata.binstall]` metadata for
  cargo-binstall.
- Version lockstep gate (kaleidl/kaleidl-rs#180): `c-abi/Cargo.toml` moves
  to 0.1.35 (was 0.1.28) so `kaleidl_version()` reports the release version,
  and `tests/version_lockstep.rs` asserts the core, wasm and c-abi crate
  versions stay equal.
- Engineering gates (kaleidl/kaleidl-rs#183): `rust-version = "1.86"`
  (MSRV, with an `msrv` CI job), core tests on macOS and Windows, a
  `cargo-semver-checks` workflow, `#![forbid(unsafe_code)]` in the core and
  wasm crates, `[package.metadata.docs.rs]` metadata, and LF line-ending
  enforcement (`.gitattributes`) so a CRLF checkout cannot break the sealed
  LML artifact.

### Changed

- YAML backend (kaleidl/kaleidl-rs#179): the YAML loader migrates from
  `serde_yaml_ng`/`unsafe-libyaml` (RUSTSEC-2024-0449, unmaintained) to
  `yaml_serde` 0.10 over the safe `libyaml-rs`; the loader's validation,
  error shape and every vector are unchanged, and the advisory ignore is
  removed from `deny.toml`.
- `cargo install kaleidl` installs only the `kaleidl` binary
  (kaleidl/kaleidl-rs#182): `autobins = false` with explicit `[[bin]]`
  entries, the seven dev/test bins behind the optional `tools` feature
  (`required-features = ["tools"]`).
- Container image examples in `README.md` refreshed to 0.1.35; the release
  checklists in `CONTRIBUTING.md` cover the wasm and c-abi crate versions.

## [0.1.34] - 2027-01-01

### Added

- Signed release attestations (kaleidl/kaleidl-rs#175): the release
  workflow packages the crate (`cargo package --locked` after
  `cargo generate-lockfile`), generates its CycloneDX SBOM with
  cargo-cyclonedx and records GitHub artifact attestations for
  `target/package/kaleidl-*.crate` — SLSA build provenance and the SBOM
  predicate (`actions/attest`) — before `cargo publish --locked`.
  crates.io records only Trusted Publishing metadata, so these are the
  crate's signed provenance; `README.md` documents the
  `gh attestation verify` commands.

### Changed

- Dependency floors refreshed to the current published versions
  (kaleidl/kaleidl-rs#175): `rhoella` 0.3.81 (was 0.3.63), `parsanol`
  1.8.44 (was 1.8.20).
- `ci.yml` `TESTSUITE_REF` stays `v0.1.16`; the conformance core is this
  release's commit, pinned by the runtime ports.

## [0.1.33] - 2027-01-01

### Added

- Container image (kaleidl/kaleidl-rs#169): a root `Dockerfile` builds
  the `kaleidl` CLI on a Debian slim runtime (non-root user, OCI labels,
  `ENTRYPOINT ["kaleidl"]`), and the `docker` workflow builds the
  multi-arch image (`linux/amd64`, `linux/arm64`) and pushes
  `ghcr.io/kaleidl/kaleidl` with buildx SLSA provenance and SPDX SBOM
  attestations (`provenance: mode=max`, `sbom: true`).

### Changed

- Vectors at kaleidl-testsuite v0.1.16; CI pins `TESTSUITE_REF` v0.1.16
  (the vector content is unchanged; the snapshot adds the SMART
  Information Model 2.1 crosswalk documentation).

## [0.1.32] - 2027-01-01

### Added

- Repository guide `AGENTS.md` (kaleidl/kaleidl-rs#165).

### Changed

- Vectors at kaleidl-testsuite v0.1.15; CI pins `TESTSUITE_REF` v0.1.15
  (the vector content is unchanged from v0.1.14; the snapshot adds the
  JSON-LD conformance-kit mode and the canonical schema `$id` catalogue).

## [0.1.31] - 2026-12-31

### Added

- JSON-LD label manifest export (kaleidl/kaleidl-rs#161): the core gains
  `Result::manifest_jsonld()` and `Result::manifest_jsonld_json()`,
  projecting the label manifest into the `kaleidl-label-manifest-jsonld/1`
  envelope (`@context`, `@type: LabelManifest`, `schema`, and `labels` of
  `ElementLabel` entries) with the format's fixed key order and the
  manifest's ordering and id rules (elements without an id are omitted; a
  repeated id keeps its first position and takes the last label; an empty
  manifest still emits `"labels": []`). The CLI gains
  `kaleidl manifest --format json|jsonld` and `kaleidl label --format jsonld`;
  the wasm crate exports `manifest_jsonld`,
  `manifest_jsonld_compiled` and `Session::manifest_jsonld()`. README and
  wasm README document the envelope, the Cargo.toml description and
  keywords are refreshed, and `tests/manifest_jsonld.rs` and `tests/cli.rs`
  cover the core, CLI and wasm surfaces.

## [0.1.30] - 2026-12-31

### Added

- Wasm LML modules and compiled-profile acceptance
  (kaleidl/kaleidl-rs#154): the core gains
  `load_lml_with_imports(source, base_path, files)` — the in-memory
  file-map form of `load_lml_with_base` / `load_lml_file_with_imports`,
  resolving `import "path"` relative to the importing module's
  directory (depth-first in file order, normalized lexically; a diamond
  loads once, a cycle is an error, `override` replaces an instance in
  place, and missing, absolute or escaping paths are errors) — and the
  wasm crate exports
  `compile_profile_with_imports(profile_source, base_path, files_json)`,
  returning the same `kaleidl-profile-compiled/1` envelope
  `compile_profile` returns. The profile-taking wasm entry points
  (`label`, `manifest`, `profile_to_lml`, `label_report_json`) detect
  and load a compiled envelope beside the LML and YAML sources, so a
  profile compiled with imports runs through `label_report_json`
  without the grammar.
- Convention and Metanorma flavor catalogue library API
  (kaleidl/kaleidl-rs#155): the core exposes `Convention` / `Flavor`
  records (`id`, `title`, `description`, `lml`, `yaml`),
  `conventions()` / `convention(id)`, `flavors()` / `flavor(id)` and
  the schema-validating `parse_conventions` / `parse_flavors` over the
  embedded `src/conventions.json` (`kaleidl-conventions/1`, catalogue
  order) and `src/flavors.json` (`kaleidl-flavors/1`, stable id order);
  the CLI's `profile list` and `init` read the same accessors with
  byte-identical output.
- CLI `label-report` subcommand (kaleidl/kaleidl-rs#156):
  `kaleidl label-report [--catalog FILE] [--compiled] [--format json|text] PROFILE DOCUMENT`
  runs the error-tolerant `Engine::label_report` and prints the
  `{labels, anchors, errors}` report as pretty JSON (the shape of
  `vectors/expected/label-report.json`, labels/anchors in document
  order, errors in document/plan order) or a line-per-item text
  rendering (labeled elements, then errors); it exits 0 even when the
  report carries errors.
- Wasm exports for the conformance kit (kaleidl/kaleidl-rs#148):
  `lint_document_json(document_json)` returns the document-lint findings
  array (`code`, `severity`, `element`, `message`) in the exact shape
  and order of `vectors/expected/document-lint.json`, and
  `label_report_json(profile_source, document_json, labels_json)`
  returns the `{labels, anchors, errors}` report in the shape of
  `vectors/expected/label-report.json`; the `manifest` output carries
  the `anchor` member, so the anchors-tree manifest and the derived
  anchors map pass for wasm.
- Metanorma flavor profile catalogue CLI (kaleidl/kaleidl-rs#150):
  `kaleidl profile list --flavors [--json]` lists the 36 real Metanorma
  flavor profiles vendored from kaleidl/kaleidl-testsuite
  `data/flavors.json` (`kaleidl-flavors/1`) — `<id>\t<title>\t<description>`
  lines (the description's whitespace collapsed to one line) or a JSON
  array of `{id, title, description}` entries in catalogue order; the
  conventions listing stays the default for `profile list` and
  `--conventions` / `--flavors` are an exclusive choice;
  `kaleidl init --flavor <id> [--format lml|yaml] [--out FILE]` writes a
  flavor's LML source (default) or YAML realization to FILE or stdout,
  exiting 2 with the valid ids on an unknown flavor.

### Changed

- The wasm crate version tracks the core release (`wasm/Cargo.toml`
  is 0.1.30), so the wasm `version()` export and the conformance kit's
  wasm row report the release version instead of lagging at 0.1.27
  (kaleidl/kaleidl-rs#157).
- Vectors at kaleidl-testsuite v0.1.12 (the Metanorma flavor profile
  corpus: 36 real flavor profiles with probe trees and expected maps,
  `docs/flavors.md`); CI pins `TESTSUITE_REF` v0.1.12.
- Golden parity tests discover every expected labels map
  (`vectors/expected/**/*-labels*.json`) dynamically and resolve the
  profile, document and catalog by the conformance kit's rules
  (`_heuristic_metadata` plus the kit's registered sets), so the
  convention and Metanorma flavor vectors are exercised by `cargo test`
  and a new vector tranche needs no test-list edit
  (kaleidl/kaleidl-rs#149).

## [0.1.29] - 2026-12-31

### Added

- Convention profile library CLI (kaleidl/kaleidl-rs#139):
  `kaleidl profile list [--json]` lists the seven convention profiles
  vendored from kaleidl/kaleidl-testsuite `data/conventions.json`
  (`kaleidl-conventions/1`: `ietf-rfc`, `ieee-sa`, `legal`, `patents`,
  `academic`, `book`, `markdown-docs`), as `<id>\t<title>\t<description>`
  lines or a JSON array of `{id, title, description}` in catalogue order;
  `kaleidl init <convention> [--format lml|yaml] [--out FILE]` writes a
  convention's LML source (default) or YAML realization to FILE or
  stdout, exiting 2 with the valid ids on an unknown convention.
- C ABI and language bindings (kaleidl/kaleidl-rs#138): the standalone
  `kaleidl-c` crate under `c-abi/` exposes `kaleidl_version`,
  `kaleidl_call` (one dispatcher over the `label`, `manifest`, `verify`,
  `lint`, `validate`, `compile`, `to_lml` and `sequences` ops, with a
  `{"ok":true,"result":...}` / `{"ok":false,"error":...}` JSON envelope
  and the core's `KALEIDL_*` diagnostics codes) and `kaleidl_free`, with
  `include/kaleidl.h`, a C smoke test, and the `bindings/` Java FFM, Go
  cgo and .NET P/Invoke bindings. The core adds
  `builtin_sequence_names()` for the `sequences` op, and CI gains the
  `c-abi`, Java, Go and `wasm32-wasip1` CLI jobs.
- C ABI document lint and error-tolerant labeling ops
  (kaleidl/kaleidl-rs#138): `lint_document` (`{document}` →
  `{"findings": [{code, severity, element, message}]}`) and
  `label_report` (`{profile, format?, document, labels?}` →
  `{"labels": {...}, "anchors": {...}, "errors": [{element, code,
  message}]}`) over the core's `lint_document` and
  `Engine::label_report`, with Java/Go/.NET binding helpers for both.
- Anchors, document lint and error-tolerant labeling
  (kaleidl/kaleidl-rs#136):
  - Anchors: a `Labeller` accepts an optional `anchor` inline template
    pattern rendered with the label-template bindings (`%n`, `%pn`, `%h`,
    `%parent`, `self` = the element's rendered local label, `%target*`
    and `{key}` tokens); an empty render assigns none. Anchors are unique
    per document, assigned in plan order with collisions suffixed `-2`,
    `-3`, ... `Label` gains `anchor: Option<String>`, `Label::manifest()`
    adds `"anchor"`, `Result::anchors_by_element_id()` exposes them keyed
    like `labels_by_element_id`, and `relabel` recomputes anchors so it
    equals a fresh label. `anchor` round-trips LML/YAML, `to-lml`,
    `compile`/`loadProfileCompiled` and `check_realization`.
  - Document lint: `lint_document(&Element) -> Vec<DocumentFinding>`
    reports `missing_element_id` (warning), `duplicate_element_id`,
    `self_target` and `dangling_target` in depth-first pre-order (per
    element in that order); the Precono profile gains the codes
    `KALEIDL_MISSING_ELEMENT_ID`, `KALEIDL_DUPLICATE_ELEMENT_ID`,
    `KALEIDL_SELF_TARGET`, `KALEIDL_DANGLING_TARGET` and the
    `kaleidl.element` extension, with `document_lint_diagnostics` mapping
    findings to diagnostics (SARIF through `diagnostics_sarif`).
  - Error-tolerant labeling: `Engine::label_report(&tree)` returns
    `LabelReport { result, errors }`; a planning failure yields an empty
    result and one element-less error, otherwise each failing element is
    recorded as a `LabelError { element, code, message }` and omitted
    while the rest label normally (errors in document order; clean runs
    equal `label()`). `LabelError::diagnostic()` carries the
    `kaleidl.element` metadata.
  - CLI: `kaleidl diff OLD_PROFILE NEW_PROFILE DOCUMENT [--format
    text|json]` compares assignment, reference, hierarchical and anchor
    per element id, and `kaleidl lint-document DOCUMENT [--format
    text|json|sarif]` lints a content tree; `manifest` and
    `label --format manifest` include `anchor`.
  - C ABI: the `label` op's `anchors` member carries the anchor records
    and the manifest records carry `anchor` (kaleidl/kaleidl-rs#138).

### Fixed

- Anchors whose pattern is the only place a `%target*` placeholder
  appears are now resolved: `Engine::resolve_targets`'s early-return
  marker check tested only the rendered local and global templates, so a
  profile whose label templates carry no target marker skipped target
  resolution and left the raw marker in `Label.anchor` (and a dangling
  target did not error). The check now includes the rendered anchor
  base, matching `resolve_targets_report` and the TypeScript and
  pure-Ruby ports; covered by `tests/anchors.rs`.

## [0.1.28] - 2026-12-30

### Added

- Precono 0.1.2 classification, lint fixes and SARIF projection
  (kaleidl/kaleidl-rs#127): the `kaleidl` profile fragment declares
  `classification` on the `kaleidl.profile` channel (`internal`) and the
  `kaleidl.path` (`internal`) / `kaleidl.instance` (`public`)
  extensions; every `Diagnostic` and `LogEvent` carries a classification
  derived from those declarations (a message carrying the profile path
  is `internal`, everything else `public`). `Finding::diagnostic()`
  attaches a validated `precono::Fix` where a machine-applicable remedy
  exists: an `unreachable_instance` finding proposes a safe deletion of
  the instance, anchored on an abstract `Location` `symbol` with no
  replacement. `diagnostics_sarif(&[Diagnostic])` and
  `lint_sarif(&Profile)` project diagnostics through `precono::to_sarif`
  to SARIF 2.1.0, and the `lint` bin gains `--sarif` (or
  `--format sarif`).
- The unified `kaleidl` CLI (kaleidl/kaleidl-rs#130): `src/bin/kaleidl.rs`
  dispatches the user-facing subcommands over the core's public APIs,
  mirroring kaleidl-ruby's `kaleidl` command — `label` (JSON, text, or
  the full provenance manifest; `--catalog` host label catalogs and
  `--compiled` cached profiles), `verify` (the labels a document
  carries on its elements or in a `--labels` map, checked against the
  profile with drift reported as text or JSON), `compile` (profile
  source to the cache form), `to-lml` (the canonical LML realization),
  `validate`, `lint` (`--format text|json`), `manifest` (every label's
  provenance in document order) and `relabel` (the incremental-relabel
  check through `Session::relabel`), plus `version` and `help`.

### Changed

- The wasm core (`wasm/Cargo.toml`, kaleidl/kaleidl-rs#128) declares a
  size-optimized release profile — `opt-level = "z"`, `lto = true`,
  `codegen-units = 1`, `panic = "abort"`, `strip = true` — so the plain
  `cargo build --release --target wasm32-unknown-unknown` produces the
  optimized artifact; the `kaleidl-wasm` crate version is 0.1.27.

## [0.1.27] - 2026-12-30

### Added

- Precono diagnostics and channels (kaleidl/kaleidl-rs#121): the core
  exposes the `kaleidl` Precono profile fragment (`precono_profile()`,
  `precono_channels()`) — the `KALEIDL_*` diagnostic codes (the four
  core failure codes plus the five lint finding codes) and the declared
  `kaleidl.profile` channel — validated by `precono::validate_profile`.
  Failures are API data: `diagnostic_for(&Error)` /
  `Error::diagnostic()` and `LmlError::diagnostic()` map each error kind
  (`KALEIDL_PARSE_ERROR`, `KALEIDL_RESOLUTION_ERROR`,
  `KALEIDL_SEQUENCE_EXHAUSTED`, `KALEIDL_ERROR`), and
  `Finding::diagnostic()` / `lint_diagnostics()` map lint findings. A
  `ChannelLogger` accepts declared channels only, filters below the
  channel's declared level, and delivers `precono::LogEvent` values to a
  host-installed `ChannelHandler` (`set_channel_handler`); the default
  `NullHandler` discards everything, and `load_profile` emits a
  `kaleidl.profile` event to the installed handler.
- `examples/flatten.rs`: `cargo run --example flatten -- <profile.lml>`
  loads a profile (its LML imports resolved) and prints its canonical
  flattened LML — the composition output for an LML module.

### Changed

- Vectors at kaleidl-testsuite v0.1.10 (the LML modules, collection
  cross-references and label manifest tranche); CI pins `TESTSUITE_REF`
  v0.1.10.

### Fixed

- Build against Precono 0.1.2: `precono::Diagnostic` and
  `precono::LogEvent` gained optional `classification`/`fix` fields, so
  diagnostics and channel events are now constructed through the SDK's
  validated `from_value` constructors rather than struct literals — the
  crate builds against the same `precono = "0.1"` range whether the
  lockfile resolves 0.1.1 or 0.1.2.

## [0.1.26] - 2026-12-28

### Added

- LML module system (kaleidl/kaleidl-rs#87): a profile may be a module —
  a top-level `import "path"` directive adopts another LML file's
  instances (resolved relative to the importing file's directory,
  depth-first, a diamond loads once, a cycle is an error) and an
  `override` keyword on an instance replaces the same-named imported
  instance at its position (same type required). The re-baked `ladl`
  artifact gains the two statements (seal `sha256:1b1e67d3…`);
  `load_lml_file`/`load_profile` resolve modules, `load_lml` refuses an
  import without a base path, and `load_lml_with_base` /
  `load_lml_file_with_imports` complete the API.
- Cross-references (kaleidl/kaleidl-rs#103): a collection is one content
  tree, and any element may name a `target` — the id of another element
  of the tree — whose label its template renders through the `%target`
  placeholders: `%target` (the target's reference form),
  `%target_assignment`, `%target_h` (its hierarchical path) and
  `%target_parent` (the global label of the target's carrier — the "of
  Part 2" of a cross-part citation). The placeholders resolve after the
  whole walk from the id-keyed label map, so forward references and
  references across a collection's parts work identically; a chained
  reference resolves recursively and a cycle is an error. `Element`
  gains `target: Option<String>`; the document JSON reads it.
- Coverage-guided fuzzing (kaleidl/kaleidl-testsuite#96): the `fuzz/`
  crate's `lml`, `yaml` and `label` targets (cargo-fuzz) and a nightly
  workflow. What the first runs found, fixed here: a document of blank
  lines — the canonical LML of the empty profile — failed to load, the
  mapper refusing the parse tree's bare whitespace span; the reference
  reads it as the empty profile, and the core now does too
  (`the_empty_profile_round_trips`). A YAML realization with a
  null-valued attribute still loads (the reference accepts it too) while
  every LML writer refuses it: the targets treat that known asymmetry as
  a skip, not a crash.
- CLDR in the wasm core (kaleidl/kaleidl-rs#102): `load_cldr_data_text`
  and `set_cldr_artifact` install the rhoella-cldr package from memory —
  a browser has no filesystem, so the host fetches the artifacts it
  needs and registers them under their manifest paths, every read
  checksum-verified against the manifest exactly like the directory
  source the native runtimes read. The whole package (84 MB of JSON) is
  not embedded in the binary. With the manifest and the plural rules
  registered, the cldr-plurals vector labels through the core (the
  native wasm test).
- A `relabel` bin (kaleidl/kaleidl-rs#91): the differential fuzzer's
  `rs` row for `tools/fuzz.sh --relabel` — labels the document, applies
  the fuzzer's deterministic edit (the root's first child plus one
  appended copy of its first child), relabels through `Session::relabel`
  and exits 1 when the result drifts from a full `label` of the edited
  tree; prints the edited document's labels map (or its manifest with
  `--manifest`).
- `bench --relabel` (kaleidl/kaleidl-rs#91): the relabel table over the
  200-clause synthetic standard of the external benchmark — the full
  label against relabeling one subtree, by how far the edit's labels
  reach under the ISO/IEC style (a subclause appended to a clause, a
  figure appended, a clause inserted at the root).
- Stateful relabel sessions (kaleidl/kaleidl-rs#91): the core `Session`
  (`Session::label(profile, labels, tree)`, `Session::relabel(path,
  subtree)`, `result()`, `tree()`) owns the labeled tree so the
  address-keyed plan and snapshot stay valid across relabels — a caller
  never has to keep the Rust tree alive itself. The wasm crate exports
  the same as a `Session` class (`new Session(compiled, documentJson,
  labelsJson)`, `relabel(path, subtreeJson)` returning the edited
  document's manifest JSON, `manifest()`), so a browser relabels a
  changed subtree without re-walking the document.
- Profile lint (kaleidl/kaleidl-rs#101): `kaleidl::lint(&profile)` /
  `Profile::lint()` return the findings a reviewer wants before a profile
  ships, computed from the profile alone — `unreachable_instance` (an
  instance no path from the style reaches, following `{ref:}` objects and
  the plain-string reference keys including a style's `id:<labeller id>`
  entries), `context_without_labeller`, `labeller_without_template` (an
  `error`: labeling an element it labels fails), `duplicate_labeller_id`
  and `sequence_shadows_builtin`; ordered most severe first. A `lint`
  bin prints them (`severity	code	instance	message`, or `--format
  json`) and exits 1 on an error. Every vector profile lints without an
  error (tests/lint.rs).

### Changed

- The vendored LML `ladl` grammar artifact follows parsanol/grammars'
  re-baked capture-token seal (`sha256:8589c19b…`, parsanol 1.8.18.3):
  the registry's `ladl` grammar marks every lexical keyword and
  punctuation token as a named capture, so the tree mapper strips those
  capture-only nodes (`decapture`) and unwraps the `definition`
  shorthand's key capture before mapping — the profile model and every
  label are unchanged.
- The YAML-realization loader uses `serde_yaml_ng` 0.10 — the maintained
  fork of the deprecated `serde_yaml` 0.9.34+deprecated — through the
  dependency rename in `Cargo.toml` (`serde_yaml = { package =
  "serde_yaml_ng", version = "0.10" }`); the loader's behaviour and the
  validation surface are unchanged (kaleidl/kaleidl-rs#97).
- The wasm core's npm distribution is the bare `kaleidl` package
  (kaleidl/kaleidl-ts), as its `kaleidl/wasm` export
  (kaleidl/kaleidl-rs#79): the separate `kaleidl-wasm` npm package and
  the `release-wasm` workflow are retired — the CI `wasm` job still
  uploads the `wasm/pkg` directory as the `kaleidl-wasm-pkg` artifact
  the site and the testsuite consume.
- Relabel cost follows the labels that move (kaleidl/kaleidl-rs#91): each
  plan entry carries its counter key (built once, not per lookup), an
  entry whose position did not move keeps its sequence value (no
  re-evaluation), an entry whose parent path did not move is not rebuilt,
  and the outputs are rebuilt by moving the unchanged `Label` objects
  out of the previous result (the id-keyed maps drop only the removed
  ids and insert the moved ones). `render_entry` reports whether a
  rendered form changed, so the `%parent` propagation no longer
  snapshots every global. On the 200-clause synthetic standard
  (`bench --relabel`): a subclause appended to one clause (only the
  subtree changes) is several times cheaper than a full label; a figure
  appended (every later figure renumbers) less so; a clause inserted at
  the root (every later label moves) costs about the same as a full walk.
- The parsed label catalog is shared per engine (kaleidl/kaleidl-rs#96):
  `{key}` tokens resolved the catalog per token per element before, which
  rebuilt and re-parsed the whole vocabulary every time — the engine now
  parses it once on first use (`Engine::catalog`) and every render shares
  it, across `label` calls; `render` and `resolve_message` parse once per
  call. The `bench` bin on the ISO/IEC golden tree: 264 → 186 µs engine +
  label (−30 %); on the 157-element i18n-sota tree 1176–1348 → 764–847 µs
  (−38 %), on a loaded machine. The TypeScript port carries the same
  memoization of its catalog bundle.

### Added

- Incremental relabel (kaleidl/kaleidl-rs#91, core): `Engine::relabel(path,
  subtree)` re-labels one replaced subtree from the checkpoint the last
  `label` (or `relabel`) left — the subtree is planned from the counters
  as they stood at its entry, the counters are replayed over the entries
  after it, and only the entries whose counters, hierarchical path,
  carrier label or key count changed are rendered again;
  `Engine::checkpoint()` exposes the plan keyed by element path and the
  counter state of the last run. The walk keys its ancestors by address
  (a real element's or the snapshot's), so a relabel needs no `&Element`
  for the unchanged part of the tree. `tests/relabel.rs` checks that
  `relabel` equals a full `label` of the edited tree — labels, the
  document-order result and the manifest — for every subtree of fifteen
  vector sets, three edits each, and chained relabels. Bindings (Ruby,
  Python, TypeScript), the LSP and playground consumers and the fuzzer's
  `--relabel` mode follow.
- The wasm npm package (kaleidl/kaleidl-rs#79): `wasm/npm-package.json`
  is the manifest of the generated `wasm/pkg` directory (name
  `kaleidl-wasm`, ESM entry `kaleidl_wasm.js`, types
  `kaleidl_wasm.d.ts`, the `.wasm` beside them), with the crate's version
  written in by CI; the new `release-wasm` workflow publishes it to npm
  via Trusted Publishing (the npm package registers this repo and the
  workflow as its trusted publisher).
- The compiled-profile cache in the wasm crate (kaleidl/kaleidl-rs#92):
  `compile_profile(profile_source)` writes the `kaleidl-profile-compiled/1`
  envelope and `label_compiled` / `manifest_compiled` label from it without
  the grammar — a browser compiles once and labels every document or edit
  from the compiled text. Tested natively: the compiled labels and manifest
  equal the source's; a foreign tag is refused.
- Compiled profiles (kaleidl/kaleidl-rs#86, first step):
  `profile_to_compiled(&Profile)` writes the cache form — a compact JSON
  envelope, `kaleidl-profile-compiled/1` beside the instance list — and
  `load_profile_compiled(bytes)` restores the identical `Profile`
  without the grammar, refusing an unknown schema tag and anything the
  loaders refuse. `Profile` and `Instance` now derive `Serialize`. The
  `bench` bin gains a "compiled load" column: about 100× faster than the
  LML load on the ISO/IEC profile (161 µs vs 16.7 ms), 8× faster than
  YAML (1.3 ms). `tests/compiled_profile.rs` round-trips every vector
  profile in both realizations, labels the golden tree from a compiled
  profile byte-exact, and pins the rejections.
- Explainable labels (kaleidl/kaleidl-rs#85): `Label::manifest()` — one
  label's full record as JSON (`assignment` (the gem's `value`),
  `reference`, `hierarchical` (the ancestor-chain path), `sequence_value`,
  `position` (1-based among like-labeled siblings) and `labeller_id`,
  null when absent) — and `Result::manifest()` / `Result::manifest_json()`
  — every labeled element's record keyed by element id, in document
  order. The `manifest` bin prints the latter
  (`manifest <profile.lml|profile.yaml> <document.json> [labels.json]`),
  and the `kaleidl-wasm` crate exposes it as
  `manifest(profile, document_json, labels_json?)` beside `label`. The
  Ruby CLI's `kaleidl label --format manifest` prints the same entries.
- `wasm/` — the `kaleidl-wasm` crate (kaleidl/kaleidl-rs#79, first
  step): wasm-bindgen bindings over the core — `version()`,
  `label(profile, document_json, labels_json?)` returning the labels
  map JSON keyed by element id (`{assignment, reference}`),
  `manifest(...)` (above) and
  `profile_to_lml(profile)` — with the profile source given as LML or
  the YAML realization. The JSON helpers are plain Rust, tested natively
  against the golden-tree and `-fr` vectors; CI builds the crate for
  `wasm32-unknown-unknown`. The npm package, the site integration and
  the testsuite fuzz runtime row follow. The CI `wasm` job also
  generates the npm package (wasm-bindgen `--target web` → `wasm/pkg/`,
  artifact `kaleidl-wasm-pkg`; see `wasm/README.md`).
- `bench` bin (kaleidl/kaleidl-rs#78): times the testsuite vectors —
  YAML realization load, LML realization load (the parsanol grammar),
  `Engine::new` + `label` on a fresh engine, and the whole YAML / LML
  paths — and prints one Markdown table of mean microseconds per run
  (`bench [--iterations N] [--filter SUBSTRING]`, no extra
  dependencies).
- `profile_to_lml` / `write_instance`: the LML serializer (the inverse of
  `load_lml`) — canonical `instance Name < Type { ... }` headers,
  `ref:(Name)` references, quoted strings, integers, arrays, inline blocks
  and prose `definition` blocks. Serialization preserves property order
  (`serde_json` `preserve_order`), matching kaleidl-ts `profileToLml` and
  the pure-Ruby `Kaleidl::Profile#to_lml`.

### Changed

- Dependency floors raised: `rhoella` 0.3.63 and `parsanol` 1.8.20 (the
  current published versions; the lock resolves them).
- CI: `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`
  join `cargo test`; the tree is rustfmt-clean. Least-privilege
  `permissions`, per-PR concurrency and a serialized release group, plus a
  Dependabot config (github-actions + cargo).

## [0.1.25] - 2026-12-22

### Changed

- Version aligned to the fleet-wide 0.1.25 line (no functional change;
  the release carries Ractor support in the Ruby runtimes and the Ruby
  4.1 CI matrices).

## [0.1.24] - 2026-12-22

### Changed

- Version aligned to the fleet-wide 0.1.24 line (no functional change;
  the release carries the kaleidl-py parsanol 1.8.19.1 requirement bump).

## [0.1.23] - 2026-12-22

### Changed

- Version aligned to the fleet-wide 0.1.23 line (no functional change;
  the LML profile serializer shipped in the TypeScript port and the Ruby
  reference).

## [0.1.22] - 2026-12-20

### Changed

- The sealed LML grammar artifact is re-vendored from the parsanol/grammars
  `ladl` flavor (the MN 112 LADL labeling-profile realization; the old
  `lml` flavor name collided with LutaML): grammar `Ladl`, compiled with
  parsanol 1.8.18.2, artifact
  `sha256:96883b51d784aafc914a7cc1cfe0e5635382946a8ad27c972eb4370e5cb1d479`.
  The LML tree mapper reads the `definition_text` body of definition prose
  blocks and skips the comment captures the artifact now carries.

## [0.1.21] - 2026-12-19

### Changed

- Vectors at kaleidl-testsuite v0.1.9 (the `isa_syntax_label_style`
  profile pair); CI pins `TESTSUITE_REF` v0.1.9.

### Added

- `Labeller.parent_separator`: the separator between the parent's
  hierarchical path and this labeller's own value, overriding the
  parent's `hierarchical_separator` (default unchanged). A figure
  labeller declares `"-"` so that a subfigure chains from "1-1"
  ("1-1-1") while subclauses stay "1.1".
- The sealed LML grammar allows whitespace and comments around the
  `ref:` reference tokens (`ref : (Name)`), matching the pure-Ruby
  parser; the artifact is re-vendored from parsanol/grammars
  (`sha256:7d625758c84aee2c7357db189153961b60463e6bbb96d52124f1c88cf4883120`).
- The sealed LML grammar accepts integer array items (`values = [1, -2]`),
  matching the pure-Ruby parser; the artifact is re-vendored from
  parsanol/grammars
  (`sha256:da23b858e9fca5c71f1a949d25e6aa19e1d80625d380d7e14a60b2f58a14fa7e`).
- The sealed LML grammar restricts the `definition` shorthand to the
  `definition` key and accepts `definition = "..."` as an ordinary
  assignment; the artifact is re-vendored from parsanol/grammars
  (`sha256:9ee1ece53ac8b405c6f21fa2c801a976ebcfefbbb46003a2ffbab5cb5d4c9048`).
- The sealed LML grammar accepts negative integers (descending sequence
  `increment`, negative condition thresholds), matching the pure-Ruby
  parser; the artifact is re-vendored from parsanol/grammars
  (`sha256:372daf421d08a663a0e987578ef1c80b8b0f44b7553a119aa27f568b7f89c583`).
- The sealed LML grammar artifact accepts the lutaml-lml `isa Type;`
  body statement form alongside the MN 112 headers; the LML loader maps
  the body `isa` to the instance type (a header `< Type` takes
  precedence, the last `isa` wins).
- `Labeller.hierarchical_separator` (MN 112 "Hierarchical paths"): the
  separator written between this labeller's value and a descendant
  element's value when the hierarchical path extends it (default ".").
  A lettered-part scheme declares `" "` and gets "A 1", "A 1.1" — the
  mixed ancestor join of metanorma-bsh#21.
- The `%h` template placeholder: the element's hierarchical path, as
  carried in `Label.hierarchical`.
- `Profile::style`, `Profile::element` and `Profile::label` typed lookups
  (the gem's Profile tables over LabelStyle, ContentElement and Label
  instances).
- `Resolver` parity with the gem: it validates the LabelStyle reference
  lists and each labeller's context, and exposes `context_name`,
  `contexts_with_parent`, `contexts_named`, `lookup_sequence`,
  `sequence_value`, `descendant_labeller` and `parent_labeller_name`.
- `Label.content_element` carries the id of the labeled element (the
  gem's `content_element`), beside the Result identity lookup.
- `Engine::new` accepts a loaded `Profile` or an existing `Resolver`
  (`IntoResolver`), `Engine::resolved()` exposes the resolver, and
  `Element::label_context()` aliases the `context` field.
- Built-in sequences, labeling formats and the default label vocabulary
  load from the shared `builtins.json` SSOT (mn112-builtins/1) instead
  of hard-coded tables; `builtin_sequence`, `format_number` and the
  renderer's vocabulary read the configuration.

- MN 112 "Validation" is enforced by `load_yaml` and `load_lml`: a wrong
  schema or missing/extra keys, duplicate instance names, unknown model
  types, malformed or unresolved `{ref:}` references, YAML aliases or
  custom tags, and repeated mapping keys are rejected with the gem's
  ParseError/ResolutionError taxonomy.

## [0.1.18] - 2026-12-15

### Changed

- The label catalog layer is the **rhoella engine** (metanorma/
  fluent-min, the fleet's l10n layer): Fluent selector expressions
  resolve through rhoella — exact matches first, then the **CLDR
  cardinal plural category** of an integer value under the catalog's
  reserved `_locale` entry (default `"en"`, metanorma/docs#28), then
  the default arm. The hand-rolled CLDR tables (`src/plural.rs`) and
  the pattern scanners are deleted; the reference sets read rhoella's
  parse (`Message#references`). The plural tables come from the sealed
  `rhoella-cldr` data package (`RHOELLA_CLDR_DATA` /
  `rhoella::cldr_data::set_data_dir`); a selector that needs a
  category without the data fails loudly.
- The catalog nesting bound counts from the entry pattern again: a
  six-message chain renders, a seventh refuses (the contract the
  nesting-boundary vectors pin; the rhoella delegation had reset the
  count per resolution).

## [0.1.15] - 2026-12-13

### Changed

- Fluent catalog resolution aligned across the fleet
  (metanorma/docs#25): an unknown variable renders as its own sigil
  literal `{$name}` (Fluent's soft fallback, as rhoella's `format_var`
  renders it) instead of `{name}`; the labeller variables `n`, `pn`,
  `parent` and `self` stay always-bound — a binding whose labeller
  value is absent renders empty.

### Fixed

- `cargo clippy --all-targets` is clean under `-D warnings`
  (needless lifetime, `while_let_loop`, `map_flatten`) (#30).

## [0.1.14] - 2026-12-12

### Added

- `ChineseLedgerFinancialNumericSequence`, the financial-instrument
  form of the Chinese ledger numerals (metanorma/docs#23): the tens
  position carries its unit — 10 壹拾, 11 壹拾壹, 110 壹佰壹拾 — and an
  empty position reads 零 — 105 壹佰零伍, 1010 壹仟零壹拾 — per the
  accounting rule 壹拾几的"壹"不得省略. The shared `CjkGrammar`
  composer gained `mandatory_unit_on_tens` and `zero_on_empty_position`
  and composes over 10^4 groups (万, 亿) (#27).
- The ledger-financial vector set (`chinese_ledger_financial_label_style`
  over `ledger-financial-tree.json`), pinned from
  [kaleidl/kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite)
  at v0.1.4 and wired into the golden parity suite (#29).

### Fixed

- A panic at ≥ 10000: the 万/亿 group lift indexed past the marker
  slice on every CJK form; groups above the last marker now repeat it,
  as the additive traditions repeat their largest letter (#27).

## [0.1.12] - 2026-12-12

### Added

- The fourteen amended built-in sequences, covering the MN 112
  amendments (metanorma/docs#16, metanorma/docs#17): the enclosed
  numerals (`circled`, `parenthesized`, `cjk_circled`), the positional
  numeral systems (`thai`, `devanagari`, `bengali`, `khmer`, `lao`,
  `myanmar`, `extended_arabic`), the additive letter-numeral traditions
  (`armenian`, `georgian`, `ethiopic`) and the alteration-resistant
  Chinese `chinese_ledger` numerals. Each is reachable both by its
  sequence name and by its MN 112 `...NumericSequence` class name, and
  falls back to a decimal rendering past its traditional range (#25).
- The numerals-2 vector set (`numerals_2_label_style` over
  `numerals-2-tree.json`), pinned from
  [kaleidl/kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite)
  at v0.1.3.

## [0.1.11] - 2026-12-11

### Added

- `Element::number`: an explicit number the host sets on an element
  (an author's `number="3bis"` or `number="0"`). The engine uses it
  verbatim as the sequence value and chains it into the descendants'
  hierarchical labels. An all-digit number also moves that element's
  counter, so the next sibling follows on from it ("0" then 1, "10"
  then 11); any other value leaves the counter alone. No other counter
  changes, and template conditions count the element (#19).
- CRLF normalization of profile input: `.lml` profiles with Windows
  line endings parse the same as their LF form (#20).

### Changed

- Version aligned to the fleet line.
- The vendored vectors and the CI pin now come from
  [kaleidl/kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite)
  at v0.1.2 (engine-verified against kaleidl/kaleidl-rs @ b1fb5d8),
  adding the explicit-number set.

## [0.1.10] - 2026-12-10

### Added

- The conformance tools as bins: `gen_vectors`, `check_realization`
  and `coverage` — the core is the fleet's conformance implementation,
  and the testsuite's expected maps regenerate from these bins.

## [0.1.9] - 2026-12-10

### Changed

- Version aligned to the fleet-wide 0.1.9 line (no functional change
  since 0.1.3 beyond what is already listed below).

## [0.1.3] - 2026-12-09

### Added

- The deep API surface: `Result` and `Label` expose their fields
  (assignment value, hierarchical reference, sequence spot checks),
  profile lookups resolve labellers/templates/sequences/contexts by
  name, and `Element` gained child construction and depth-first
  iteration over the labeled tree (PR #9).
- The magnus Ruby extension (`Kaleidl::Native` in the `kaleidl-ruby`
  gem) and the PyO3 Python module (`kaleidl_python`): both native
  runtimes link the same engine crate and pass the same conformance
  vectors (PR #10). The Python native distribution ships as
  `kaleidl-native` (PR #11).
- New conformance sets from testsuite v0.1.1 wired into the golden
  parity suite: the sequence zoo coverage profile
  (`sequence_zoo_label_style.yaml` over `zoo-tree.json`), the GB/T
  1.1—2020 profile (`gb_2020_label_style.yaml` over `gb-tree.json` and
  `gb-terms-tree.json`), and the JIS Z 8301:2019 profile
  (`jis_2019_label_style.yaml` over `jis-tree.json`).

### Changed

- The vendored vectors and the CI pin now come from
  [kaleidl/kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite)
  at v0.1.1 (engine-verified against kaleidl/kaleidl @ 49bfcd4);
  `TESTSUITE_REF` re-pinned to match.
- Bindings live in the language runtime repos (kaleidl-ruby magnus
  gem, kaleidl-py PyO3 build).

## [0.1.2] - 2026-11-30

### Added

- LML profile loading through the sealed parsanol `lml` artifact:
  `load_lml` / `load_lml_file` parse the textual MN 112 realization
  (checksum-verified, vendored as `src/lml-artifact.json`) and map to
  the engine's `Profile`, reproducing the golden, multi-annex and
  conditional-template vectors exactly as the YAML path does
  (`tests/lml_parity.rs`).

### Changed

- The conformance vectors and pin now come from
  [kaleidl/kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite)
  at v0.1.0.

## [0.1.1] - 2026-11-29

### Added

- MN 112 labeling engine: association-chain resolution through the
  labeller parent chain with element-type fallback, carrier-scoped
  counters restarted per hierarchical scope, conditional template
  selection, and assignment/reference label forms.
- Full sequence model: profile-declared numeric sequence instances
  (initial value, increment, cycle length, base sequences),
  character-sequence expansion rules, and the builtin registry
  (arabic-indic, East-Asian, Cyrillic, Greek, Hebrew).
- Fluent label catalogs: catalog values are message patterns with
  `{ $var }` placeables and bounded `{ message }` references; language
  selection is catalog selection.
- Golden-tree parity suite (`tests/golden_parity.rs`) green across the
  full vector set: golden tree, multi-annex restart, list levels,
  vocabulary runs, the MN 112-A worked profile, and the sequence-model
  set.
- CI gate that re-verifies the vendored vectors against the pinned
  testsuite ref before running the suite.
- Trusted Publishing (OIDC) release workflow for crates.io.

### Changed

- Published as the `kaleidl` crate (MIT licensed) after the bare
  `ladl` name was dropped.

### Fixed

- CI workflow never started: GitHub Actions rejected the file because
  the `on:` trigger block was missing.
