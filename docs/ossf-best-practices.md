# OpenSSF Best Practices: passing-level self-assessment

This document is the canonical **OpenSSF Best Practices Badge**
(passing-level) self-assessment for the kaleidl fleet. It is kept in
`kaleidl/kaleidl-rs` — the core implementation and conformance reference —
and the other kaleidl repositories (`kaleidl`, `kaleidl-testsuite`,
`kaleidl-py`, `kaleidl-ruby`, `kaleidl-ts`, `kaleidl.github.io`) carry
the same artifacts and point here.

It maps every passing-level criterion to repository evidence. Status
values:

- **Met** — the repository contains the cited evidence.
- **N/A** — the criterion does not apply (justification given, as the
  badge requires).
- **Owner** — a process or attestation only the project owner/maintainer
  can make, or an external registration; listed in
  [Owner follow-ups](#owner-follow-ups).

The badge itself is granted by registering the project on
<https://www.bestpractices.dev> and completing the questionnaire; this
file is the working evidence base for that registration, not a badge.

## Basics

### Basic project website content

| Criterion | Status | Evidence |
| --- | --- | --- |
| `description_good` | Met | [README.md](../README.md) opens with a plain description of what kaleidl does: "Kaleidl computes every clause, annex, figure, table, note and list label of your document from one declarative profile". The project site, <https://www.kaleidl.org>, describes the same product. |
| `interact` | Met | Obtain: Installation in [README.md](../README.md) (`cargo add kaleidl`, crates.io). Feedback: the issue templates in [.github/ISSUE_TEMPLATE](../.github/ISSUE_TEMPLATE), GitHub Discussions, and the contact in [CONTRIBUTING.md](../CONTRIBUTING.md#issues-and-discussions). Contribute: [CONTRIBUTING.md](../CONTRIBUTING.md). |
| `contribution` | Met | [CONTRIBUTING.md](../CONTRIBUTING.md) explains the process: pull requests, CI green before merge, one concern per PR, behavior changes land in kaleidl-rs first with their vectors, and commits carry their human author only. [.github/PULL_REQUEST_TEMPLATE.md](../.github/PULL_REQUEST_TEMPLATE.md) repeats the checklist. |
| `contribution_requirements` | Met | [CONTRIBUTING.md](../CONTRIBUTING.md#pull-requests) and the PR template state the requirements; formatting and lint gates are enforced by CI (`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` in [.github/workflows/ci.yml](../.github/workflows/ci.yml)). |

### FLOSS license

| Criterion | Status | Evidence |
| --- | --- | --- |
| `floss_license` | Met | MIT license in [LICENSE](../LICENSE) (`Copyright (c) 2026 Ribose Inc.`); `license = "MIT"` in [Cargo.toml](../Cargo.toml). |
| `floss_license_osi` | Met | MIT is approved by the Open Source Initiative. |
| `license_location` | Met | [LICENSE](../LICENSE) at the repository root; the README [License](../README.md#license) section points to it. |

### Documentation

| Criterion | Status | Evidence |
| --- | --- | --- |
| `documentation_basics` | Met | [README.md](../README.md) covers installation, usage, profile validation, compiled profiles and WebAssembly. The guide is at <https://www.kaleidl.org/guide> and the API reference at <https://docs.rs/kaleidl>. |
| `documentation_interface` | Met | [README.md](../README.md#usage) documents the public API with examples; docs.rs renders the full public interface; the CLI bins (`kaleidl`, `gen_vectors`, `check_realization`, `coverage`, `relabel`, `lint`) are described in [CONTRIBUTING.md](../CONTRIBUTING.md#development) and their `--help`. |

### Other

| Criterion | Status | Evidence |
| --- | --- | --- |
| `sites_https` | Met | Project sites use HTTPS: <https://github.com/kaleidl/kaleidl-rs>, <https://www.kaleidl.org>, <https://crates.io/crates/kaleidl>, <https://docs.rs/kaleidl>. |
| `discussion` | Met | GitHub Issues with templates ([.github/ISSUE_TEMPLATE](../.github/ISSUE_TEMPLATE)), GitHub Discussions ([CONTRIBUTING.md](../CONTRIBUTING.md#issues-and-discussions)), and pull requests — all searchable, URL-addressable, and usable without client-side proprietary software. |
| `english` | Met | All documentation, issues and pull requests are in English. |
| `maintained` | Met | Actively maintained: [CHANGELOG.md](../CHANGELOG.md) records the 0.1.x releases (latest 0.1.35, 2027-01-02); CI, cargo-deny, fuzzing, SBOM and Scorecard workflows run; Dependabot is configured in [.github/dependabot.yml](../.github/dependabot.yml). |

## Change Control

### Public version-controlled source repository

| Criterion | Status | Evidence |
| --- | --- | --- |
| `repo_public` | Met | Public repository at <https://github.com/kaleidl/kaleidl-rs>. |
| `repo_track` | Met | Git history tracks changes, authors and dates; pull requests record review and discussion. |
| `repo_interim` | Met | The `main` branch and pull requests are public between releases; releases are cut from `main` by the release workflow. |
| `repo_distributed` | Met | Git, hosted on GitHub. |

### Unique version numbering

| Criterion | Status | Evidence |
| --- | --- | --- |
| `version_unique` | Met | One version per release in [Cargo.toml](../Cargo.toml) (currently 0.1.35) and [CHANGELOG.md](../CHANGELOG.md), kept in lockstep across `wasm/` and `c-abi/` by `tests/version_lockstep.rs`; crates.io versions are immutable and the [release workflow](../.github/workflows/release.yml) refuses a version already on crates.io. Each release is tagged `v<version>` (annotated) with a GitHub Release carrying the changelog notes and prebuilt CLI, WASI and C ABI assets ([release.yml](../.github/workflows/release.yml), [binaries.yml](../.github/workflows/binaries.yml)). |
| `version_semver` | Met | Semantic Versioning (`0.1.x`) across the fleet; the shared fleet version is mirrored in [CITATION.cff](../CITATION.cff). |
| `version_tags` | Met | Every release creates the annotated `v<version>` tag on the release commit (plus the nested `bindings/go/v<version>` Go module tag) and a GitHub Release in the `release` workflow ([release.yml](../.github/workflows/release.yml)); `release-notes.yml` backfills tags and notes for an existing release. |

### Release notes

| Criterion | Status | Evidence |
| --- | --- | --- |
| `release_notes` | Met | [CHANGELOG.md](../CHANGELOG.md) follows Keep a Changelog: each version has a dated human-readable summary grouped into Added/Changed/Fixed sections with issue links; the GitHub Release body carries the CHANGELOG section for the version ([release.yml](../.github/workflows/release.yml)). |
| `release_notes_vulns` | N/A | No publicly known vulnerability has been fixed in a release to date; the project has no CVE/GHSA history. The CHANGELOG is the place any future security fix will be recorded. |

## Reporting

### Bug-reporting process

| Criterion | Status | Evidence |
| --- | --- | --- |
| `report_process` | Met | GitHub Issues, with structured templates for bug reports, feature requests and conformance-vector proposals in [.github/ISSUE_TEMPLATE](../.github/ISSUE_TEMPLATE); described in [CONTRIBUTING.md](../CONTRIBUTING.md#issues-and-discussions). |
| `report_tracker` | Met | GitHub Issues at <https://github.com/kaleidl/kaleidl-rs/issues>. |
| `report_responses` | Owner | A maintainer-handling commitment; track response rates on the issue tracker at registration time. |
| `enhancement_responses` | Owner | Same — maintained through the GitHub issue tracker. |
| `report_archive` | Met | GitHub Issues and Discussions are publicly archived and searchable. |

### Vulnerability report process

| Criterion | Status | Evidence |
| --- | --- | --- |
| `vulnerability_report_process` | Met | [SECURITY.md](../SECURITY.md) publishes the reporting process and scope on the repository. |
| `vulnerability_report_private` | Met | [SECURITY.md](../SECURITY.md) directs reports to GitHub private vulnerability reporting (<https://github.com/kaleidl/kaleidl-rs/security/advisories/new>), which keeps the advisory private while drafted. |
| `vulnerability_report_response` | Owner | The 14-day initial-response commitment must be stated in the security policy and operated by the maintainer; [SECURITY.md](../SECURITY.md) currently defines the channel and scope but states no response time. |

## Quality

### Working build system

| Criterion | Status | Evidence |
| --- | --- | --- |
| `build` | Met | Standard Cargo build from source: `cargo build` / `cargo test` (see [README.md](../README.md) and [CONTRIBUTING.md](../CONTRIBUTING.md#development)); CI builds and tests on every push and PR ([.github/workflows/ci.yml](../.github/workflows/ci.yml)). |
| `build_common_tools` | Met | Rust toolchain (`cargo`, `rustc`) from stable. |
| `build_floss_tools` | Met | The build uses only FLOSS tools — rustc/cargo and the crates on crates.io. |

### Automated test suite

| Criterion | Status | Evidence |
| --- | --- | --- |
| `test` | Met | Rust test suite in `src/` unit tests and `tests/` (20 integration suites, including golden vector parity); run with `cargo test`, documented in [CONTRIBUTING.md](../CONTRIBUTING.md#development) and run by [.github/workflows/ci.yml](../.github/workflows/ci.yml). |
| `test_invocation` | Met | Standard `cargo test` (and `cargo test golden_parity` for one target). |
| `test_most` | Met | The suite covers the loader, engine, all 18 golden trees and the CLI/lint/diagnostic surfaces; line coverage is measured with cargo-llvm-cov in [.github/workflows/coverage.yml](../.github/workflows/coverage.yml), which publishes the summary to the job summary and an LCOV artifact on each run. |
| `test_continuous_integration` | Met | CI runs on every push to `main` and every pull request: [.github/workflows/ci.yml](../.github/workflows/ci.yml), plus [deny.yml](../.github/workflows/deny.yml), [fuzz.yml](../.github/workflows/fuzz.yml), [sbom.yml](../.github/workflows/sbom.yml) and [scorecard.yml](../.github/workflows/scorecard.yml). |

### New functionality testing

| Criterion | Status | Evidence |
| --- | --- | --- |
| `test_policy` | Met | [CONTRIBUTING.md](../CONTRIBUTING.md#where-behavior-changes-start) requires a behavior change to land with the vectors that pin it, and [CONTRIBUTING.md](../CONTRIBUTING.md#pull-requests) requires tests for the change; the PR template repeats the checklist. |
| `tests_are_added` | Met | Recent features carry their tests: [tests/precono.rs](../tests/precono.rs), [tests/lint.rs](../tests/lint.rs), [tests/compiled_profile.rs](../tests/compiled_profile.rs), [tests/collection_refs.rs](../tests/collection_refs.rs), [tests/relabel.rs](../tests/relabel.rs), [tests/cli.rs](../tests/cli.rs), each added with its feature and recorded in [CHANGELOG.md](../CHANGELOG.md). |
| `tests_documented_added` | Met | [.github/PULL_REQUEST_TEMPLATE.md](../.github/PULL_REQUEST_TEMPLATE.md) checklist: "Tests cover the change and pass locally"; [CONTRIBUTING.md](../CONTRIBUTING.md#pull-requests). |

### Warning flags

| Criterion | Status | Evidence |
| --- | --- | --- |
| `warnings` | Met | Rust compiler warnings are on by default and the linter is run with warnings as errors: `cargo clippy --all-targets -- -D warnings` in [.github/workflows/ci.yml](../.github/workflows/ci.yml). |
| `warnings_fixed` | Met | CI fails on any clippy warning (`-D warnings`), so warnings are addressed before merge. |
| `warnings_strict` | Met | `cargo clippy --all-targets -- -D warnings` and `cargo fmt --check` gate every PR. |

## Security

### Secure development knowledge

| Criterion | Status | Evidence |
| --- | --- | --- |
| `know_secure_design` | Owner | Requires maintainer attestation at registration. Repository evidence: [SECURITY.md](../SECURITY.md) defines the attack surface (profile/document parsers only — no network, no ports, no file writes) and treats parse failures as `Result`, never panics. |
| `know_common_errors` | Owner | Requires maintainer attestation at registration. Repository evidence: the parser/engine fuzz targets ([fuzz/fuzz_targets/lml.rs](../fuzz/fuzz_targets/lml.rs), [yaml.rs](../fuzz/fuzz_targets/yaml.rs), [label.rs](../fuzz/fuzz_targets/label.rs)) target the classic hazards of an untrusted-input parser (panics, unbounded recursion, round-trip drift); dependency advisories are gated by cargo-deny ([deny.toml](../deny.toml)) and Dependabot ([.github/dependabot.yml](../.github/dependabot.yml)). |

### Use basic good cryptographic practices

The crate implements no cryptography: it parses profiles and computes
label strings, opens no sockets, stores no passwords and has no
authentication. The criteria are therefore not applicable, with the
badge's N/A justification.

| Criterion | Status | Evidence |
| --- | --- | --- |
| `crypto_published` | N/A | No cryptographic protocols or algorithms are used. |
| `crypto_call` | N/A | No cryptography is implemented or called. |
| `crypto_floss` | N/A | No cryptographic functionality exists. |
| `crypto_keylength` | N/A | No cryptographic keys are used. |
| `crypto_working` | N/A | No cryptographic algorithms are used. |
| `crypto_weaknesses` | N/A | No cryptographic algorithms are used. |
| `crypto_pfs` | N/A | No key agreement protocol exists. |
| `crypto_password_storage` | N/A | The software stores no passwords. |
| `crypto_random` | N/A | No cryptographic keys or nonces are generated. |

### Secured delivery against man-in-the-middle (MITM) attacks

| Criterion | Status | Evidence |
| --- | --- | --- |
| `delivery_mitm` | Met | Distribution is over HTTPS/TLS: crates.io (crate and index), GitHub (including the prebuilt CLI, WASI and C ABI release assets on GitHub Releases), docs.rs, and the multi-arch CLI container image `ghcr.io/kaleidl/kaleidl` (`linux/amd64`, `linux/arm64`) published by [.github/workflows/docker.yml](../.github/workflows/docker.yml) with buildx SLSA provenance (`provenance: mode=max`) and an SPDX SBOM attestation (`sbom: true`). Publishing uses crates.io Trusted Publishing via GitHub Actions OIDC in [.github/workflows/release.yml](../.github/workflows/release.yml), exchanging a short-lived token rather than a stored API key. |
| `delivery_unsigned` | Met | No hash or checksum is fetched over HTTP; cargo verifies the crates.io index and `.crate` checksums over HTTPS, the release workflow fetches its version-availability script over HTTPS (`curl -fsSL`), and container images are content-addressed by digest with SLSA provenance and SPDX SBOM attestations attached to the image (`docker buildx imagetools inspect ghcr.io/kaleidl/kaleidl:<version>`), published with the workflow's short-lived `GITHUB_TOKEN`. |

### Publicly known vulnerabilities fixed

| Criterion | Status | Evidence |
| --- | --- | --- |
| `vulnerabilities_fixed_60_days` | Met | No unpatched medium-or-higher vulnerability is publicly known. Dependencies are checked against the RustSec advisory database on every push/PR and weekly by [.github/workflows/deny.yml](../.github/workflows/deny.yml) with [deny.toml](../deny.toml) and no advisory ignores. The YAML loader uses `yaml_serde` 0.10 over the safe `libyaml-rs` backend, replacing `serde_yaml_ng` / unmaintained `unsafe-libyaml` (RUSTSEC-2024-0449, kaleidl/kaleidl-rs#179). Dependabot opens weekly Cargo and Actions updates. |
| `vulnerabilities_critical_fixed` | Met | [SECURITY.md](../SECURITY.md) scopes the vulnerability surface; the release workflow enforces the fleet version gate before publishing so a fix can be shipped as soon as it is confirmed. No critical vulnerability has been reported to date. |

### Other security issues

| Criterion | Status | Evidence |
| --- | --- | --- |
| `no_leaked_credentials` | Met | No credentials, tokens or private keys are committed; CI uses the read-only `GITHUB_TOKEN`; the release workflow uses OIDC with no stored secret ([release.yml](../.github/workflows/release.yml)); the container image workflow logs in to ghcr.io with the workflow's own `GITHUB_TOKEN` (`packages: write`), with no stored registry secret ([docker.yml](../.github/workflows/docker.yml)); Scorecard checks out with `persist-credentials: false` ([scorecard.yml](../.github/workflows/scorecard.yml)). Secret scanning and push protection are a repository setting (see [Owner follow-ups](#owner-follow-ups)). |

## Analysis

### Static code analysis

| Criterion | Status | Evidence |
| --- | --- | --- |
| `static_analysis` | Met | `cargo clippy --all-targets --all-features -- -D warnings` runs on every push and PR ([.github/workflows/ci.yml](../.github/workflows/ci.yml)); `cargo fmt --check` enforces formatting; `cargo deny check` runs on every push/PR and weekly ([.github/workflows/deny.yml](../.github/workflows/deny.yml)); `cargo-semver-checks` gates the public API against the latest crates.io release on every push and PR ([.github/workflows/semver.yml](../.github/workflows/semver.yml)); OpenSSF Scorecard runs weekly and on branch-protection changes ([.github/workflows/scorecard.yml](../.github/workflows/scorecard.yml)). |
| `static_analysis_common_vulnerabilities` | Met | cargo-deny checks the dependency graph against the RustSec advisory database ([deny.toml](../deny.toml) `[advisories]`). No additional source-level SAST is configured beyond clippy; adding one is optional and not required for passing. |
| `static_analysis_fixed` | Met | Static analysis gates the merge: clippy warnings are errors and cargo-deny failures fail CI. No outstanding medium-or-higher static-analysis findings. |
| `static_analysis_often` | Met | Static analysis runs on every push and pull request (ci.yml, deny.yml), and weekly by schedule (deny.yml, scorecard.yml). |

### Dynamic code analysis

| Criterion | Status | Evidence |
| --- | --- | --- |
| `dynamic_analysis` | Met | Coverage-guided fuzzing of the LML loader, YAML loader and engine runs nightly and on dispatch via [.github/workflows/fuzz.yml](../.github/workflows/fuzz.yml) over [fuzz/fuzz_targets](../fuzz/fuzz_targets); the test suite and cargo-llvm-cov coverage run on every push/PR ([ci.yml](../.github/workflows/ci.yml), [coverage.yml](../.github/workflows/coverage.yml)). |
| `dynamic_analysis_unsafe` | N/A | The software is written in Rust, a memory-safe language; the criterion's N/A branch applies. |
| `dynamic_analysis_enable_assertions` | Met | Tests and fuzz targets run with Rust debug assertions enabled (dev profile for `cargo test`); the fuzz targets assert the LML round-trip and relabel invariants, treating any panic as a bug ([fuzz/Cargo.toml](../fuzz/Cargo.toml)). |
| `dynamic_analysis_fixed` | Met | Fuzz findings would be captured as workflow artifacts (`fuzz/artifacts/` uploaded on failure by fuzz.yml) and the targets encode the invariant as an assertion; no open dynamic-analysis findings. |

## Owner follow-ups

These steps are external to the repository or need the project owner:

1. **Register on bestpractices.dev.** Create the project entry for
   `kaleidl/kaleidl-rs` at <https://www.bestpractices.dev>, complete the
   passing-level questionnaire using this document, and add the badge
   image/link to the README once granted. Repeat (or link to this
   assessment) for the other kaleidl repositories.
2. **Zenodo–GitHub integration and DOI.** `.zenodo.json` is in place
   ([.zenodo.json](../.zenodo.json)), but a DOI is minted only when the
   owner enables the Zenodo GitHub integration for the repository and
   publishes a GitHub release. After the first DOI is minted, add it to
   [CITATION.cff](../CITATION.cff) (`doi:` and/or `identifiers:` with
   `type: doi`) and to the Zenodo record.
3. **Vulnerability response time.** State a 14-day initial-response
   commitment in [SECURITY.md](../SECURITY.md) and operate it; also
   record the maintainers' secure-design and common-errors experience
   for `know_secure_design` / `know_common_errors`.
4. **Issue responsiveness.** Maintain the majority-response expectation
   for bug reports and enhancement requests (`report_responses`,
   `enhancement_responses`) and check it when the badge is reviewed.
5. **Repository security settings.** Enable GitHub secret scanning and
   push protection (and branch protection on `main`) on the kaleidl
   organization repositories.
6. **Optional, silver-level groundwork.** GPG-signed release artifacts /
   tags and a source-level SAST tool would be needed for the higher
   badge levels; not required for passing.
