use kaleidl::{Element, Engine, Label, Profile};
use std::collections::HashMap;

fn parse_element(value: &serde_json::Value) -> Element {
    Element {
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

#[derive(serde::Deserialize)]
struct ExpectedEntry {
    assignment: String,
    reference: String,
}

struct VectorSet {
    profile: &'static str,
    document: &'static str,
    expected: &'static str,
    labels: Option<&'static str>,
}

const GOLDEN: VectorSet = VectorSet {
    profile: "iso_iec_label_style.yaml",
    document: "golden-tree.json",
    expected: "golden-tree-labels.json",
    labels: None,
};
const MULTI_ANNEX: VectorSet = VectorSet {
    profile: "iso_iec_label_style.yaml",
    document: "multi-annex-tree.json",
    expected: "multi-annex-tree-labels.json",
    labels: None,
};
const LIST_LEVELS: VectorSet = VectorSet {
    profile: "iso_iec_label_style.yaml",
    document: "list-levels-tree.json",
    expected: "list-levels-tree-labels.json",
    labels: None,
};
const DIRECTIVES: VectorSet = VectorSet {
    profile: "iso_iec_label_style.yaml",
    document: "directives-rules-tree.json",
    expected: "directives-rules-tree-labels.json",
    labels: None,
};
const VOCAB: VectorSet = VectorSet {
    profile: "vocab-label-style.yaml",
    document: "vocab-tree.json",
    expected: "vocab-tree-labels.json",
    labels: None,
};
const VOCAB_FR: VectorSet = VectorSet {
    profile: "vocab-label-style.yaml",
    document: "vocab-tree.json",
    expected: "vocab-tree-labels-fr.json",
    labels: Some("labels-fr.json"),
};
const MN112A: VectorSet = VectorSet {
    profile: "mn112a-label-style.yaml",
    document: "mn112a-tree.json",
    expected: "mn112a-tree-labels.json",
    labels: None,
};
const MN112A_FR: VectorSet = VectorSet {
    profile: "mn112a-label-style.yaml",
    document: "mn112a-tree.json",
    expected: "mn112a-tree-labels-fr.json",
    labels: Some("labels-fr.json"),
};
const SEQUENCES: VectorSet = VectorSet {
    profile: "mn112-sequences.yaml",
    document: "sequences-tree.json",
    expected: "sequences-tree-labels.json",
    labels: None,
};
const ZOO: VectorSet = VectorSet {
    profile: "sequence_zoo_label_style.yaml",
    document: "zoo-tree.json",
    expected: "zoo-tree-labels.json",
    labels: None,
};
const GB: VectorSet = VectorSet {
    profile: "gb_2020_label_style.yaml",
    document: "gb-tree.json",
    expected: "gb-tree-labels.json",
    labels: None,
};
const GB_TERMS: VectorSet = VectorSet {
    profile: "gb_2020_label_style.yaml",
    document: "gb-terms-tree.json",
    expected: "gb-terms-tree-labels.json",
    labels: None,
};
const JIS: VectorSet = VectorSet {
    profile: "jis_2019_label_style.yaml",
    document: "jis-tree.json",
    expected: "jis-tree-labels.json",
    labels: None,
};
const EXPLICIT_NUMBER: VectorSet = VectorSet {
    profile: "iso_iec_label_style.yaml",
    document: "explicit-number-tree.json",
    expected: "explicit-number-tree-labels.json",
    labels: None,
};
const NUMERALS_2: VectorSet = VectorSet {
    profile: "numerals_2_label_style.yaml",
    document: "numerals-2-tree.json",
    expected: "numerals-2-tree-labels.json",
    labels: None,
};
const LEDGER_FINANCIAL: VectorSet = VectorSet {
    profile: "chinese_ledger_financial_label_style.yaml",
    document: "ledger-financial-tree.json",
    expected: "ledger-financial-tree-labels.json",
    labels: None,
};
const I18N_SOTA: VectorSet = VectorSet {
    profile: "i18n_sota_label_style.yaml",
    document: "i18n-sota-tree.json",
    expected: "i18n-sota-tree-labels.json",
    labels: Some("i18n-sota-labels.json"),
};
const CLDR_PLURALS: VectorSet = VectorSet {
    profile: "cldr_plurals_label_style.yaml",
    document: "cldr-plurals-tree.json",
    expected: "cldr-plurals-tree-labels.json",
    labels: Some("cldr-plurals-labels.json"),
};
const MIXED_JOIN: VectorSet = VectorSet {
    profile: "mixed_join_label_style.yaml",
    document: "mixed-join-tree.json",
    expected: "mixed-join-tree-labels.json",
    labels: None,
};
const PARENT_SEPARATOR: VectorSet = VectorSet {
    profile: "parent_separator_label_style.yaml",
    document: "parent-separator-tree.json",
    expected: "parent-separator-tree-labels.json",
    labels: None,
};

fn vectors_dir() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

fn load_labels(name: &str) -> HashMap<String, String> {
    let text = std::fs::read_to_string(format!(
        "{}/documents/{}",
        vectors_dir(),
        name
    ))
    .expect("labels table");
    serde_json::from_str(&text).expect("labels parse")
}

fn assert_set(set: &VectorSet) {
    let vectors = vectors_dir();
    let profile_text = std::fs::read_to_string(format!(
        "{}/profiles/{}",
        vectors, set.profile
    ))
    .expect("profile vector");
    let profile: Profile = serde_yaml::from_str(&profile_text).expect("profile parse");
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{}/documents/{}", vectors, set.document))
            .expect("document vector"),
    )
    .expect("document parse");
    let expected_text = std::fs::read_to_string(format!(
        "{}/expected/{}",
        vectors, set.expected
    ))
    .expect("expected vector");
    let want: HashMap<String, ExpectedEntry> =
        serde_json::from_str(&expected_text).expect("expected parse");

    let tree = parse_element(&doc["root"]);
    let labels = set.labels.map(load_labels).unwrap_or_default();
    let mut engine = Engine::new(profile, labels).expect("engine build");
    engine.label(&tree).expect("label run");

    let got: HashMap<&String, (&str, &str)> = engine
        .labels
        .iter()
        .map(|(id, label)| (id, (label.value.as_str(), label.reference.as_str())))
        .collect();
    let want: HashMap<&String, (&str, &str)> = want
        .iter()
        .map(|(id, entry)| (id, (entry.assignment.as_str(), entry.reference.as_str())))
        .collect();
    assert_eq!(got, want, "vector set {} differs", set.expected);
}

#[test]
fn golden_tree_matches_reference() {
    assert_set(&GOLDEN);
}

#[test]
fn multi_annex_matches_reference() {
    assert_set(&MULTI_ANNEX);
}

#[test]
fn list_levels_matches_reference() {
    assert_set(&LIST_LEVELS);
}

#[test]
fn directives_rules_matches_reference() {
    assert_set(&DIRECTIVES);
}

#[test]
fn vocab_matches_reference() {
    assert_set(&VOCAB);
}

#[test]
fn vocab_fr_matches_reference() {
    assert_set(&VOCAB_FR);
}

#[test]
fn mn112a_matches_reference() {
    assert_set(&MN112A);
}

#[test]
fn mn112a_fr_matches_reference() {
    assert_set(&MN112A_FR);
}

#[test]
fn sequences_matches_reference() {
    assert_set(&SEQUENCES);
}

#[test]
fn zoo_matches_reference() {
    assert_set(&ZOO);
}

#[test]
fn gb_matches_reference() {
    assert_set(&GB);
}

#[test]
fn gb_terms_matches_reference() {
    assert_set(&GB_TERMS);
}

#[test]
fn jis_matches_reference() {
    assert_set(&JIS);
}

#[test]
fn explicit_number_tree_matches_reference() {
    assert_set(&EXPLICIT_NUMBER);
}

#[test]
fn amended_numerals_tree_matches_reference() {
    assert_set(&NUMERALS_2);
}

#[test]
fn ledger_financial_tree_matches_reference() {
    assert_set(&LEDGER_FINANCIAL);
}

#[test]
fn i18n_sota_tree_matches_reference() {
    assert_set(&I18N_SOTA);
}

#[test]
fn cldr_plurals_tree_matches_reference() {
    assert_set(&CLDR_PLURALS);
}

#[test]
fn mixed_join_tree_matches_reference() {
    assert_set(&MIXED_JOIN);
}

#[test]
fn parent_separator_tree_matches_reference() {
    assert_set(&PARENT_SEPARATOR);
}

#[test]
fn iso_reference_rule() {
    let vectors = vectors_dir();
    let profile_text = std::fs::read_to_string(format!(
        "{}/profiles/iso_iec_label_style.yaml",
        vectors
    ))
    .expect("profile vector");
    let profile: Profile = serde_yaml::from_str(&profile_text).expect("profile parse");
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!(
            "{}/documents/golden-tree.json",
            vectors
        ))
        .expect("document vector"),
    )
    .expect("document parse");
    let tree = parse_element(&doc["root"]);
    let mut engine =
        Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(&tree).expect("label run");
    let labels: HashMap<String, Label> = engine.labels.clone();
    assert_eq!(labels["scope"].reference, "Clause 1");
    assert_eq!(labels["general"].reference, "1.1");
    assert_eq!(labels["annex_a_intro"].reference, "Clause A.1");
}
