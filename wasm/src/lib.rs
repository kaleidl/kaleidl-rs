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
//! * [`compile_profile`] — the compiled cache form of a profile,
//!   [`label_compiled`] / [`manifest_compiled`] label from it without
//!   the grammar (kaleidl/kaleidl-rs#92)
//! * [`load_cldr_data_text`] / [`set_cldr_artifact`] — the CLDR package
//!   installed from memory, so plural selectors resolve in the browser
//!   (kaleidl/kaleidl-rs#102)
//! * [`lint_document_json`] — the document-lint findings array
//!   (`missing_element_id`, `duplicate_element_id`, `self_target`,
//!   `dangling_target`) in the testsuite's `document-lint.json` shape
//!   (kaleidl/kaleidl-rs#148)
//! * [`label_report_json`] — the error-tolerant labeling report
//!   `{ "labels", "anchors", "errors" }` in the testsuite's
//!   `label-report.json` shape (kaleidl/kaleidl-rs#148)
//!
//! Build: `cargo build --manifest-path wasm/Cargo.toml --target
//! wasm32-unknown-unknown --release`. The JSON helpers are plain Rust
//! and are exercised by `cargo test --manifest-path wasm/Cargo.toml`.

use std::collections::{HashMap, HashSet};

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
        target: value["target"].as_str().map(str::to_string),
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

/// The tree a document JSON carries: `{ "root": element }` or a bare
/// element.
fn parse_document(document_json: &str) -> Result<kaleidl::Element, String> {
    let document: serde_json::Value = serde_json::from_str(document_json)
        .map_err(|err| format!("document parse failed: {err}"))?;
    let root = document.get("root").unwrap_or(&document);
    Ok(parse_element(root))
}

/// The optional host label catalog JSON.
fn parse_labels(labels_json: Option<&str>) -> Result<HashMap<String, String>, String> {
    match labels_json {
        Some(text) if !text.is_empty() => {
            serde_json::from_str(text).map_err(|err| format!("labels parse failed: {err}"))
        }
        _ => Ok(HashMap::new()),
    }
}

/// Labels the document and hands the tree and the result to `f` while
/// the tree is still in place — `Result::label_for` matches elements by
/// address, so the tree must not move before the lookup.
fn with_labeled<T>(
    profile: kaleidl::Profile,
    document_json: &str,
    labels_json: Option<&str>,
    f: impl FnOnce(&kaleidl::Element, &kaleidl::Result) -> T,
) -> Result<T, String> {
    let tree = parse_document(document_json)?;
    let labels = parse_labels(labels_json)?;
    let mut engine = kaleidl::Engine::new(profile, labels).map_err(|err| err.to_string())?;
    engine.label(&tree).map_err(|err| err.to_string())?;
    Ok(f(&tree, engine.result()))
}

fn label_json(
    profile: kaleidl::Profile,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    with_labeled(profile, document_json, labels_json, |tree, result| {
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
    })?
}

fn manifest_json(
    profile: kaleidl::Profile,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    with_labeled(profile, document_json, labels_json, |_, result| {
        result.manifest_json()
    })
}

/// Loads a compiled profile envelope (kaleidl/kaleidl-rs#86).
fn load_compiled(compiled: &str) -> Result<kaleidl::Profile, String> {
    kaleidl::load_profile_compiled(compiled.as_bytes()).map_err(|err| err.to_string())
}

fn compile_profile_json(profile_source: &str) -> Result<String, String> {
    let profile = load_profile_source(profile_source)?;
    let bytes = kaleidl::profile_to_compiled(&profile).map_err(|err| err.to_string())?;
    String::from_utf8(bytes).map_err(|err| err.to_string())
}

fn label_compiled_json(
    compiled: &str,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    let profile = load_compiled(compiled)?;
    label_json(profile, document_json, labels_json)
}

fn manifest_compiled_json(
    compiled: &str,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    let profile = load_compiled(compiled)?;
    manifest_json(profile, document_json, labels_json)
}

/// Pretty-printed JSON with a trailing newline, the form the core's
/// probes and `manifest` bin print.
fn pretty_json(value: &serde_json::Value) -> Result<String, String> {
    let mut text = serde_json::to_string_pretty(value).map_err(|err| err.to_string())?;
    text.push('\n');
    Ok(text)
}

