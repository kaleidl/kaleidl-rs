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
