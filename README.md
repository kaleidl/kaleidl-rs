# ladl-rs

MN 112 labeling engine — Rust port of the Ruby
[ladl](https://github.com/metanorma/ladl) reference.

Conformance contract: [metanorma/ladl-testsuite](https://github.com/metanorma/ladl-testsuite)
(vendored under `vectors/`). The golden-tree parity test
(`tests/golden_parity.rs`) is the acceptance target: the engine must
reproduce the reference label map exactly.

## Status

Golden parity GREEN — `cargo test` reproduces the reference label map
exactly (all 17 elements, assignment + reference forms). The engine
mirrors the Python port (`metanorma/ladl-py`) line for line: context
chains, labeller parent chain, per-labeller counters, conditional
template selection, and the ISO reference rule.