fn lint_document_output(document_json: &str) -> Result<String, String> {
    let tree = parse_document(document_json)?;
    let findings: Vec<serde_json::Value> = kaleidl::lint_document(&tree)
        .iter()
        .map(kaleidl::DocumentFinding::to_json)
        .collect();
    pretty_json(&serde_json::Value::Array(findings))
}

fn label_report_output(
    profile: kaleidl::Profile,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    let tree = parse_document(document_json)?;
    let labels = parse_labels(labels_json)?;
    let mut engine = kaleidl::Engine::new(profile, labels).map_err(|err| err.to_string())?;
    let report = engine.label_report(&tree);
    let labels_by_id = report.result.labels_by_element_id();
    let anchors = report.result.anchors_by_element_id();
    let mut labeled = serde_json::Map::new();
    let mut anchor_map = serde_json::Map::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for element in tree.iter() {
        if element.id.is_empty() || !seen.insert(element.id.as_str()) {
            continue;
        }
        if let Some(label) = labels_by_id.get(&element.id) {
            labeled.insert(
                element.id.clone(),
                serde_json::json!({
                    "assignment": label.value,
                    "reference": label.reference,
                }),
            );
            if let Some(anchor) = anchors.get(&element.id) {
                anchor_map.insert(
                    element.id.clone(),
                    serde_json::Value::String(anchor.clone()),
                );
            }
        }
    }
    let errors: Vec<serde_json::Value> = report
        .errors
        .iter()
        .map(kaleidl::LabelError::to_json)
        .collect();
    let out = serde_json::json!({
        "labels": serde_json::Value::Object(labeled),
        "anchors": serde_json::Value::Object(anchor_map),
        "errors": errors,
    });
    pretty_json(&out)
}

/// A compiled profile for the browser (kaleidl/kaleidl-rs#86,
/// kaleidl/kaleidl-rs#92): the cache form of the profile source — the
/// grammar is skipped on every later [`label_compiled`] /
/// [`manifest_compiled`] call.
#[wasm_bindgen]
pub fn compile_profile(profile_source: &str) -> Result<String, JsValue> {
    compile_profile_json(profile_source).map_err(js_error)
}

/// [`label`] from a compiled profile (see [`compile_profile`]).
#[wasm_bindgen]
pub fn label_compiled(
    compiled: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    label_compiled_json(compiled, document_json, labels_json.as_deref()).map_err(js_error)
}

/// [`manifest`] from a compiled profile (see [`compile_profile`]).
#[wasm_bindgen]
pub fn manifest_compiled(
    compiled: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    manifest_compiled_json(compiled, document_json, labels_json.as_deref()).map_err(js_error)
}

/// Installs the rhoella-cldr package's manifest for the in-memory source
/// (kaleidl/kaleidl-rs#102): a host without a filesystem — the browser —
/// fetches the artifacts it needs and registers each with
/// [`set_cldr_artifact`], keyed by its manifest path. Every read stays
/// checksum-verified against the manifest, exactly like the directory
/// source the native runtimes read (`RHOELLA_CLDR_DATA`). The whole
/// package is 84 MB of JSON, so it is not embedded in the binary: the
/// core ships the loader, the host ships the bytes.
#[wasm_bindgen]
pub fn load_cldr_data_text(manifest: &str) -> Result<(), JsValue> {
    rhoella::cldr_data::load_cldr_data_text(manifest).map_err(js_error)
}

