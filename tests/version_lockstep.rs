//! Version lockstep (kaleidl/kaleidl-rs#180): the core crate, the wasm
//! crate (`wasm/`) and the C ABI crate (`c-abi/`) carry one version
//! number. A release bump that misses one of the three manifests is
//! version drift; this test fails on it.
//!
//! The core version is `CARGO_PKG_VERSION`; `wasm/` and `c-abi/` are
//! separate unpublished packages (excluded from the published core
//! crate), so their manifests are read from the checkout beside this
//! crate. In a packaged crate — where those manifests are absent by
//! design — the test skips.

use std::path::Path;

fn package_version(manifest: &str) -> String {
    let mut in_package = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_package = line == "[package]";
            continue;
        }
        if in_package {
            if let Some(value) = line.strip_prefix("version = ") {
                return value.trim().trim_matches('"').to_string();
            }
        }
    }
    panic!("no `version` in the [package] section");
}

fn sibling_manifest_version(relative: &str) -> Option<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(relative);
    if !path.is_file() {
        return None;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|err| panic!("read {}: {err}", path.display()));
    Some(package_version(&text))
}

#[test]
fn core_wasm_and_c_abi_versions_move_in_lockstep() {
    let core = env!("CARGO_PKG_VERSION");
    let Some(wasm) = sibling_manifest_version("wasm/Cargo.toml") else {
        eprintln!("skipping: wasm/ is not part of the packaged crate");
        return;
    };
    let c_abi = sibling_manifest_version("c-abi/Cargo.toml")
        .expect("c-abi/Cargo.toml is present beside wasm/Cargo.toml");
    assert_eq!(
        wasm, core,
        "wasm/Cargo.toml version drifted from the core crate version"
    );
    assert_eq!(
        c_abi, core,
        "c-abi/Cargo.toml version drifted from the core crate version"
    );
}
