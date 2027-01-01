# AGENTS.md

Repository guide for coding agents working in **kaleidl-rs**, the Rust core of
Kaleidl and the conformance reference for MN 112 (the published document
labeling specification, LADL). Read this file and `CONTRIBUTING.md` first.

## What this repository is

- The core crate `kaleidl` on crates.io: the MN 112 (LADL) engine every other
  runtime is checked against. Its `gen_vectors`, `check_realization` and
  `coverage` bins generate and verify the shared conformance vectors.
- **Changes to labeling behavior land here first**, with the vectors that pin
  them, then flow out: this repo → `kaleidl-testsuite` (the published
  snapshot) → the runtime ports (`kaleidl-ruby`, `kaleidl-py`,
  `kaleidl-ts`). A label that differs from the core is a conformance failure,
  not a feature.
- The core ships no bindings; each runtime owns its own. `wasm/`
  (wasm-bindgen), `c-abi/` (a stable C ABI crate) and `bindings/` (Java FFM,
  Go cgo, .NET P/Invoke) are separate, unpublished packages here.
- The fleet uses patch versions; the `wasm/` crate version tracks the core
  release.

## Layout

| Path | What lives there |
| --- | --- |
| `src/lib.rs`, `src/lint.rs`, `src/diagnostics.rs`, `src/lml.rs`, `src/catalogue.rs` | Public API (`Engine`, `Element`, `Result`, `Label`, `Session`); lint and Precono diagnostics; LML parser/writer; embedded convention and flavor catalogues |
| `src/bin/` | The `kaleidl` CLI and, behind the `tools` feature, the `gen_vectors`, `check_realization`, `coverage`, `manifest`, `bench`, `relabel`, `lint` bins |
| `tests/`, `examples/` | Integration tests (including `golden_parity.rs`); `quickstart.rs`, `flatten.rs` |
| `vectors/` | Vendored snapshot of kaleidl-testsuite at `TESTSUITE_REF` — never hand-edit |
| `wasm/`, `c-abi/`, `bindings/` | The wasm crate (`wasm/pkg` is build output), the C ABI crate and header, Java/Go/.NET bindings |
| `fuzz/`, `docs/` | cargo-fuzz targets `lml`, `yaml`, `label`; `docs/ossf-best-practices.md` |

## Build and test

Stable Rust toolchain. Fluent selectors need the sealed `rhoella-cldr` data;
clone it and point `RHOELLA_CLDR_DATA` at its `data` directory.

```sh
git clone --depth 1 https://github.com/rhoella/rhoella-cldr.git
export RHOELLA_CLDR_DATA="$PWD/rhoella-cldr/data"
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo test                 # the suite, including vector parity
cargo test --features tools # also the dev-bin tests
cargo test golden_parity   # one target
cargo run --example quickstart
```

`cargo install kaleidl` installs only the `kaleidl` CLI: the dev bins
are behind the `tools` feature (`cargo build --release --bins --features
tools` builds all eight). The declared MSRV (`rust-version` in
Cargo.toml) is built and tested by the `msrv` CI job; `ci.yml` runs the
suite on Linux, macOS and Windows.

Sub-crates and extra gates (as `.github/workflows/ci.yml` and `fuzz.yml` run them):

```sh
cargo test --manifest-path wasm/Cargo.toml
cargo build --manifest-path wasm/Cargo.toml --release --target wasm32-unknown-unknown
cargo test --manifest-path c-abi/Cargo.toml
cargo build --target wasm32-wasip1 --bin kaleidl                  # WASI CLI
cargo install cargo-fuzz && cd fuzz && cargo +nightly fuzz run lml|yaml|label
```

Vector authority — expected maps are regenerated with these bins, never by hand:

```sh
cargo run --features tools --bin gen_vectors -- <profile.lml|profile.yaml> <document.json> <out.json> [labels.json]
cargo run --features tools --bin check_realization -- <profile.lml> <profile.yaml>
cargo run --features tools --bin coverage -- <profile.yaml> <documents-dir>
```

## Conventions

