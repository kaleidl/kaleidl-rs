//! Focused parity tests for the correctness hazards the testsuite API
//! audit flagged on this port: the element_count_* condition family
//! (threshold semantics, first-true-wins selection, raise-on-unknown),
//! the typed SequenceExhaustedError, and the extension-dispatching
//! profile loader (both realizations derive the same instance data).

use kaleidl::{
    condition_holds, load_profile, load_yaml, Element, Engine, Error, Instance, Profile,
};
use std::collections::HashMap;

fn instance(name: &str, instance_type: &str, properties: serde_json::Value) -> Instance {
    Instance {
        name: name.to_string(),
        instance_type: instance_type.to_string(),
        properties,
    }
}

/// A context + note labeller whose template list carries the given
/// conditions (each template's pattern echoes its index), followed by
/// the unconditional fallback template.
fn conditional_profile(conditions: &[serde_json::Value]) -> Profile {
    let mut templates = Vec::new();
    let mut refs = Vec::new();
    for (index, condition) in conditions.iter().enumerate() {
        let name = format!("T{index}");
        refs.push(serde_json::json!({ "ref": name }));
        templates.push(instance(
            &name,
            "LabelTemplate",
            serde_json::json!({
                "pattern": format!("T{index}"),
                "condition": condition,
            }),
        ));
    }
    refs.push(serde_json::json!({ "ref": "Fallback" }));
    let mut instances = vec![
        instance(
            "Ctx",
            "LabelContext",
            serde_json::json!({ "name": "notes" }),
        ),
        instance(
            "NoteLabeller",
            "Labeller",
            serde_json::json!({
                "id": "note_labeller",
                "context": { "ref": "Ctx" },
                "type": "note",
                "template": refs,
            }),
        ),
        instance(
            "Fallback",
            "LabelTemplate",
            serde_json::json!({ "pattern": "FALLBACK" }),
        ),
    ];
    instances.extend(templates);
    Profile { instances }
}

/// A clause carrying `count` notes under the shared context.
fn notes_tree(count: usize) -> Element {
    let children = (1..=count)
        .map(|index| Element {
            etype: "note".into(),
            id: format!("note{index}"),
            context: None,
            definition: None,
            number: None,
            target: None,
            children: Vec::new(),
        })
        .collect();
    Element {
        etype: "clause".into(),
        id: "root".into(),
        context: Some("Ctx".into()),
        definition: None,
        number: None,
        target: None,
        children,
    }
}

fn template_labels(profile: &Profile, count: usize) -> Vec<String> {
    let mut engine = Engine::new(profile.clone(), HashMap::new()).expect("engine build");
    engine.label(&notes_tree(count)).expect("label run");
    (1..=count)
        .map(|index| engine.labels[&format!("note{index}")].value.clone())
        .collect()
}

#[test]
fn element_count_eq_matches_only_the_exact_count() {
    let profile = conditional_profile(&[serde_json::json!({
        "type": "element_count_eq", "threshold": 2
    })]);
    // One note: eq fails, the unconditional template is the fallback.
    assert_eq!(template_labels(&profile, 1), vec!["FALLBACK"]);
    // Exactly two notes: the conditional template wins for both.
    assert_eq!(template_labels(&profile, 2), vec!["T0", "T0"]);
    // Three notes: eq fails again — the fallback covers all.
    assert_eq!(
        template_labels(&profile, 3),
        vec!["FALLBACK", "FALLBACK", "FALLBACK"]
    );
}

#[test]
fn gt_and_lt_are_strict_and_the_first_true_condition_wins() {
    let profile = conditional_profile(&[
        serde_json::json!({ "type": "element_count_gt", "threshold": 2 }),
        serde_json::json!({ "type": "element_count_lt", "threshold": 2 }),
    ]);
    // One note: gt is false (2 not exceeded), lt holds.
    assert_eq!(template_labels(&profile, 1), vec!["T1"]);
    // Two notes: neither strict bound holds — the fallback wins.
    assert_eq!(template_labels(&profile, 2), vec!["FALLBACK", "FALLBACK"]);
    // Three notes: gt holds first.
    assert_eq!(template_labels(&profile, 3), vec!["T0", "T0", "T0"]);
}

