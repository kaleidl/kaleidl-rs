# Changelog

All notable changes to this project are documented in this file.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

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
