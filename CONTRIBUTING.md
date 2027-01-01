# Contributing to kaleidl-rs

This crate is the kaleidl core: the MN 112 (LADL) labeling engine, and
the conformance reference every runtime in the fleet is checked against.

## Where behavior changes start

A change to labeling behavior lands here first, together with the vectors
that pin it, and then flows out to the runtimes —
[kaleidl-ruby](https://github.com/kaleidl/kaleidl-ruby),
[kaleidl-py](https://github.com/kaleidl/kaleidl-py),
[kaleidl-ts](https://github.com/kaleidl/kaleidl-ts). Those are ports of
this engine, so a fix written in a port is a fleet divergence until it
exists here. The core ships no bindings; each runtime owns its own.

## Development

```sh
cargo test                        # the suite, including vector parity
cargo test --features tools       # also the tests that drive the dev bins
cargo test golden_parity          # one target
```

`cargo install kaleidl` installs only the `kaleidl` CLI. The developer
bins are behind the `tools` feature; three of them carry the shared
vectors:

```sh
cargo run --features tools --bin gen_vectors -- <profile.lml|profile.yaml> <document.json> <out.json> [labels.json]
cargo run --features tools --bin check_realization -- <profile.lml> <profile.yaml>   # LML/YAML equivalence
cargo run --features tools --bin coverage -- <profile.yaml> <documents-dir>         # unused labellers
```

`cargo build --release --bins --features tools` builds all eight bins.
`gen_vectors` is the generation authority for the shared expected maps;
`check_realization` enforces that an LML profile and its YAML realization
derive identical instance data.

The MSRV is declared as `rust-version` in `Cargo.toml` and checked by the
`msrv` CI job; the core builds and its suite passes on macOS and Windows
as well as Linux.

`vectors/` is a vendored snapshot of the testsuite at a pinned tag; CI
diffs it against that tag (`TESTSUITE_REF` in `.github/workflows/ci.yml`).
Never hand-edit it: re-vendor, and bump the pin deliberately.

## Releases

The fleet shares one version number across the core crate and the
runtimes; the maintainer sets the number and bumps `Cargo.toml`,
`wasm/Cargo.toml`, `c-abi/Cargo.toml` and `CITATION.cff` in a PR together
with the changelog entry (the wasm and c-abi crates track the core
release, kaleidl/kaleidl-rs#157 and kaleidl/kaleidl-rs#180; the core's
`tests/version_lockstep.rs` fails if the three manifests disagree, and
`docs/ossf-best-practices.md` carries the current version). Never pick a
version number unasked.

Publishing goes through the `release` workflow (`workflow_dispatch`),
which publishes the crate version to crates.io via Trusted Publishing,
then creates the annotated `v<version>` and `bindings/go/v<version>`
tags on the release commit and the GitHub Release with the CHANGELOG
section for the version, and calls `binaries.yml` to attach the prebuilt
CLI, WASI and C ABI assets. Never publish by hand.

**GITHUB_TOKEN event chaining.** Tags, releases and pushes created with
the workflow's `GITHUB_TOKEN` do not trigger other workflows. After a
release, dispatch `docker.yml` (the multi-arch image) and `sbom.yml`
(the SBOM artifact) by hand — their `release`/`push: tags` triggers will
not fire. To backfill tags, notes and assets for an already-published
release without re-running docker or the SBOM (a backfill must not
rebuild an already-published image digest), dispatch `release-notes.yml`
with `tag` (and `target` — the release commit — when the tag does not
exist yet); it creates the missing tags and the GitHub Release, then
calls `binaries.yml`.

## Shared examples

Profiles and worked documents live in
[kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite),
published as `v`-prefixed tags. The flow runs one way: this crate's bins
generate and verify the expected maps, the testsuite publishes the
snapshot, every runtime vendors it. See the
[testsuite README](https://github.com/kaleidl/kaleidl-testsuite#sync).

## Docs

The guide and the playground live on
[www.kaleidl.org](https://www.kaleidl.org) — that repository is the
documentation. Keep the README here short and link there.

## Pull requests

- Every change arrives as a pull request; nothing lands on `main` by
  direct commit.
- CI must be green before merge.
- Keep a pull request to one concern — a behavior change carries its
  vectors and its changelog entry in the same pull request.
- Commits carry their human author only — no tool attribution trailers.

## Code of Conduct

Participation in this project is governed by the [Code of Conduct](CODE_OF_CONDUCT.md).
Report unacceptable behavior to open.source@ribose.com.

## Issues and discussions

Use the issue templates for bug reports, feature requests and
conformance-vector proposals. Questions and ideas are welcome in
[Discussions](https://github.com/kaleidl/kaleidl-rs/discussions).
