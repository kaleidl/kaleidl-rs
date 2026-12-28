//! The compiled-profile cache (kaleidl/kaleidl-rs#86): a profile compiled
//! by `profile_to_compiled` reloads through `load_profile_compiled` as
//! the identical Profile — for every vector profile in both
//! realizations — labels identically, and is refused when its schema tag
//! is unknown or its content would not pass the loaders' validation.

use kaleidl::{load_profile, load_profile_compiled, profile_to_compiled, Element, Engine, Error};
use std::collections::HashMap;

fn vectors() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|err| panic!("{path}: {err}"))
}

fn profile_paths() -> Vec<String> {
    let mut paths: Vec<String> = std::fs::read_dir(format!("{}/profiles", vectors()))
        .expect("profiles dir")
        .map(|entry| entry.expect("entry").path().to_string_lossy().to_string())
        .filter(|path| path.ends_with(".lml") || path.ends_with(".yaml"))
        .collect();
    paths.sort();
    paths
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

#[test]
fn every_vector_profile_round_trips_through_the_compiled_form() {
    let paths = profile_paths();
    assert!(paths.len() >= 20, "the vector profiles were found");
    for path in paths {
        let source = load_profile(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let bytes = profile_to_compiled(&source).expect("compiles");
        let compiled = load_profile_compiled(&bytes).unwrap_or_else(|err| panic!("{path}: {err}"));
        assert_eq!(
            compiled, source,
            "{path}: the compiled form restores the parsed profile"
        );
        // Compiling is deterministic: the same profile, the same bytes.
        assert_eq!(
            profile_to_compiled(&compiled).unwrap(),
            bytes,
            "{path}: stable bytes"
        );
    }
}

#[test]
fn a_compiled_profile_labels_like_its_source() {
    let profile = load_profile(&format!("{}/profiles/iso_iec_label_style.lml", vectors())).unwrap();
    let compiled = load_profile_compiled(&profile_to_compiled(&profile).unwrap()).unwrap();
    let tree = parse_element(
        &serde_json::from_str::<serde_json::Value>(&read(&format!(
            "{}/documents/golden-tree.json",
            vectors()
        )))
        .unwrap()["root"],
    );
    let expected: serde_json::Value = serde_json::from_str(&read(&format!(
        "{}/expected/golden-tree-labels.json",
        vectors()
    )))
    .unwrap();

    let mut engine = Engine::new(compiled, HashMap::new()).unwrap();
    engine.label(&tree).unwrap();
    let got: serde_json::Value = serde_json::to_value(engine.result().manifest()).unwrap();
    let two_forms: serde_json::Map<String, serde_json::Value> = got
        .as_object()
        .unwrap()
        .iter()
        .map(|(id, entry)| {
            (
                id.clone(),
                serde_json::json!({
                    "assignment": entry["assignment"],
                    "reference": entry["reference"],
                }),
            )
        })
        .collect();
    assert_eq!(
        serde_json::Value::Object(two_forms),
        expected,
        "the compiled profile labels the golden tree exactly"
    );
}

#[test]
fn compiled_load_rejects_an_unknown_schema_tag() {
    let profile =
        load_profile(&format!("{}/profiles/iso_iec_label_style.yaml", vectors())).unwrap();
    let mut value: serde_json::Value =
        serde_json::from_slice(&profile_to_compiled(&profile).unwrap()).unwrap();
    value["schema"] = "kaleidl-profile-compiled/2".into();
    let err = load_profile_compiled(&serde_json::to_vec(&value).unwrap()).unwrap_err();
    match err {
        Error::Parse(message) => assert!(
            message.0.contains("unsupported compiled profile schema"),
            "{message}"
        ),
        other => panic!("expected a parse error, got {other}"),
    }
}

#[test]
fn compiled_load_rejects_bytes_that_are_not_a_compiled_profile() {
    for bytes in [b"{}".to_vec(), b"not json".to_vec(), Vec::new()] {
        assert!(
            matches!(load_profile_compiled(&bytes), Err(Error::Parse(_))),
            "{bytes:?} must be refused as a parse failure"
        );
    }
}

#[test]
fn compiled_load_applies_the_loaders_validation() {
    let profile =
        load_profile(&format!("{}/profiles/iso_iec_label_style.yaml", vectors())).unwrap();
    let mut value: serde_json::Value =
        serde_json::from_slice(&profile_to_compiled(&profile).unwrap()).unwrap();
    let labeller = value["instances"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|instance| instance["type"] == "Labeller")
        .expect("a labeller in the profile");
    labeller["properties"]["sequence"] = serde_json::json!({ "ref": "NoSuchSequence" });
    let bytes = serde_json::to_vec(&value).unwrap();
    let err = load_profile_compiled(&bytes).expect_err("an unresolved reference must be refused");
    assert!(
        matches!(err, Error::Resolution(_)),
        "expected a resolution error, got {err}"
    );
}
