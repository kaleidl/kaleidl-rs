//! JSON-LD label manifest (kaleidl/kaleidl-rs#161): the
//! `kaleidl-label-manifest-jsonld/1` projection of the label manifest —
//! fixed key order, the manifest's records, ordering and id rules, and
//! the envelope's empty form.

use kaleidl::{
    load_profile, load_yaml, Element, Engine, Profile, MANIFEST_JSONLD_SCHEMA,
    MANIFEST_JSONLD_VOCAB,
};
use std::collections::HashMap;

const ENTRY_KEYS: [&str; 9] = [
    "@type",
    "element",
    "assignment",
    "reference",
    "hierarchical",
    "sequence_value",
    "position",
    "labeller_id",
    "anchor",
];

fn vectors() -> String {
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

fn element(etype: &str, id: &str, context: Option<&str>) -> Element {
    Element {
        etype: etype.into(),
        id: id.into(),
        context: context.map(str::to_string),
        definition: None,
        number: None,
        target: None,
        children: Vec::new(),
    }
}

fn read_json(name: &str) -> serde_json::Value {
    serde_json::from_str(
        &std::fs::read_to_string(format!("{}/{}", vectors(), name))
            .unwrap_or_else(|err| panic!("{name}: {err}")),
    )
    .unwrap_or_else(|err| panic!("{name}: {err}"))
}

fn read_profile(name: &str) -> Profile {
    load_profile(&format!("{}/profiles/{}", vectors(), name))
        .unwrap_or_else(|err| panic!("{name}: {err}"))
}

fn json_object_keys(value: &serde_json::Value) -> Vec<&str> {
    value
        .as_object()
        .expect("a JSON object")
        .keys()
        .map(String::as_str)
        .collect()
}

/// The JSON-LD envelope the format derives from a manifest map: the
/// projection the tests hold each run to, built independently of the
/// core's code under test.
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

/// Compares two JSON values byte-for-byte (serde_json's map equality is
/// order-insensitive; the format's key order is normative).
fn assert_same_json(got: &serde_json::Value, want: &serde_json::Value) {
    assert_eq!(
        serde_json::to_string(got).unwrap(),
        serde_json::to_string(want).unwrap()
    );
}

#[test]
fn golden_tree_jsonld_is_the_manifest_projection_in_document_order() {
    let want = read_json("expected/golden-tree-manifest.json");
    let document = read_json("documents/golden-tree.json");
    let root = parse_element(&document["root"]);
    let mut jsonld_outputs = Vec::new();
    for profile_name in ["iso_iec_label_style.yaml", "iso_iec_label_style.lml"] {
        let profile = read_profile(profile_name);
        let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
        engine.label(&root).expect("label run");
        let result = engine.result();

        let jsonld = result.manifest_jsonld();
        let expected = expected_jsonld(&want);
        assert_same_json(&jsonld, &expected);
        assert_eq!(
            json_object_keys(&jsonld),
            ["@context", "@type", "schema", "labels"]
        );

        // The context: the Kaleidl vocabulary, `labels` as a list.
        let context = &jsonld["@context"];
        assert_eq!(json_object_keys(context), ["@vocab", "labels"]);
        assert_eq!(context["@vocab"], MANIFEST_JSONLD_VOCAB);
        assert_eq!(context["@vocab"], "https://www.kaleidl.org/ns#");
        assert_eq!(
            context["labels"],
            serde_json::json!({"@container": "@list"})
        );
        assert_eq!(jsonld["@type"], "LabelManifest");
        assert_eq!(jsonld["schema"], MANIFEST_JSONLD_SCHEMA);
        assert_eq!(jsonld["schema"], "kaleidl-label-manifest-jsonld/1");

        // One ElementLabel per manifest entry, in the manifest's order
        // and under its rules, every entry key in the fixed order.
        let labels = jsonld["labels"].as_array().expect("labels array");
        let manifest_entries: Vec<(&String, &serde_json::Value)> =
            want.as_object().expect("manifest object").iter().collect();
        assert_eq!(labels.len(), manifest_entries.len());
        for (entry, (id, record)) in labels.iter().zip(&manifest_entries) {
            assert_eq!(json_object_keys(entry), ENTRY_KEYS, "{id}");
            assert_eq!(entry["@type"], "ElementLabel", "{id}");
            assert_eq!(entry["element"], id.as_str(), "{id}");
            for key in &ENTRY_KEYS[2..] {
                assert_eq!(&entry[*key], &record[*key], "{id}.{key}");
            }
        }
        // The document order is the manifest's own key order.
        let elements: Vec<&str> = labels
            .iter()
            .map(|entry| entry["element"].as_str().expect("element id"))
            .collect();
        let manifest = result.manifest();
        let manifest_keys: Vec<&str> = manifest
            .as_object()
            .expect("manifest object")
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(elements, manifest_keys);

        // The spec's worked first entry, the golden tree's first clause.
        assert_eq!(
            labels[0],
            serde_json::json!({
                "@type": "ElementLabel",
                "element": "scope",
                "assignment": "1",
                "reference": "Clause 1",
                "hierarchical": "1",
                "sequence_value": "1",
                "position": 1,
                "labeller_id": "clause_labeller",
                "anchor": null,
            })
        );

        // Pretty-printed with 2-space indent and one trailing newline.
        let text = result.manifest_jsonld_json();
        assert!(text.ends_with('\n'));
        assert!(!text.ends_with("\n\n"), "exactly one trailing newline");
        assert_eq!(
            text,
            format!("{}\n", serde_json::to_string_pretty(&expected).unwrap())
        );
        assert!(text.contains("\n  \"@context\": {\n"), "{text}");
        assert!(
            text.contains("\n    \"@vocab\": \"https://www.kaleidl.org/ns#\",\n"),
            "{text}"
        );
        assert!(
            text.contains("\n      \"@container\": \"@list\"\n"),
            "{text}"
        );
        assert!(text.contains("\n  \"labels\": [\n"), "{text}");
        assert_eq!(
            serde_json::from_str::<serde_json::Value>(&text).unwrap(),
            jsonld
        );
        jsonld_outputs.push(text);
    }
    assert_eq!(
        jsonld_outputs[0], jsonld_outputs[1],
        "the LML and YAML realizations give the same JSON-LD manifest"
    );
}

#[test]
fn jsonld_carries_present_and_null_anchors() {
    let want = read_json("expected/anchors-tree-manifest.json");
    let document = read_json("documents/anchors-tree.json");
    let root = parse_element(&document["root"]);
    for profile_name in ["anchors_label_style.lml", "anchors_label_style.yaml"] {
        let profile = read_profile(profile_name);
        let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
        engine.label(&root).expect("label run");
        let result = engine.result();

        let jsonld = result.manifest_jsonld();
        assert_same_json(&jsonld, &expected_jsonld(&want));

        let labels = jsonld["labels"].as_array().expect("labels array");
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
        // Every entry carries the anchor member: a string or null.
        for entry in labels {
            let anchor = &entry["anchor"];
            assert!(
                anchor.is_null() || anchor.is_string(),
                "{}: invalid anchor {anchor}",
                entry["element"]
            );
        }
    }
}

#[test]
fn elements_without_an_id_are_omitted_and_a_repeated_id_keeps_its_first_position_with_the_last_label(
) {
    let profile = load_yaml(
        r#"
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
    anchor: "clause-%n"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "x", None)); // 1
    root.add_child(element("clause", "", None)); // 2, idless
    root.add_child(element("clause", "y", None)); // 3
    root.add_child(element("clause", "x", None)); // 4, repeated id
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(&root).expect("label run");
    let result = engine.result();

    // Same rules as the manifest: the idless clause is omitted; the
    // repeated id keeps its first position and takes the last label.
    let manifest = result.manifest();
    let manifest_keys: Vec<&str> = manifest
        .as_object()
        .expect("manifest object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(manifest_keys, ["x", "y"]);
    assert_eq!(manifest["x"]["assignment"], "4");
    assert_eq!(manifest["y"]["assignment"], "3");
    assert!(!manifest.as_object().unwrap().contains_key(""));

    let jsonld = result.manifest_jsonld();
    assert_same_json(&jsonld, &expected_jsonld(&manifest));
    let labels = jsonld["labels"].as_array().expect("labels array");
    assert_eq!(labels.len(), 2);
    assert_eq!(labels[0]["element"], "x");
    assert_eq!(labels[0]["assignment"], "4");
    assert_eq!(labels[0]["position"], 4);
    assert_eq!(labels[0]["anchor"], "clause-4");
    assert_eq!(labels[1]["element"], "y");
    assert_eq!(labels[1]["assignment"], "3");
    assert_eq!(labels[1]["anchor"], "clause-3");
    for entry in labels {
        assert_eq!(json_object_keys(entry), ENTRY_KEYS);
        assert_ne!(entry["element"], "");
    }
}

#[test]
fn an_empty_manifest_still_emits_the_envelope_with_an_empty_labels_array() {
    let profile = load_yaml(
        r#"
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
  properties: { pattern: "%n" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("note", "n1", None));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(&root).expect("label run");
    let result = engine.result();
    assert!(result.is_empty());
    assert_eq!(result.manifest(), serde_json::json!({}));

    let jsonld = result.manifest_jsonld();
    assert_eq!(jsonld, expected_jsonld(&serde_json::json!({})));
    assert_eq!(
        json_object_keys(&jsonld),
        ["@context", "@type", "schema", "labels"]
    );
    assert_eq!(jsonld["@type"], "LabelManifest");
    assert_eq!(jsonld["schema"], "kaleidl-label-manifest-jsonld/1");
    assert_eq!(jsonld["labels"], serde_json::json!([]));

    let text = result.manifest_jsonld_json();
    assert!(text.contains("\"labels\": []"), "{text}");
    assert!(text.ends_with('\n'));
    assert!(!text.ends_with("\n\n"));
    assert_eq!(
        text,
        format!("{}\n", serde_json::to_string_pretty(&jsonld).unwrap())
    );
}
