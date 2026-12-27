//! WebAssembly bindings for the kaleidl core (kaleidl/kaleidl-rs#79).
//!
//! JSON in, JSON out — the shapes the testsuite vectors use, so a browser
//! caller (the site playground, an edge worker) runs the same core as the
//! native runtimes:
//!
//! * [`version`] — the core version
//! * [`label`] — the labels map keyed by element id
//!   (`{ "id": { "assignment": ..., "reference": ... } }`), from the
//!   profile source (LML or the YAML realization), the document JSON (a
//!   `root` element, or the bare element) and an optional host label
//!   catalog (JSON message id → Fluent pattern)
//! * [`profile_to_lml`] — the canonical LML realization of a profile
//! * [`manifest`] — the label manifest: every labeled element's full
//!   record (`{ "id": { "assignment", "reference", "hierarchical",
//!   "sequence_value", "position", "labeller_id" } }`), in document
//!   order (kaleidl/kaleidl-rs#85)
//!
//! Build: `cargo build --manifest-path wasm/Cargo.toml --target
//! wasm32-unknown-unknown --release`. The JSON helpers are plain Rust
//! and are exercised by `cargo test --manifest-path wasm/Cargo.toml`.

use std::collections::HashMap;

use wasm_bindgen::prelude::*;

fn js_error(message: impl std::fmt::Display) -> JsValue {
    JsValue::from_str(&message.to_string())
}

fn parse_element(value: &serde_json::Value) -> kaleidl::Element {
    kaleidl::Element {
        etype: value["type"].as_str().unwrap_or("").to_string(),
        id: value["id"].as_str().unwrap_or("").to_string(),
        context: value["context"].as_str().map(str::to_string),
        definition: value["definition"].as_str().map(str::to_string),
        number: value["number"].as_str().map(str::to_string),
        children: value["children"]
            .as_array()
            .map(|a| a.iter().map(parse_element).collect())
            .unwrap_or_default(),
    }
}

/// Loads a profile from its source text: the YAML realization when a
/// `schema:` key starts a line (its top-level mapping), the LML
/// realization otherwise (the SSOT).
fn load_profile_source(source: &str) -> Result<kaleidl::Profile, String> {
    let is_yaml = source
        .lines()
        .any(|line| line.trim_start().starts_with("schema:"));
    if is_yaml {
        kaleidl::load_yaml(source).map_err(|err| err.to_string())
    } else {
        kaleidl::load_lml(source).map_err(|err| err.to_string())
    }
}

/// Labels the document and hands the tree and the result to `f` while
/// the tree is still in place — `Result::label_for` matches elements by
/// address, so the tree must not move before the lookup.
fn with_labeled<T>(
    profile_source: &str,
    document_json: &str,
    labels_json: Option<&str>,
    f: impl FnOnce(&kaleidl::Element, &kaleidl::Result) -> T,
) -> Result<T, String> {
    let profile = load_profile_source(profile_source)?;
    let document: serde_json::Value = serde_json::from_str(document_json)
        .map_err(|err| format!("document parse failed: {err}"))?;
    let root = document.get("root").unwrap_or(&document);
    let tree = parse_element(root);
    let labels: HashMap<String, String> = match labels_json {
        Some(text) if !text.is_empty() => {
            serde_json::from_str(text).map_err(|err| format!("labels parse failed: {err}"))?
        }
        _ => HashMap::new(),
    };
    let mut engine = kaleidl::Engine::new(profile, labels).map_err(|err| err.to_string())?;
    engine.label(&tree).map_err(|err| err.to_string())?;
    Ok(f(&tree, engine.result()))
}

fn label_json(
    profile_source: &str,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    with_labeled(
        profile_source,
        document_json,
        labels_json,
        |tree, result| {
            let mut out = serde_json::Map::new();
            for element in tree.iter() {
                if element.id.is_empty() {
                    continue;
                }
                if let Some(label) = result.label_for(element) {
                    out.insert(
                    element.id.clone(),
                    serde_json::json!({ "assignment": label.value, "reference": label.reference }),
                );
                }
            }
            serde_json::to_string(&serde_json::Value::Object(out)).map_err(|err| err.to_string())
        },
    )?
}

