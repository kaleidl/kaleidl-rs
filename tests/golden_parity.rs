use ladl_rs::{Element, Engine, Profile};
use std::collections::HashMap;

fn parse_element(value: &serde_json::Value) -> Element {
    Element {
        etype: value["type"].as_str().unwrap_or("").to_string(),
        id: value["id"].as_str().unwrap_or("").to_string(),
        context: value["context"].as_str().map(str::to_string),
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

fn load_vectors() -> (Profile, Element, HashMap<String, ExpectedEntry>) {
    let vectors = format!("{}/vectors", env!("CARGO_MANIFEST_DIR"));
    let profile_text = std::fs::read_to_string(format!(
        "{}/profiles/iso_iec_label_style.yaml",
        vectors
    ))
    .expect("profile vector");
    let profile: Profile = serde_yaml::from_str(&profile_text).expect("profile parse");
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{}/documents/golden-tree.json", vectors))
            .expect("document vector"),
    )
    .expect("document parse");
    let expected: HashMap<String, ExpectedEntry> = serde_json::from_str(
        &std::fs::read_to_string(format!("{}/expected/golden-tree-labels.json", vectors))
            .expect("expected vector"),
    )
    .expect("expected parse");
    (profile, parse_element(&doc["root"]), expected)
}

#[test]
fn golden_tree_parity() {
    let (profile, tree, expected) = load_vectors();
    let mut engine = Engine::new(&profile);
    engine.label(&tree);
    let got: HashMap<&String, (&str, &str)> = engine
        .labels
        .iter()
        .map(|(id, label)| (id, (label.value.as_str(), label.reference.as_str())))
        .collect();
    let want: HashMap<&String, (&str, &str)> = expected
        .iter()
        .map(|(id, entry)| (id, (entry.assignment.as_str(), entry.reference.as_str())))
        .collect();
    assert_eq!(got, want, "label map differs from the golden vectors");
}

#[test]
fn iso_reference_rule() {
    let (profile, tree, _) = load_vectors();
    let mut engine = Engine::new(&profile);
    engine.label(&tree);
    let labels = &engine.labels;
    assert_eq!(labels["scope"].reference, "Clause 1");
    assert_eq!(labels["general"].reference, "1.1");
    assert_eq!(labels["annex_a_intro"].reference, "Clause A.1");
}
