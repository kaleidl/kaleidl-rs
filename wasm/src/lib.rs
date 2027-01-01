#![forbid(unsafe_code)]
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
//! * [`manifest_jsonld`] / [`manifest_jsonld_compiled`] — the JSON-LD
//!   label manifest (`kaleidl-label-manifest-jsonld/1`): the manifest
//!   projected into a `LabelManifest` envelope of `ElementLabel`
//!   records for standards-as-data addressing
//!   (kaleidl/kaleidl-rs#161)
//! * [`compile_profile`] — the compiled cache form of a profile,
//!   [`label_compiled`] / [`manifest_compiled`] label from it without
//!   the grammar (kaleidl/kaleidl-rs#92)
//! * [`compile_profile_with_imports`] — the compiled cache form of an
//!   LML module that resolves its `import "path"` directives (and
//!   whole-instance `override`s) from an in-memory file map, so a host
//!   without a filesystem compiles a multi-file profile
//!   (kaleidl/kaleidl-rs#154); the profile-taking entry points accept
//!   the compiled envelope beside the LML and YAML sources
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

/// Whether a profile source is a compiled-profile envelope
/// (kaleidl/kaleidl-rs#154): the JSON object `compile_profile` writes,
/// recognised by its `kaleidl-profile-compiled/` schema tag. A foreign
/// tag still routes to the compiled loader, which refuses it with the
/// schema error.
fn is_compiled_envelope(source: &str) -> bool {
    if !source.trim_start().starts_with('{') {
        return false;
    }
    serde_json::from_str::<serde_json::Value>(source)
        .ok()
        .and_then(|value| {
            value
                .get("schema")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string)
        })
        .is_some_and(|schema| schema.starts_with("kaleidl-profile-compiled/"))
}