fn manifest_json(
    profile_source: &str,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    with_labeled(profile_source, document_json, labels_json, |_, result| {
        result.manifest_json()
    })
}

/// The core version.
#[wasm_bindgen]
pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Labels the document tree with the profile: the profile source (LML
/// or YAML), the document JSON (`{ "root": element }` or a bare
/// element), and an optional host label catalog JSON.
#[wasm_bindgen]
pub fn label(
    profile: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    label_json(profile, document_json, labels_json.as_deref()).map_err(js_error)
}

/// The canonical LML realization of a profile.
#[wasm_bindgen]
pub fn profile_to_lml(profile_source: &str) -> Result<String, JsValue> {
    let profile = load_profile_source(profile_source).map_err(js_error)?;
    kaleidl::profile_to_lml(&profile).map_err(js_error)
}

/// The label manifest of a labeled document — every labeled element's
/// full record (`assignment`, `reference`, `hierarchical`,
/// `sequence_value`, `position`, `labeller_id`) keyed by element id, in
/// document order (kaleidl/kaleidl-rs#85); same inputs as [`label`].
#[wasm_bindgen]
pub fn manifest(
    profile: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    manifest_json(profile, document_json, labels_json.as_deref()).map_err(js_error)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vectors() -> String {
        format!("{}/../vectors", env!("CARGO_MANIFEST_DIR"))
    }

    fn read(path: &str) -> String {
        std::fs::read_to_string(path).unwrap_or_else(|err| panic!("{path}: {err}"))
    }

    #[test]
    fn labels_the_golden_tree_from_the_lml_and_yaml_profiles() {
        let expected: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/golden-tree-labels.json",
            vectors()
        )))
        .unwrap();
        let document = read(&format!("{}/documents/golden-tree.json", vectors()));
        for profile in ["lml", "yaml"] {
            let source = read(&format!(
                "{}/profiles/iso_iec_label_style.{profile}",
                vectors()
            ));
            let out = label_json(&source, &document, None).expect("label runs");
            let got: serde_json::Value = serde_json::from_str(&out).unwrap();
            assert_eq!(got, expected, "profile realization {profile}");
        }
    }

    #[test]
    fn applies_a_host_label_catalog() {
        let expected: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/vocab-tree-labels-fr.json",
            vectors()
        )))
        .unwrap();
        let profile = read(&format!("{}/profiles/vocab-label-style.yaml", vectors()));
        let document = read(&format!("{}/documents/vocab-tree.json", vectors()));
        let labels = read(&format!("{}/documents/labels-fr.json", vectors()));
        let out = label_json(&profile, &document, Some(&labels)).expect("label runs");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got, expected);
    }

    #[test]
    fn the_manifest_carries_every_golden_tree_label_with_its_provenance() {
        let expected: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/golden-tree-labels.json",
            vectors()
        )))
        .unwrap();
        let profile = read(&format!("{}/profiles/iso_iec_label_style.yaml", vectors()));
        let document = read(&format!("{}/documents/golden-tree.json", vectors()));
        let out = manifest_json(&profile, &document, None).expect("manifest runs");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        let by_id = got.as_object().expect("an object");
        assert!(by_id.keys().eq(expected.as_object().unwrap().keys()));
        for (id, entry) in by_id {
            assert_eq!(entry["assignment"], expected[id]["assignment"], "{id}");
            assert_eq!(entry["reference"], expected[id]["reference"], "{id}");
        }
        assert_eq!(got["scope"]["hierarchical"], "1");
        assert_eq!(got["scope"]["sequence_value"], "1");
        assert_eq!(got["scope"]["position"], 1);
        assert_eq!(got["scope"]["labeller_id"], "clause_labeller");
    }

    #[test]
    fn profile_to_lml_round_trips() {
        let yaml = read(&format!("{}/profiles/iso_iec_label_style.yaml", vectors()));
        let lml = profile_to_lml(&yaml).expect("serializes");
        let reloaded = load_profile_source(&lml).expect("reloads as LML");
        assert_eq!(kaleidl::profile_to_lml(&reloaded).unwrap(), lml);
    }

    #[test]
    fn a_broken_profile_is_an_error() {
        assert!(label_json("not a profile", "{}", None).is_err());
    }
}