### Vendored and generated files — never hand-edit

- `vectors/` is a vendored snapshot of kaleidl-testsuite at `TESTSUITE_REF`
  (`.github/workflows/ci.yml`); CI clones the testsuite at that tag and runs
  `diff -r vectors kaleidl-testsuite/vectors`. Re-vendor and bump the pin.
- `src/builtins.json`, `src/conventions.json`, `src/flavors.json` are
  vendored verbatim from kaleidl-testsuite `data/`; `src/lml-artifact.json`
  is the sealed parsanol LML grammar artifact. Re-copy/re-vendor, never edit.
  `wasm/pkg/` and `fuzz/target/` are build output.
- `gen_vectors` is the generation authority for the shared expected maps;
  `check_realization` enforces that an LML profile and its YAML realization
  derive identical instance data. LML is the single source of truth.

### Version sync and releases

- Patch versions on the core line: the maintainer sets the number and bumps
  `Cargo.toml`, `wasm/Cargo.toml`, `c-abi/Cargo.toml`, `CITATION.cff` and
  `docs/ossf-best-practices.md` in a PR together with the changelog entry;
  `tests/version_lockstep.rs` fails if the three crate manifests disagree.
  Never pick a version number unasked.
- Publishing goes through the `release` workflow (`workflow_dispatch`),
  crates.io Trusted Publishing; it refuses a version already on the registry.
  It then tags `v<version>` (and `bindings/go/v<version>`), creates the
  GitHub Release with the CHANGELOG section, and calls `binaries.yml` for
  the prebuilt CLI/WASI/C ABI assets. Because `GITHUB_TOKEN`-created events
  do not trigger other workflows, dispatch `docker.yml` and `sbom.yml` by
  hand after a release; `release-notes.yml` backfills tags, notes and
  assets for an existing release without firing them. Never publish by
  hand.

### Commits and pull requests

- Commit style: imperative subject with a type prefix (`feat:`, `fix:`,
  `docs:`, `chore:`, `release:`) and the issue reference, e.g.
  `fix: ... (kaleidl/kaleidl-rs#NNN)`. Match `git log --oneline` precedent.
- **No AI attribution.** Commits carry the human author only: no
  `Co-authored-by:` trailers for tools or agents, no "Generated with ..."
  footers, no invented bot identities.
- **Stage explicitly.** Always `git add <explicit paths>`; never `git add -A`,
  `git add .` or `git add -u`. Check `git diff --cached --name-only` before
  committing; no `.claude/` path, worktree or local note may be staged.
- **Pull requests only.** Never commit to `main`, never push to `main`, never
  push tags, never merge a PR. Branch from `main`, push, open a PR; CI green.
- Never delete source files you did not create; flag them instead. Every
  public method and behavioral edge case gets a test; assert behavior.
- Dependencies stay deliberately few (`serde`, `serde_json`, `serde_yaml`
  — the `yaml_serde` package — `parsanol`, `rhoella`, `precono`); do not
  add one unless the task requires it. The YAML backend is `yaml_serde`
  (safe `libyaml-rs`; `serde_yaml_ng`/`unsafe-libyaml` are gone,
  kaleidl/kaleidl-rs#179). Dependency floors move with the release wave.
- **Where to change what** — engine: `src/lib.rs`; CLI: `src/bin/kaleidl.rs` +
  `README.md`; lint: `src/lint.rs`, `src/diagnostics.rs`; LML: `src/lml.rs`;
  catalogues: `src/catalogue.rs`; wasm/C ABI/bindings: `wasm/`, `c-abi/`,
  `bindings/`. Tests mirror the module under `tests/`.

## References

- [CONTRIBUTING.md](CONTRIBUTING.md) · [SECURITY.md](SECURITY.md) (private
  vulnerability reporting) · [kaleidl.org](https://www.kaleidl.org)
- MN 112 (LADL), the published specification: https://metanorma.github.io/docs/documents/112/document.html
- [kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite) — `RUNTIME-CONTRACT.md` is normative for the vector contract.
