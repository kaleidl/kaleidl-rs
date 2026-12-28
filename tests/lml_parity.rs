//! LML loading equivalence: the textual MN 112 realization must land
//! on the same engine semantics as the YAML path. The golden
//! expectation is the same vector set the YAML profile passes
//! (vectors/expected), so any drift between the two loaders fails
//! here, not downstream. Mirrors kaleidl-ts test/lml.test.ts.

use kaleidl::{load_lml_file, Element, Engine};
use std::collections::HashMap;

fn vectors_dir() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

fn parse_element(value: &serde_json::Value) -> Element {
    Element {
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

#[derive(serde::Deserialize)]
struct ExpectedEntry {
    assignment: String,
    reference: String,
}

fn assert_lml_vector(document: &str, expected: &str) {
    assert_lml_vector_for("iso_iec_label_style.lml", document, expected)
}

fn assert_lml_vector_for(profile_file: &str, document: &str, expected: &str) {
    let vectors = vectors_dir();
    let profile = load_lml_file(&format!("{vectors}/profiles/{profile_file}"))
        .expect("the LML profile must load");
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{vectors}/documents/{document}")).expect("document"),
    )
    .expect("document parse");
    let tree = parse_element(&doc["root"]);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(&tree).expect("label run");

    let want_text =
        std::fs::read_to_string(format!("{vectors}/expected/{expected}")).expect("expected");
    let want: HashMap<String, ExpectedEntry> =
        serde_json::from_str(&want_text).expect("expected parse");

    let got: HashMap<&String, (&str, &str)> = engine
        .labels
        .iter()
        .map(|(id, label)| (id, (label.value.as_str(), label.reference.as_str())))
        .collect();
    let want: HashMap<&String, (&str, &str)> = want
        .iter()
        .map(|(id, entry)| (id, (entry.assignment.as_str(), entry.reference.as_str())))
        .collect();
    assert_eq!(got, want, "LML vector set {expected} differs");
}

#[test]
fn the_lml_profile_reproduces_the_golden_yaml_vector_exactly() {
    assert_lml_vector("golden-tree.json", "golden-tree-labels.json");
}

#[test]
fn the_lml_profile_reproduces_the_multi_annex_yaml_vector_exactly() {
    assert_lml_vector("multi-annex-tree.json", "multi-annex-tree-labels.json");
}

#[test]
fn the_lml_profile_reproduces_the_conditional_template_vector_exactly() {
    assert_lml_vector(
        "directives-rules-tree.json",
        "directives-rules-tree-labels.json",
    );
}

#[test]
fn the_amended_numerals_lml_profile_reproduces_the_yaml_vector_exactly() {
    // The amended-numerals profile is the SSOT of its vector set; its
    // YAML realization passes the same expected map in the golden parity
    // suite, so the two realizations agree on the labels too.
    assert_lml_vector_for(
        "numerals_2_label_style.lml",
        "numerals-2-tree.json",
        "numerals-2-tree-labels.json",
    );
}

#[test]
fn the_artifact_seal_matches_the_published_snapshot() {
    assert_eq!(
        kaleidl::LML_ARTIFACT_CHECKSUM,
        "sha256:1b1e67d30004c56b6dffc487ba901b95e9629a3d840c695462ec5ce4ba48e018"
    );
}
