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

The repo is a Cargo workspace: the root stays the `kaleidl` core
crate, and two thin binding crates consume it (zero labeling logic —
they only convert between host values and the core's data model and
raise the core's typed errors as host exceptions). Both expose the
same surface — profile loading (`load_profile(path)`,
`load_yaml(source)`, `load_lml(source)`), `Engine.label` /
`label(profile, tree, labels=None)`, `sequence_value`,
`lookup_sequence`, `version` — and both release as runtime 0.1.1
(fleet scheme: engine MAJOR.MINOR 0.1 + runtime increment 1).

**Ruby** — `bindings/ruby/` (gem `kaleidl-ruby` 0.1.1), a
[magnus](https://crates.io/crates/magnus) extension exposing
`Kaleidl::Native`, packaged as a standard rb-sys gem: the extension
crate lives at `ext/kaleidl_ruby/` (`cdylib`), the `Rakefile` carries
the rb-sys compile task, and `gem install kaleidl-ruby` compiles it.

```sh
# build/test the extension (needs a Ruby toolchain with headers)
cargo test -p kaleidl_ruby_gem
# or, as a gem
cd bindings/ruby && gem install rake rb_sys && rake compile
```

**Python** — `bindings/python/` (package `kaleidl-native` 0.1.1), a
[PyO3](https://crates.io/crates/pyo3) module built with
[maturin](https://www.maturin.rs) (`module-name = "kaleidl"`).

```sh
# build/test the module (links the local python3 dev environment)
cargo test -p kaleidl_python
# or, as a wheel
cd bindings/python && pip install maturin && maturin develop
```

Releases: dispatch the `release-ruby.yml` workflow (gem `kaleidl-ruby` → rubygems.org)
or the `release-python.yml` workflow (wheel `kaleidl-native` → PyPI); both publish
via Trusted Publishing (OIDC, `id-token: write`) — no API-token secrets.
