# ladl-rs

MN 112 labeling engine — Rust port of the Ruby
[ladl](https://github.com/metanorma/ladl) reference.

Conformance contract: [metanorma/ladl-testsuite](https://github.com/metanorma/ladl-testsuite)
(vendored under `vectors/`). The golden-tree parity test
(`tests/golden_parity.rs`) is the acceptance target: the engine must
reproduce the reference label map exactly.

## Status

Initial port — engine implementation in progress against the golden
vectors. See the Ruby reference (`ladl` `Runtime::Engine`) for the
association-chain model the port follows.