#[test]
fn condition_holds_evaluates_the_three_count_types() {
    let at = |kind: &str| serde_json::json!({ "type": kind, "threshold": 2 });
    assert!(matches!(
        condition_holds(&at("element_count_gt"), 3),
        Ok(true)
    ));
    assert!(matches!(
        condition_holds(&at("element_count_gt"), 2),
        Ok(false)
    ));
    assert!(matches!(
        condition_holds(&at("element_count_eq"), 2),
        Ok(true)
    ));
    assert!(matches!(
        condition_holds(&at("element_count_eq"), 3),
        Ok(false)
    ));
    assert!(matches!(
        condition_holds(&at("element_count_lt"), 1),
        Ok(true)
    ));
    assert!(matches!(
        condition_holds(&at("element_count_lt"), 2),
        Ok(false)
    ));
}

#[test]
fn an_unknown_condition_type_raises_the_base_error() {
    let profile = conditional_profile(&[serde_json::json!({
        "type": "element_count_gte", "threshold": 2
    })]);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    let err = match engine.label(&notes_tree(2)) {
        Err(err) => err,
        Ok(_) => panic!("an unknown condition type must raise"),
    };
    match err {
        Error::Other(message) => assert!(
            message.contains("unknown label context condition type"),
            "{message}"
        ),
        other => panic!("expected the base error variant, got {other:?}"),
    }
}

#[test]
fn an_exhausted_character_sequence_raises_sequence_exhausted() {
    let profile = Profile {
        instances: vec![
            instance(
                "Ctx",
                "LabelContext",
                serde_json::json!({ "name": "notes" }),
            ),
            instance(
                "Seq",
                "CharacterSequence",
                serde_json::json!({ "characters": ["A"], "expansion_rule": "none" }),
            ),
            instance(
                "NoteLabeller",
                "Labeller",
                serde_json::json!({
                    "id": "note_labeller",
                    "context": { "ref": "Ctx" },
                    "type": "note",
                    "sequence": { "ref": "Seq" },
                    "template": [{ "ref": "T" }],
                }),
            ),
            instance("T", "LabelTemplate", serde_json::json!({ "pattern": "%n" })),
        ],
    };
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    let err = match engine.label(&notes_tree(2)) {
        Err(err) => err,
        Ok(_) => panic!("expansion_rule none past the end must raise"),
    };
    match err {
        Error::SequenceExhausted(_) => {}
        other => panic!("expected SequenceExhausted, got {other:?}"),
    }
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
fn load_profile_dispatches_both_realizations_to_the_same_instance_data() {
    let vectors = format!("{}/vectors", env!("CARGO_MANIFEST_DIR"));
    let yaml = load_profile(&format!("{vectors}/profiles/iso_iec_label_style.yaml"))
        .expect("the YAML realization must load");
    let lml = load_profile(&format!("{vectors}/profiles/iso_iec_label_style.lml"))
        .expect("the LML realization must load");
    assert_eq!(yaml.instances.len(), lml.instances.len());
    let names = |profile: &Profile| -> Vec<(String, String)> {
        let mut entries: Vec<_> = profile
            .instances
            .iter()
            .map(|instance| (instance.name.clone(), instance.instance_type.clone()))
            .collect();
        entries.sort();
        entries
    };
    assert_eq!(names(&yaml), names(&lml));
}

#[test]
fn both_realizations_drive_the_engine_to_the_same_labels() {
    let vectors = format!("{}/vectors", env!("CARGO_MANIFEST_DIR"));
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{vectors}/documents/golden-tree.json"))
            .expect("document vector"),
    )
    .expect("document parse");
    let tree = parse_element(&doc["root"]);
    let yaml = load_profile(&format!("{vectors}/profiles/iso_iec_label_style.yaml"))
        .expect("the YAML realization must load");
    let lml = load_profile(&format!("{vectors}/profiles/iso_iec_label_style.lml"))
        .expect("the LML realization must load");
    let mut yaml_engine = Engine::new(yaml, HashMap::new()).expect("engine build");
    yaml_engine.label(&tree).expect("yaml label run");
    let mut lml_engine = Engine::new(lml, HashMap::new()).expect("engine build");
    lml_engine.label(&tree).expect("lml label run");
    assert_eq!(yaml_engine.labels, lml_engine.labels);
}

#[test]
fn a_yaml_source_parses_through_load_yaml_and_a_broken_one_raises_parse() {
    let profile =
        load_yaml("schema: mn112/1\ninstances:\n- name: S\n  type: LabelStyle\n  properties: {}\n")
            .expect("the YAML source must load");
    assert_eq!(profile.instances[0].name, "S");
    match load_yaml("{ broken: [") {
        Err(Error::Parse(_)) => {}
        other => panic!("expected ParseError, got {other:?}"),
    }
}