/// Registers one artifact's JSON text for the in-memory CLDR source
/// (see [`load_cldr_data_text`]) — `"plural-rules.json"`,
/// `"units/en.json"`, … — seal-verified on first read.
#[wasm_bindgen]
pub fn set_cldr_artifact(path: &str, text: &str) {
    rhoella::cldr_data::set_artifact_text(path, text);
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
    let profile = load_profile_source(profile).map_err(js_error)?;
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
/// `sequence_value`, `position`, `labeller_id`, `anchor`) keyed by
/// element id, in document order (kaleidl/kaleidl-rs#85, #136); same
/// inputs as [`label`].
#[wasm_bindgen]
pub fn manifest(
    profile: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    let profile = load_profile_source(profile).map_err(js_error)?;
    manifest_json(profile, document_json, labels_json.as_deref()).map_err(js_error)
}

/// Lints a content tree without a profile (kaleidl/kaleidl-rs#148): the
/// `lint_document` findings array — `{code, severity, element, message}`
/// — in depth-first pre-order and the core's per-element rule order, the
/// exact shape and order of the testsuite's
/// `vectors/expected/document-lint.json`. The document is the same
/// `{ "root": element }` (or bare element) JSON [`label`] takes.
#[wasm_bindgen]
pub fn lint_document_json(document_json: &str) -> Result<String, JsValue> {
    lint_document_output(document_json).map_err(js_error)
}

/// Error-tolerant labeling (kaleidl/kaleidl-rs#148): the
/// `Engine::label_report` outcome `{ "labels", "anchors", "errors" }` —
/// the labels and anchors of the elements that rendered, keyed by
/// element id in document order, and the errors in document/plan order —
/// the exact shape of `vectors/expected/label-report.json`; same inputs
/// as [`label`].
#[wasm_bindgen]
pub fn label_report_json(
    profile_source: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    let profile = load_profile_source(profile_source).map_err(js_error)?;
    label_report_output(profile, document_json, labels_json.as_deref()).map_err(js_error)
}

fn session_new(
    compiled: &str,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<kaleidl::Session, String> {
    let profile = load_compiled(compiled)?;
    let tree = parse_document(document_json)?;
    let labels = parse_labels(labels_json)?;
    kaleidl::Session::label(profile, labels, tree).map_err(|err| err.to_string())
}

/// A stateful labeling session (kaleidl/kaleidl-rs#91): labels a
/// document once from a compiled profile, then [`Session::relabel`]
/// splices a replacement subtree in — the core's `Session` (an `Engine`
/// whose tree stays alive), so the browser relabels a changed subtree
/// without re-walking the whole document.
#[wasm_bindgen]
pub struct Session {
    inner: kaleidl::Session,
}

#[wasm_bindgen]
impl Session {
    /// Labels the document from a compiled profile (see
    /// [`compile_profile`]); [`Session::relabel`] then edits that
    /// labeling.
    #[wasm_bindgen(constructor)]
    pub fn new(
        compiled: &str,
        document_json: &str,
        labels_json: Option<String>,
    ) -> Result<Session, JsValue> {
        session_new(compiled, document_json, labels_json.as_deref())
            .map(|inner| Session { inner })
            .map_err(js_error)
    }

    /// Relabels the subtree at `path` (a child-index path from the tree
    /// root) with the new subtree JSON; returns the manifest JSON of
    /// the edited document (the shape [`manifest`] returns). Equal to a
    /// full [`manifest`] of the edited tree; the edit is remembered for
    /// the next relabel.
    pub fn relabel(&mut self, path: &[u32], subtree_json: &str) -> Result<String, JsValue> {
        let subtree: serde_json::Value = serde_json::from_str(subtree_json)
            .map_err(|err| js_error(format!("subtree parse failed: {err}")))?;
        let path: Vec<usize> = path.iter().map(|&index| index as usize).collect();
        self.inner
            .relabel(&path, parse_element(&subtree))
            .map_err(|err| js_error(err.to_string()))?;
        Ok(self.inner.result().manifest_json())
    }

    /// The manifest JSON of the document as last labeled or relabeled.
    pub fn manifest(&self) -> String {
        self.inner.result().manifest_json()
    }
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
            let loaded = load_profile_source(&source).expect("profile loads");
            let out = label_json(loaded, &document, None).expect("label runs");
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
        let loaded = load_profile_source(&profile).expect("profile loads");
        let out = label_json(loaded, &document, Some(&labels)).expect("label runs");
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
        let loaded = load_profile_source(&profile).expect("profile loads");
        let out = manifest_json(loaded, &document, None).expect("manifest runs");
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
    fn the_manifest_carries_anchor_members_and_derives_the_anchors_map() {
        let expected: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/anchors-tree-manifest.json",
            vectors()
        )))
        .unwrap();
        let expected_anchors: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/anchors-tree-anchors.json",
            vectors()
        )))
        .unwrap();
        let document = read(&format!("{}/documents/anchors-tree.json", vectors()));
        for profile in ["lml", "yaml"] {
            let source = read(&format!(
                "{}/profiles/anchors_label_style.{profile}",
                vectors()
            ));
            let loaded = load_profile_source(&source).expect("profile loads");
            let out = manifest_json(loaded, &document, None).expect("manifest runs");
            let got: serde_json::Value = serde_json::from_str(&out).unwrap();
            assert_eq!(got, expected, "profile realization {profile}");
            let anchors: serde_json::Map<String, serde_json::Value> = got
                .as_object()
                .expect("an object")
                .iter()
                .map(|(id, entry)| {
                    let anchor = entry
                        .get("anchor")
                        .unwrap_or_else(|| panic!("{id} carries no anchor member"));
                    (id.clone(), anchor.clone())
                })
                .filter(|(_, anchor)| anchor.is_string())
                .collect();
            assert_eq!(serde_json::Value::Object(anchors), expected_anchors);
        }
    }

    #[test]
    fn lint_document_json_matches_the_document_lint_vector_for_root_and_bare_documents() {
        let expected: serde_json::Value =
            serde_json::from_str(&read(&format!("{}/expected/document-lint.json", vectors())))
                .unwrap();
        let document = read(&format!("{}/documents/document-lint-tree.json", vectors()));
        let out = lint_document_output(&document).expect("lint runs");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got, expected);
        for finding in got.as_array().expect("an array") {
            let keys: Vec<&str> = finding
                .as_object()
                .expect("a finding object")
                .keys()
                .map(String::as_str)
                .collect();
            assert_eq!(keys, ["code", "severity", "element", "message"]);
        }
        // The bare element form: the same tree without the `root` envelope.
        let parsed: serde_json::Value = serde_json::from_str(&document).unwrap();
        let bare = parsed["root"].to_string();
        let out = lint_document_output(&bare).expect("lint runs on a bare element");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got, expected);
    }

    #[test]
    fn label_report_json_matches_the_label_report_vector_for_root_and_bare_documents() {
        let expected: serde_json::Value =
            serde_json::from_str(&read(&format!("{}/expected/label-report.json", vectors())))
                .unwrap();
        let document = read(&format!("{}/documents/label-report-tree.json", vectors()));
        for profile in ["lml", "yaml"] {
            let source = read(&format!(
                "{}/profiles/anchors_label_style.{profile}",
                vectors()
            ));
            let loaded = load_profile_source(&source).expect("profile loads");
            let out = label_report_output(loaded, &document, None).expect("report runs");
            let got: serde_json::Value = serde_json::from_str(&out).unwrap();
            assert_eq!(got, expected, "profile realization {profile}");
        }
        // The bare element form: the same tree without the `root` envelope.
        let parsed: serde_json::Value = serde_json::from_str(&document).unwrap();
        let bare = parsed["root"].to_string();
        let source = read(&format!("{}/profiles/anchors_label_style.lml", vectors()));
        let loaded = load_profile_source(&source).expect("profile loads");
        let out = label_report_output(loaded, &bare, None).expect("report runs on a bare element");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got, expected);
    }

    #[test]
    fn label_report_json_without_errors_equals_the_labels_and_anchors_maps() {
        let expected_labels: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/anchors-tree-labels.json",
            vectors()
        )))
        .unwrap();
        let expected_anchors: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/anchors-tree-anchors.json",
            vectors()
        )))
        .unwrap();
        let source = read(&format!("{}/profiles/anchors_label_style.lml", vectors()));
        let document = read(&format!("{}/documents/anchors-tree.json", vectors()));
        let loaded = load_profile_source(&source).expect("profile loads");
        let out = label_report_output(loaded, &document, None).expect("report runs");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got["labels"], expected_labels);
        assert_eq!(got["anchors"], expected_anchors);
        assert_eq!(got["errors"], serde_json::json!([]));
    }

    #[test]
    fn profile_to_lml_round_trips() {
        let yaml = read(&format!("{}/profiles/iso_iec_label_style.yaml", vectors()));
        let lml = profile_to_lml(&yaml).expect("serializes");
        let reloaded = load_profile_source(&lml).expect("reloads as LML");
        assert_eq!(kaleidl::profile_to_lml(&reloaded).unwrap(), lml);
    }

    #[test]
    fn a_compiled_profile_labels_and_manifests_like_its_source() {
        let expected: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/golden-tree-labels.json",
            vectors()
        )))
        .unwrap();
        let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
        let document = read(&format!("{}/documents/golden-tree.json", vectors()));
        let compiled = compile_profile_json(&profile).expect("compiles");
        assert!(compiled.contains("kaleidl-profile-compiled/1"));
        let out = label_compiled_json(&compiled, &document, None).expect("labels");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got, expected);
        let from_compiled = manifest_compiled_json(&compiled, &document, None).expect("manifests");
        let direct = manifest_json(
            load_profile_source(&profile).expect("loads"),
            &document,
            None,
        )
        .expect("manifests");
        assert_eq!(from_compiled, direct);
        assert!(label_compiled_json(
            "{\"schema\":\"kaleidl-profile-compiled/2\",\"instances\":[]}",
            &document,
            None
        )
        .is_err());
    }

    #[test]
    fn a_session_relabels_a_subtree_to_the_full_labeling() {
        let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
        let document = read(&format!("{}/documents/golden-tree.json", vectors()));
        let compiled = compile_profile_json(&profile).expect("compiles");
        let mut edited: serde_json::Value = serde_json::from_str(&document).unwrap();
        let added = serde_json::json!({
            "type": "clause",
            "id": "added_clause",
            "context": "ClauseContext",
            "children": [{ "type": "figure", "id": "added_figure" }]
        });
        let annex_index = edited["root"]["children"]
            .as_array()
            .unwrap()
            .iter()
            .position(|child| child["id"] == "annex_a")
            .expect("annex_a child");
        let mut annex = edited["root"]["children"][annex_index].clone();
        annex["children"].as_array_mut().unwrap().push(added);
        edited["root"]["children"][annex_index] = annex.clone();

        let source = load_profile_source(&profile).expect("loads");
        let mut session = session_new(&compiled, &document, None).expect("session");
        assert_eq!(
            session.result().manifest_json(),
            manifest_json(source, &document, None).expect("full manifest")
        );
        session
            .relabel(&[annex_index], parse_element(&annex))
            .expect("relabel");
        let source = load_profile_source(&profile).expect("loads");
        let full = manifest_json(source, &edited.to_string(), None).expect("full manifest");
        assert_eq!(session.result().manifest_json(), full);

        // The relabel path is validated like the core's.
        let err = match session.relabel(&[99], parse_element(&annex)) {
            Ok(_) => panic!("an out-of-range path must fail"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("not in the labeled tree"));
    }

    // The in-memory CLDR source (kaleidl/kaleidl-rs#102): with the
    // package's manifest and plural rules registered from memory, the
    // cldr-plurals vector labels through the core exactly as the
    // directory source makes it label natively. Needs a rhoella-cldr
    // data directory (RHOELLA_CLDR_DATA, or the sibling checkout).
    #[test]
    fn the_in_memory_cldr_source_labels_the_plurals_vector() {
        let dir = std::env::var("RHOELLA_CLDR_DATA")
            .ok()
            .filter(|dir| !dir.is_empty())
            .map(std::path::PathBuf::from)
            .or_else(|| {
                let sibling = format!(
                    "{}/../../../../rhoella-cldr/data",
                    env!("CARGO_MANIFEST_DIR")
                );
                let sibling = std::path::Path::new(&sibling);
                sibling.is_dir().then(|| sibling.to_path_buf())
            });
        let Some(dir) = dir else {
            eprintln!("skipping: no rhoella-cldr data directory (set RHOELLA_CLDR_DATA)");
            return;
        };
        let manifest = std::fs::read_to_string(dir.join("manifest.json")).expect("manifest.json");
        let plural_rules =
            std::fs::read_to_string(dir.join("plural-rules.json")).expect("plural-rules.json");
        load_cldr_data_text(&manifest).expect("manifest installs");
        set_cldr_artifact("plural-rules.json", &plural_rules);

        let expected: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/cldr-plurals-tree-labels.json",
            vectors()
        )))
        .unwrap();
        let profile = read(&format!(
            "{}/profiles/cldr_plurals_label_style.yaml",
            vectors()
        ));
        let document = read(&format!("{}/documents/cldr-plurals-tree.json", vectors()));
        let labels = read(&format!("{}/documents/cldr-plurals-labels.json", vectors()));
        let loaded = load_profile_source(&profile).expect("profile loads");
        let out = label_json(loaded, &document, Some(&labels)).expect("plural selectors resolve");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got, expected);
        // The installed package is the seal-verified one.
        assert!(rhoella::cldr_data::release()
            .expect("the seal")
            .starts_with("49."));
    }

    #[test]
    fn a_broken_profile_is_an_error() {
        assert!(load_profile_source("not a profile").is_err());
        assert!(load_profile_source("schema: mn112/2\ninstances: []\n").is_err());
        assert!(lint_document_output("not a document").is_err());
        let profile = load_profile_source(&read(&format!(
            "{}/profiles/anchors_label_style.lml",
            vectors()
        )))
        .expect("profile loads");
        assert!(label_report_output(profile, "not a document", None).is_err());
    }
}