/// Loads a profile from its source text: a compiled-profile envelope
/// when it carries the compiled schema tag (kaleidl/kaleidl-rs#154),
/// the YAML realization when a `schema:` key starts a line (its
/// top-level mapping), the LML realization otherwise (the SSOT).
fn load_profile_source(source: &str) -> Result<kaleidl::Profile, String> {
    if is_compiled_envelope(source) {
        return load_compiled(source);
    }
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

fn manifest_jsonld_json(
    profile: kaleidl::Profile,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    with_labeled(profile, document_json, labels_json, |_, result| {
        result.manifest_jsonld_json()
    })
}

/// Loads a compiled profile envelope (kaleidl/kaleidl-rs#86).
fn load_compiled(compiled: &str) -> Result<kaleidl::Profile, String> {
    kaleidl::load_profile_compiled(compiled.as_bytes()).map_err(|err| err.to_string())
}

fn compile_profile_json(profile_source: &str) -> Result<String, String> {
    let profile = load_profile_source(profile_source)?;
    compile_loaded_profile(profile)
}

fn compile_loaded_profile(profile: kaleidl::Profile) -> Result<String, String> {
    let bytes = kaleidl::profile_to_compiled(&profile).map_err(|err| err.to_string())?;
    String::from_utf8(bytes).map_err(|err| err.to_string())
}

fn compile_profile_with_imports_json(
    profile_source: &str,
    base_path: &str,
    files_json: &str,
) -> Result<String, String> {
    let files: HashMap<String, String> = serde_json::from_str(files_json).map_err(|err| {
        format!("files_json: expected a JSON object mapping paths to LML source text: {err}")
    })?;
    let profile = kaleidl::load_lml_with_imports(profile_source, base_path, &files)
        .map_err(|err| err.to_string())?;
    compile_loaded_profile(profile)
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

fn manifest_jsonld_compiled_json(
    compiled: &str,
    document_json: &str,
    labels_json: Option<&str>,
) -> Result<String, String> {
    let profile = load_compiled(compiled)?;
    manifest_jsonld_json(profile, document_json, labels_json)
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

/// A compiled profile from LML modules held in memory
/// (kaleidl/kaleidl-rs#154): [`compile_profile`] for an entry source
/// whose `import "path"` directives resolve against `files_json`, a
/// JSON object mapping POSIX-style paths relative to `base_path` to LML
/// source text (e.g. `{"base.lml": "…", "sub/x.lml": "…"}`). `base_path`
/// is the virtual directory of the entry source (`"."` when the keys
/// are relative to the entry file's directory). Imports resolve relative
/// to the importing file's directory, depth-first in file order,
/// normalized lexically; a diamond loads once, a cycle is an error, and
/// an `override` replaces the same-named instance in place. Returns the
/// same `kaleidl-profile-compiled/1` envelope [`compile_profile`]
/// returns, so [`label_compiled`], [`manifest_compiled`], `Session`
/// and [`label_report_json`] work on it unchanged.
#[wasm_bindgen]
pub fn compile_profile_with_imports(
    profile_source: &str,
    base_path: &str,
    files_json: &str,
) -> Result<String, JsValue> {
    compile_profile_with_imports_json(profile_source, base_path, files_json).map_err(js_error)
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

/// [`manifest_jsonld`] from a compiled profile (see
/// [`compile_profile`]).
#[wasm_bindgen]
pub fn manifest_jsonld_compiled(
    compiled: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    manifest_jsonld_compiled_json(compiled, document_json, labels_json.as_deref()).map_err(js_error)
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

/// Labels the document tree with the profile: the profile source (LML,
/// the YAML realization or a compiled profile envelope), the document
/// JSON (`{ "root": element }` or a bare element), and an optional host
/// label catalog JSON.
#[wasm_bindgen]
pub fn label(
    profile: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    let profile = load_profile_source(profile).map_err(js_error)?;
    label_json(profile, document_json, labels_json.as_deref()).map_err(js_error)
}

/// The canonical LML realization of a profile (LML, the YAML realization
/// or a compiled profile envelope).
#[wasm_bindgen]
pub fn profile_to_lml(profile_source: &str) -> Result<String, JsValue> {
    let profile = load_profile_source(profile_source).map_err(js_error)?;
    kaleidl::profile_to_lml(&profile).map_err(js_error)
}

/// The label manifest of a labeled document — every labeled element's
/// full record (`assignment`, `reference`, `hierarchical`,
/// `sequence_value`, `position`, `labeller_id`, `anchor`) keyed by
/// element id, in document order (kaleidl/kaleidl-rs#85, #136); same
/// inputs as [`label`] (including a compiled profile envelope).
#[wasm_bindgen]
pub fn manifest(
    profile: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    let profile = load_profile_source(profile).map_err(js_error)?;
    manifest_json(profile, document_json, labels_json.as_deref()).map_err(js_error)
}

/// The JSON-LD label manifest of a labeled document
/// (kaleidl/kaleidl-rs#161): the `kaleidl-label-manifest-jsonld/1`
/// envelope — `@context`, `@type: LabelManifest`, `schema`, `labels` —
/// whose `ElementLabel` entries are the manifest's records in document
/// order, pretty-printed with a trailing newline; same inputs as
/// [`manifest`] (including a compiled profile envelope).
#[wasm_bindgen]
pub fn manifest_jsonld(
    profile: &str,
    document_json: &str,
    labels_json: Option<String>,
) -> Result<String, JsValue> {
    let profile = load_profile_source(profile).map_err(js_error)?;
    manifest_jsonld_json(profile, document_json, labels_json.as_deref()).map_err(js_error)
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
/// as [`label`], accepting a compiled profile envelope (including one
/// compiled with [`compile_profile_with_imports`]) beside the LML and
/// YAML sources (kaleidl/kaleidl-rs#154).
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

    /// The JSON-LD label manifest of the document as last labeled or
    /// relabeled (kaleidl/kaleidl-rs#161): the shape [`manifest_jsonld`]
    /// returns.
    pub fn manifest_jsonld(&self) -> String {
        self.inner.result().manifest_jsonld_json()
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

    /// The JSON-LD envelope the format derives from a manifest map
    /// (kaleidl/kaleidl-rs#161), built independently of the bindings.
    fn expected_jsonld(manifest: &serde_json::Value) -> serde_json::Value {
        let labels: Vec<serde_json::Value> = manifest
            .as_object()
            .expect("manifest object")
            .iter()
            .map(|(id, record)| {
                serde_json::json!({
                    "@type": "ElementLabel",
                    "element": id,
                    "assignment": record["assignment"],
                    "reference": record["reference"],
                    "hierarchical": record["hierarchical"],
                    "sequence_value": record["sequence_value"],
                    "position": record["position"],
                    "labeller_id": record["labeller_id"],
                    "anchor": record["anchor"],
                })
            })
            .collect();
        serde_json::json!({
            "@context": {
                "@vocab": "https://www.kaleidl.org/ns#",
                "labels": { "@container": "@list" }
            },
            "@type": "LabelManifest",
            "schema": "kaleidl-label-manifest-jsonld/1",
            "labels": labels,
        })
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
    fn manifest_jsonld_matches_the_golden_tree_manifest_envelope() {
        let manifest: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/golden-tree-manifest.json",
            vectors()
        )))
        .unwrap();
        let document = read(&format!("{}/documents/golden-tree.json", vectors()));
        let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
        let out = manifest_jsonld(&profile, &document, None).expect("JSON-LD manifest runs");
        assert!(out.ends_with('\n'));
        assert!(!out.ends_with("\n\n"), "exactly one trailing newline");

        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        let expected = expected_jsonld(&manifest);
        assert_eq!(
            serde_json::to_string(&got).unwrap(),
            serde_json::to_string(&expected).unwrap()
        );
        assert_eq!(
            out,
            format!("{}\n", serde_json::to_string_pretty(&expected).unwrap())
        );
        let keys: Vec<&str> = got
            .as_object()
            .expect("JSON-LD object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(keys, ["@context", "@type", "schema", "labels"]);
        assert_eq!(got["@type"], "LabelManifest");
        assert_eq!(got["schema"], "kaleidl-label-manifest-jsonld/1");
        let labels = got["labels"].as_array().expect("labels array");
        assert_eq!(labels.len(), manifest.as_object().unwrap().len());
        let entry_keys: Vec<&str> = labels[0]
            .as_object()
            .expect("entry object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            entry_keys,
            [
                "@type",
                "element",
                "assignment",
                "reference",
                "hierarchical",
                "sequence_value",
                "position",
                "labeller_id",
                "anchor"
            ]
        );
        assert_eq!(labels[0]["element"], "scope");
        assert_eq!(labels[0]["labeller_id"], "clause_labeller");
        assert_eq!(labels[0]["anchor"], serde_json::Value::Null);

        // The YAML realization and a compiled profile give the same out.
        let yaml = read(&format!("{}/profiles/iso_iec_label_style.yaml", vectors()));
        assert_eq!(
            manifest_jsonld(&yaml, &document, None).expect("YAML JSON-LD manifest runs"),
            out
        );
        let compiled = compile_profile_json(&profile).expect("compiles");
        assert_eq!(
            manifest_jsonld_compiled(&compiled, &document, None)
                .expect("compiled JSON-LD manifest runs"),
            out
        );
    }

    #[test]
    fn manifest_jsonld_carries_present_and_null_anchors() {
        let manifest: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/anchors-tree-manifest.json",
            vectors()
        )))
        .unwrap();
        let document = read(&format!("{}/documents/anchors-tree.json", vectors()));
        for profile_name in ["anchors_label_style.lml", "anchors_label_style.yaml"] {
            let profile = read(&format!("{}/profiles/{profile_name}", vectors()));
            let out = manifest_jsonld(&profile, &document, None).expect("JSON-LD manifest runs");
            let got: serde_json::Value = serde_json::from_str(&out).unwrap();
            let expected = expected_jsonld(&manifest);
            assert_eq!(
                serde_json::to_string(&got).unwrap(),
                serde_json::to_string(&expected).unwrap(),
                "{profile_name}"
            );
            let labels = got["labels"].as_array().expect("labels array");
            let c1 = labels
                .iter()
                .find(|entry| entry["element"] == "c1")
                .expect("c1 entry");
            assert_eq!(c1["anchor"], "clause-1");
            let s1 = labels
                .iter()
                .find(|entry| entry["element"] == "s1")
                .expect("s1 entry");
            assert_eq!(s1["anchor"], serde_json::Value::Null);
            assert!(s1.as_object().unwrap().contains_key("anchor"));
        }
    }

    #[test]
    fn manifest_jsonld_emits_the_envelope_when_nothing_is_labeled() {
        let profile = "\
schema: mn112/1
instances:
- name: DocContext
  type: LabelContext
  properties: { name: document }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: \"%n\" }
";
        let document = r#"{"root":{"type":"document","id":"doc","context":"DocContext"}}"#;
        let out = manifest_jsonld(profile, document, None).expect("empty JSON-LD manifest runs");
        let got: serde_json::Value = serde_json::from_str(&out).unwrap();
        assert_eq!(got["labels"], serde_json::json!([]));
        assert_eq!(got["@type"], "LabelManifest");
        assert_eq!(got["schema"], "kaleidl-label-manifest-jsonld/1");
        assert!(out.contains("\"labels\": []"), "{out}");
        assert!(out.ends_with('\n'));
        assert!(!out.ends_with("\n\n"));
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
        assert_eq!(
            session.result().manifest_jsonld_json(),
            manifest_jsonld(&profile, &document, None).expect("full JSON-LD manifest")
        );
        session
            .relabel(&[annex_index], parse_element(&annex))
            .expect("relabel");
        let source = load_profile_source(&profile).expect("loads");
        let full = manifest_json(source, &edited.to_string(), None).expect("full manifest");
        assert_eq!(session.result().manifest_json(), full);
        assert_eq!(
            session.result().manifest_jsonld_json(),
            manifest_jsonld(&profile, &edited.to_string(), None).expect("full JSON-LD manifest")
        );

        // The relabel path is validated like the core's.
        let err = match session.relabel(&[99], parse_element(&annex)) {
            Ok(_) => panic!("an out-of-range path must fail"),
            Err(err) => err,
        };
        assert!(err.to_string().contains("not in the labeled tree"));
    }

    #[test]
    fn a_wasm_session_exposes_the_jsonld_manifest() {
        let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
        let document = read(&format!("{}/documents/golden-tree.json", vectors()));
        let compiled = compile_profile_json(&profile).expect("compiles");
        let session = Session {
            inner: session_new(&compiled, &document, None).expect("session"),
        };
        assert_eq!(
            session.manifest_jsonld(),
            manifest_jsonld(&profile, &document, None).expect("JSON-LD manifest")
        );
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

    // The in-memory LML modules (kaleidl/kaleidl-rs#154): an entry
    // source imports modules from a files map keyed relative to the
    // base directory, compiling to the same envelope compile_profile
    // writes.

    const MODULE_BASE: &str = "LabelContext \"C\" {\n  name = \"c\"\n}\n\
        LabelTemplate \"T\" {\n  pattern = \"%n\"\n}\n\
        Labeller \"L\" {\n  id = \"l\"\n  type = \"clause\"\n  context = ref:(C)\n  \
        template = ref:(T)\n  sequence = ref:(DecimalNumericSequence)\n}\n";

    const MODULE_OVERRIDE_CHILD: &str = "import \"base.lml\"\n\n\
        override LabelTemplate \"T\" {\n  pattern = \"U%n\"\n}\n\n\
        LabelTemplate \"U\" {\n  pattern = \"U%n\"\n}\n";

    fn files_json(entries: &[(&str, &str)]) -> String {
        let map: serde_json::Map<String, serde_json::Value> = entries
            .iter()
            .map(|(path, source)| {
                (
                    path.to_string(),
                    serde_json::Value::String(source.to_string()),
                )
            })
            .collect();
        serde_json::Value::Object(map).to_string()
    }

    fn compiled_instance_names(compiled: &str) -> Vec<String> {
        load_compiled(compiled)
            .expect("the compiled envelope loads")
            .instances
            .iter()
            .map(|instance| instance.name.clone())
            .collect()
    }

    #[test]
    fn compile_profile_with_imports_compiles_the_modules_vector() {
        let dir = format!("{}/profiles/modules", vectors());
        let base = read(&format!("{dir}/base.lml"));
        let child = read(&format!("{dir}/child.lml"));
        let flat = read(&format!("{dir}/child.flat.lml"));
        let document = read(&format!("{}/documents/modules-tree.json", vectors()));
        let expected: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/modules-tree-labels.json",
            vectors()
        )))
        .unwrap();

        for (base_path, files) in [
            (
                ".",
                files_json(&[("base.lml", &base), ("child.lml", &child)]),
            ),
            (
                "profiles/modules",
                files_json(&[("base.lml", &base), ("child.lml", &child)]),
            ),
            (
                "profiles/modules",
                files_json(&[
                    ("profiles/modules/base.lml", &base),
                    ("profiles/modules/child.lml", &child),
                ]),
            ),
        ] {
            let compiled = compile_profile_with_imports_json(&child, base_path, &files)
                .expect("the modules compile");
            assert!(compiled.contains("kaleidl-profile-compiled/1"));
            // The compiled envelope is the same form compile_profile
            // writes: the flat twin compiles to the identical bytes.
            assert_eq!(compiled, compile_profile_json(&flat).unwrap());
            let labels: serde_json::Value =
                serde_json::from_str(&label_compiled_json(&compiled, &document, None).unwrap())
                    .unwrap();
            assert_eq!(labels, expected);
            let manifest = manifest_compiled_json(&compiled, &document, None).unwrap();
            assert_eq!(
                manifest,
                manifest_json(load_profile_source(&flat).unwrap(), &document, None).unwrap()
            );
        }
    }

    #[test]
    fn compile_profile_with_imports_resolves_nested_and_diamond_imports() {
        let mid = "import \"../base.lml\"\n\nLabelTemplate \"M\" {\n  pattern = \"M%n\"\n}\n";
        let files = files_json(&[
            ("base.lml", MODULE_BASE),
            ("sub/mid.lml", mid),
            ("diamond_a.lml", "import \"base.lml\"\n"),
            ("diamond_b.lml", "import \"base.lml\"\n"),
        ]);
        // Nested: the entry imports sub/mid.lml, which imports ../base.lml.
        let nested = compile_profile_with_imports_json("import \"sub/mid.lml\"\n", ".", &files)
            .expect("nested imports compile");
        assert_eq!(compiled_instance_names(&nested), ["C", "T", "L", "M"]);
        // Diamond: b and c import the same base, which loads once.
        let diamond = compile_profile_with_imports_json(
            "import \"diamond_a.lml\"\nimport \"diamond_b.lml\"\n",
            ".",
            &files,
        )
        .expect("the diamond compiles");
        assert_eq!(compiled_instance_names(&diamond), ["C", "T", "L"]);
    }

    #[test]
    fn compile_profile_with_imports_applies_overrides_in_place() {
        let files = files_json(&[
            ("base.lml", MODULE_BASE),
            ("child.lml", MODULE_OVERRIDE_CHILD),
        ]);
        let compiled = compile_profile_with_imports_json(MODULE_OVERRIDE_CHILD, ".", &files)
            .expect("the override compiles");
        assert_eq!(compiled_instance_names(&compiled), ["C", "T", "L", "U"]);
        let profile = load_compiled(&compiled).unwrap();
        let template = profile
            .instances
            .iter()
            .find(|instance| instance.name == "T")
            .unwrap();
        assert_eq!(template.prop_str("pattern"), Some("U%n"));
        // An override that changes the instance type is refused.
        let bad = "import \"base.lml\"\n\noverride LabelStyle \"L\" {\n  name = \"S\"\n}\n";
        let err =
            compile_profile_with_imports_json(bad, ".", &files).expect_err("type change refused");
        assert!(err.contains("changes its type"), "{err}");
    }

    #[test]
    fn compile_profile_with_imports_rejects_cycles_missing_absolute_and_escapes() {
        let cyclic = files_json(&[
            ("a.lml", "import \"b.lml\"\n"),
            ("b.lml", "import \"a.lml\"\n"),
        ]);
        let err =
            compile_profile_with_imports_json("import \"a.lml\"\n", ".", &cyclic).unwrap_err();
        assert!(err.contains("import cycle"), "{err}");

        let base = files_json(&[("base.lml", MODULE_BASE)]);
        let err =
            compile_profile_with_imports_json("import \"absent.lml\"\n", ".", &base).unwrap_err();
        assert!(err.contains("absent.lml"), "{err}");

        let err =
            compile_profile_with_imports_json("import \"/base.lml\"\n", ".", &base).unwrap_err();
        assert!(err.contains("absolute"), "{err}");

        let err =
            compile_profile_with_imports_json("import \"../base.lml\"\n", ".", &base).unwrap_err();
        assert!(err.contains("escapes the base directory"), "{err}");
        let nested = files_json(&[("sub/x.lml", "import \"../../base.lml\"\n")]);
        let err =
            compile_profile_with_imports_json("import \"sub/x.lml\"\n", ".", &nested).unwrap_err();
        assert!(err.contains("escapes the base directory"), "{err}");

        // A malformed files map is refused before loading.
        let err = compile_profile_with_imports_json("", ".", "[]").unwrap_err();
        assert!(err.contains("files_json"), "{err}");
        let err = compile_profile_with_imports_json("", ".", "{").unwrap_err();
        assert!(err.contains("files_json"), "{err}");
        let err = compile_profile_with_imports_json("", ".", r#"{"a.lml": 1}"#).unwrap_err();
        assert!(err.contains("files_json"), "{err}");
    }

    #[test]
    fn compiled_profiles_are_accepted_by_the_profile_entry_points() {
        // label_report_json on a compiled profile matches the source.
        let source = read(&format!("{}/profiles/anchors_label_style.lml", vectors()));
        let document = read(&format!("{}/documents/label-report-tree.json", vectors()));
        let expected: serde_json::Value =
            serde_json::from_str(&read(&format!("{}/expected/label-report.json", vectors())))
                .unwrap();
        let compiled = compile_profile_json(&source).unwrap();
        let from_source =
            label_report_output(load_profile_source(&source).unwrap(), &document, None).unwrap();
        let from_compiled =
            label_report_output(load_profile_source(&compiled).unwrap(), &document, None).unwrap();
        assert_eq!(from_compiled, from_source);
        let got: serde_json::Value = serde_json::from_str(&from_compiled).unwrap();
        assert_eq!(got, expected);

        // The other profile-taking entry points accept the envelope too
        // (compared on a document the strict labeling succeeds on).
        let strict_doc = read(&format!("{}/documents/anchors-tree.json", vectors()));
        assert_eq!(
            label_json(load_profile_source(&compiled).unwrap(), &strict_doc, None).unwrap(),
            label_json(load_profile_source(&source).unwrap(), &strict_doc, None).unwrap()
        );
        assert_eq!(
            manifest_json(load_profile_source(&compiled).unwrap(), &strict_doc, None).unwrap(),
            manifest_json(load_profile_source(&source).unwrap(), &strict_doc, None).unwrap()
        );
        assert_eq!(
            kaleidl::profile_to_lml(&load_profile_source(&compiled).unwrap()).unwrap(),
            kaleidl::profile_to_lml(&load_profile_source(&source).unwrap()).unwrap()
        );
        // A foreign compiled schema tag is refused as a compiled profile,
        // not parsed as LML.
        let err = load_profile_source(r#"{"schema":"kaleidl-profile-compiled/2","instances":[]}"#)
            .unwrap_err();
        assert!(err.contains("unsupported compiled profile schema"), "{err}");

        // A profile compiled with imports runs through label_report_json
        // without needing the grammar, matching the flattened source.
        let dir = format!("{}/profiles/modules", vectors());
        let base = read(&format!("{dir}/base.lml"));
        let child = read(&format!("{dir}/child.lml"));
        let flat = read(&format!("{dir}/child.flat.lml"));
        let modules_doc = read(&format!("{}/documents/modules-tree.json", vectors()));
        let compiled_imports = compile_profile_with_imports_json(
            &child,
            ".",
            &files_json(&[("base.lml", &base), ("child.lml", &child)]),
        )
        .unwrap();
        let from_imports = label_report_output(
            load_profile_source(&compiled_imports).unwrap(),
            &modules_doc,
            None,
        )
        .unwrap();
        let from_flat =
            label_report_output(load_profile_source(&flat).unwrap(), &modules_doc, None).unwrap();
        assert_eq!(from_imports, from_flat);
        let report: serde_json::Value = serde_json::from_str(&from_imports).unwrap();
        let expected_labels: serde_json::Value = serde_json::from_str(&read(&format!(
            "{}/expected/modules-tree-labels.json",
            vectors()
        )))
        .unwrap();
        assert_eq!(report["labels"], expected_labels);
        assert_eq!(report["errors"], serde_json::json!([]));
    }
}
