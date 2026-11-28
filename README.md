# ladl-rs

MN 112 labeling engine — Rust port of the Ruby
[ladl](https://github.com/metanorma/ladl) reference.

Conformance contract: [metanorma/ladl-testsuite](https://github.com/metanorma/ladl-testsuite)
(vendored under `vectors/`). The golden-tree parity test
(`tests/golden_parity.rs`) is the acceptance target: the engine must
reproduce the reference label map exactly.

## Status

Golden parity GREEN across the full testsuite — `cargo test` reproduces
the reference label maps exactly for every vector set (golden tree,
multi-annex restart, list levels, vocabulary runs). The engine mirrors
`Ladl::Runtime::Engine` faithfully: association-chain resolution,
carrier-scoped counters restarted per hierarchical scope, labeller
parent chain with element-type fallback, conditional template
selection, and `{key}` vocabulary tokens with the English default
fallback plus host i18n tables.
