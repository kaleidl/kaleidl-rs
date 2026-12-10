# kaleidl-rs

MN 112 labeling engine — Rust port of the Ruby
[kaleidl](https://github.com/kaleidl/kaleidl) reference.

Conformance contract: [kaleidl/kaleidl-testsuite](https://github.com/kaleidl/kaleidl-testsuite)
(vendored under `vectors/`). The golden-tree parity test
(`tests/golden_parity.rs`) is the acceptance target: the engine must
reproduce the reference label map exactly.

## Status

Golden parity GREEN across the full testsuite — `cargo test` reproduces
the reference label maps exactly for every vector set (golden tree,
multi-annex restart, list levels, vocabulary runs, the MN 112-A worked
profile, and the sequence-model set). The engine mirrors
`Ladl::Runtime::Engine` faithfully: association-chain resolution,
carrier-scoped counters restarted per hierarchical scope, labeller
parent chain with element-type fallback, conditional template
selection, `{key}` vocabulary tokens with the English default
fallback plus host i18n tables, and the full sequence model
(profile-declared NumericSequence instances with initial value,
increment, cycle length and base sequences; CharacterSequence
expansion rules; the builtin registry incl. arabic-indic, East-Asian,
Cyrillic, Greek and Hebrew sequences).

## Bindings

This repo is the core crate only. The language runtimes live in their
own repos — [kaleidl/kaleidl-ruby](https://github.com/kaleidl/kaleidl-ruby)
([magnus](https://crates.io/crates/magnus)) and
[kaleidl/kaleidl-py](https://github.com/kaleidl/kaleidl-py)
([PyO3](https://crates.io/crates/pyo3)) — both thin FFI shells over
this core.

## Conformance tools

Per the owner directive (2026-12-10), this crate is the fleet's
conformance implementation: the Ruby reference's generation flow is
superseded, and the expected label maps regenerate from the bins below
(the testsuite's `tools/*.rb` scripts are legacy). Each bin mirrors its
Ruby original's CLI exactly; the vendored `vectors/` maps are the byte
oracle — all 13 vector sets regenerate byte-identically.

- `gen_vectors` — runs the engine over a vector document and writes
  the expected labels map (`{ "<id>": { "assignment", "reference" } }`,
  `JSON.pretty_generate` byte format).

  ```
  cargo run --bin gen_vectors -- vectors/profiles/iso_iec_label_style.yaml \
      vectors/documents/golden-tree.json /tmp/golden-out.json
  # optional host i18n vocabulary:
  cargo run --bin gen_vectors -- vectors/profiles/vocab-label-style.yaml \
      vectors/documents/vocab-tree.json /tmp/vocab-fr.json \
      vectors/documents/labels-fr.json
  ```

- `check_realization` — loads the LML and YAML realizations of a
  profile and deep-compares the derived instance data (projected the
  way the gem models normalize: single-ref collections and model
  defaults). Prints `EQUIVALENT` (exit 0) or the differing keys plus
  `NOT EQUIVALENT` (exit 1).

  ```
  cargo run --bin check_realization -- \
      vectors/profiles/iso_iec_label_style.lml \
      vectors/profiles/iso_iec_label_style.yaml
  ```

- `coverage` — walks a directory of vector documents the way the
  engine resolves labellers and reports the declared labellers and
  profile-declared sequences never exercised (`UNUSED` lines).

  ```
  cargo run --bin coverage -- vectors/profiles/gb_2020_label_style.yaml \
      <documents-dir>
  ```

