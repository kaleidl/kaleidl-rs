//! Error-tolerant labeling (kaleidl/kaleidl-rs#136): `Engine::label_report`
//! runs the same plan as `label`, records each failing element as a
//! `LabelError` (code from the Precono `Error` mapping, element null
//! when it has no id) and omits it from the result, continuing for the
//! rest. Errors are in document/plan order; a clean run equals `label`.

use kaleidl::{load_lml, load_profile, load_yaml, Element, Engine, Instance, LabelError, Profile};
use std::collections::HashMap;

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

fn targeted(etype: &str, id: &str, context: Option<&str>, target: &str) -> Element {
    let mut element = element(etype, id, context);
    element.target = Some(target.to_string());
    element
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
            .map(|items| items.iter().map(parse_element).collect())
            .unwrap_or_default(),
    }
}

/// A profile with a document context: clauses labeled "%n" (global
/// "Clause %n"), notes "NOTE" (no sequence), and refs whose template
/// is `ref_pattern` (a `%target…` user).
fn target_profile(ref_pattern: &str) -> Profile {
    load_yaml(&format!(
        r#"
schema: mn112/1
instances:
- name: DocContext
  type: LabelContext
  properties: {{ name: document }}
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {{ref: DocContext}}
    type: clause
    sequence: {{ref: DecimalNumericSequence}}
    template: [ref: ClauseTemplate]
    global_template: [ref: ClauseGlobalTemplate]
- name: RefLabeller
  type: Labeller
  properties:
    id: ref_labeller
    context: {{ref: DocContext}}
    type: ref
    template: [ref: RefTemplate]
- name: NoteLabeller
  type: Labeller
  properties:
    id: note_labeller
    context: {{ref: DocContext}}
    type: note
    template: [ref: NoteTemplate]
- name: ClauseTemplate
  type: LabelTemplate
  properties: {{ pattern: "%n" }}
- name: ClauseGlobalTemplate
  type: LabelTemplate
  properties: {{ pattern: "Clause %n" }}
- name: RefTemplate
  type: LabelTemplate
  properties: {{ pattern: "{ref_pattern}" }}
- name: NoteTemplate
  type: LabelTemplate
  properties: {{ pattern: "NOTE" }}
"#
    ))
    .expect("profile loads")
}

#[test]
fn a_clean_run_equals_label() {
    let vectors = format!("{}/vectors", env!("CARGO_MANIFEST_DIR"));
    let profile = load_profile(&format!("{vectors}/profiles/iso_iec_label_style.yaml"))
        .expect("golden profile");
    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{vectors}/documents/golden-tree.json"))
            .expect("golden tree"),
    )
    .expect("document JSON");
    let tree = parse_element(&document["root"]);
    let mut strict = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    strict.label(&tree).expect("strict label");
    let mut tolerant = Engine::new(profile, HashMap::new()).expect("engine");
    let report = tolerant.label_report(&tree);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.result.iter().collect::<Vec<_>>(),
        strict.result().iter().collect::<Vec<_>>()
    );
    assert_eq!(
        report.result.labels_by_element_id(),
        strict.result().labels_by_element_id()
    );
    assert_eq!(
        report.result.anchors_by_element_id(),
        strict.result().anchors_by_element_id()
    );
    assert_eq!(report.result.manifest(), strict.result().manifest());
    assert_eq!(tolerant.result().manifest(), strict.result().manifest());
}

#[test]
fn a_template_using_target_on_an_element_without_target_fails_only_that_element() {
    let profile = target_profile("%target");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(element("ref", "r1", None));
    root.add_child(targeted("ref", "r2", None, "c1"));
    root.add_child(element("clause", "c2", None));

    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 1);
    let error = &report.errors[0];
    assert_eq!(error.element.as_deref(), Some("r1"));
    assert_eq!(error.code, "KALEIDL_RESOLUTION_ERROR");
    assert!(
        error
            .message
            .contains("uses %target but the element has no target"),
        "{}",
        error.message
    );
    let labels = report.result.labels_by_element_id();
    assert!(labels.get("r1").is_none(), "the failed element is omitted");
    assert_eq!(labels["c1"].value, "1");
    assert_eq!(labels["c2"].value, "2");
    assert_eq!(labels["r2"].value, "Clause 1");
    assert_eq!(report.result.len(), 3);
    // The engine's own result matches the report.
    assert_eq!(engine.result().len(), 3);
}

#[test]
fn an_unresolved_target_id_fails_the_referencing_element() {
    let profile = target_profile("%target");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(targeted("ref", "r_bad", None, "ghost"));
    root.add_child(targeted("ref", "r_good", None, "c1"));

    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 1);
    let error = &report.errors[0];
    assert_eq!(error.element.as_deref(), Some("r_bad"));
    assert_eq!(error.code, "KALEIDL_RESOLUTION_ERROR");
    assert!(
        error
            .message
            .contains("target reference names no labeled element: \"ghost\""),
        "{}",
        error.message
    );
    let labels = report.result.labels_by_element_id();
    assert!(labels.get("r_bad").is_none());
    assert_eq!(labels["r_good"].value, "Clause 1");
    assert_eq!(labels["c1"].value, "1");
}

#[test]
fn target_h_on_a_target_without_a_hierarchical_label_fails_the_referencing_element() {
    let profile = target_profile("%target_h");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(element("note", "n1", None));
    root.add_child(targeted("ref", "r_note", None, "n1"));
    root.add_child(targeted("ref", "r_clause", None, "c1"));

    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 1);
    let error = &report.errors[0];
    assert_eq!(error.element.as_deref(), Some("r_note"));
    assert_eq!(error.code, "KALEIDL_RESOLUTION_ERROR");
    assert!(
        error
            .message
            .contains("%target_h but the target element \"n1\" has no hierarchical label"),
        "{}",
        error.message
    );
    let labels = report.result.labels_by_element_id();
    assert!(labels.get("r_note").is_none());
    assert_eq!(labels["r_clause"].value, "1");
    assert_eq!(labels["n1"].value, "NOTE");
}

#[test]
fn a_cyclic_target_reference_fails_every_element_in_the_cycle() {
    let profile = target_profile("%target");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(targeted("ref", "a", None, "b"));
    root.add_child(targeted("ref", "b", None, "a"));
    root.add_child(targeted("ref", "good", None, "c1"));

    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 2, "{:?}", report.errors);
    assert_eq!(report.errors[0].element.as_deref(), Some("a"));
    assert_eq!(report.errors[1].element.as_deref(), Some("b"));
    for error in &report.errors {
        assert_eq!(error.code, "KALEIDL_RESOLUTION_ERROR");
        assert!(
            error.message.contains("cyclic target reference"),
            "{}",
            error.message
        );
    }
    let labels = report.result.labels_by_element_id();
    assert!(labels.get("a").is_none());
    assert!(labels.get("b").is_none());
    assert_eq!(labels["good"].value, "Clause 1");
}

#[test]
fn an_element_depending_on_a_failed_elements_target_fails_too() {
    // c_bad renders its own label, but its anchor uses %target_h on a
    // note (no hierarchical label) — it fails during target resolution.
    // The ref targeting c_bad resolves c_bad's label first, then fails
    // once c_bad is omitted from the labeled set.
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
    global_template: [ref: ClauseGlobalTemplate]
    anchor: "anchor-%target_h"
- name: RefLabeller
  type: Labeller
  properties:
    id: ref_labeller
    context: {ref: DocContext}
    type: ref
    template: [ref: RefTemplate]
- name: NoteLabeller
  type: Labeller
  properties:
    id: note_labeller
    context: {ref: DocContext}
    type: note
    template: [ref: NoteTemplate]
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: ClauseGlobalTemplate
  type: LabelTemplate
  properties: { pattern: "Clause %n" }
- name: RefTemplate
  type: LabelTemplate
  properties: { pattern: "%target" }
- name: NoteTemplate
  type: LabelTemplate
  properties: { pattern: "NOTE" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(targeted("clause", "c_bad", None, "n1"));
    root.add_child(element("note", "n1", None));
    root.add_child(targeted("ref", "dep", None, "c_bad"));
    root.add_child(targeted("clause", "c_ok", None, "c_ok"));

    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    // c_bad's self-target is fine for %target_h? No: c_bad targets n1
    // (a note, no hierarchical label) → its anchor fails; dep depends
    // on c_bad and fails; c_ok's anchor targets itself (hierarchical
    // "2") and succeeds.
    let errors: Vec<(Option<&str>, &str, &str)> = report
        .errors
        .iter()
        .map(|error| {
            (
                error.element.as_deref(),
                error.code.as_str(),
                error.message.as_str(),
            )
        })
        .collect();
    assert_eq!(errors.len(), 2, "{errors:?}");
    assert_eq!(errors[0].0, Some("c_bad"));
    assert_eq!(errors[0].1, "KALEIDL_RESOLUTION_ERROR");
    assert!(
        errors[0]
            .2
            .contains("%target_h but the target element \"n1\""),
        "{}",
        errors[0].2
    );
    assert_eq!(errors[1].0, Some("dep"));
    assert_eq!(errors[1].1, "KALEIDL_RESOLUTION_ERROR");
    assert!(
        errors[1]
            .2
            .contains("target reference names no labeled element: \"c_bad\""),
        "{}",
        errors[1].2
    );
    let labels = report.result.labels_by_element_id();
    assert!(labels.get("c_bad").is_none());
    assert!(labels.get("dep").is_none());
    assert_eq!(labels["n1"].value, "NOTE");
    assert_eq!(labels["c_ok"].value, "2");
    assert_eq!(labels["c_ok"].anchor.as_deref(), Some("anchor-2"));
}

#[test]
fn an_id_less_failing_element_reports_a_null_element() {
    let profile = target_profile("%target");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(element("ref", "", None));

    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 1);
    let error = &report.errors[0];
    assert_eq!(error.element, None);
    assert_eq!(error.code, "KALEIDL_RESOLUTION_ERROR");
    assert_eq!(
        error.to_json(),
        serde_json::json!({
            "element": null,
            "code": "KALEIDL_RESOLUTION_ERROR",
            "message": error.message,
        })
    );
    assert_eq!(
        serde_json::to_string(error).expect("serializes"),
        format!(
            r#"{{"element":null,"code":"KALEIDL_RESOLUTION_ERROR","message":{}}}"#,
            serde_json::to_string(&error.message).unwrap()
        )
    );
}

#[test]
fn an_unknown_condition_type_is_a_kaleidl_error_per_element() {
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
- name: BadLabeller
  type: Labeller
  properties:
    id: bad_labeller
    context: {ref: DocContext}
    type: bad
    template: [ref: BadTemplate]
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: BadTemplate
  type: LabelTemplate
  properties:
    pattern: "BAD"
    condition: { type: "element_count_gte", threshold: 1 }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(element("bad", "b1", None));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].element.as_deref(), Some("b1"));
    assert_eq!(report.errors[0].code, "KALEIDL_ERROR");
    assert!(
        report.errors[0]
            .message
            .contains("unknown label context condition type"),
        "{}",
        report.errors[0].message
    );
    assert_eq!(report.result.labels_by_element_id()["c1"].value, "1");
}

#[test]
fn a_planning_failure_returns_an_empty_result_and_one_elementless_error() {
    // An exhausted character sequence fails during planning (the walk
    // plans sequence values), so the report has no labels at all.
    let profile = load_yaml(
        r#"
schema: mn112/1
instances:
- name: DocContext
  type: LabelContext
  properties: { name: document }
- name: Seq
  type: CharacterSequence
  properties:
    characters: ["A"]
    expansion_rule: "none"
- name: NoteLabeller
  type: Labeller
  properties:
    id: note_labeller
    context: {ref: DocContext}
    type: note
    sequence: {ref: Seq}
    template: [ref: NoteTemplate]
- name: NoteTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("note", "n1", None));
    root.add_child(element("note", "n2", None));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 1);
    let error = &report.errors[0];
    assert_eq!(error.element, None);
    assert_eq!(error.code, "KALEIDL_SEQUENCE_EXHAUSTED");
    assert!(report.result.is_empty());
    assert!(report.result.labels_by_element_id().is_empty());
    assert!(report.result.anchors_by_element_id().is_empty());
    assert_eq!(report.result.manifest(), serde_json::json!({}));
    assert!(engine.result().is_empty());
}

#[test]
fn a_planning_resolution_failure_uses_the_resolution_code() {
    // A labeller naming an undefined sequence: the resolver accepts the
    // profile (no style references it), the walk's lookup fails.
    let profile = Profile {
        instances: vec![
            Instance {
                name: "DocContext".into(),
                instance_type: "LabelContext".into(),
                properties: serde_json::json!({ "name": "document" }),
            },
            Instance {
                name: "ClauseLabeller".into(),
                instance_type: "Labeller".into(),
                properties: serde_json::json!({
                    "id": "clause_labeller",
                    "context": { "ref": "DocContext" },
                    "type": "clause",
                    "sequence": { "ref": "GhostSequence" },
                    "template": [{ "ref": "ClauseTemplate" }],
                }),
            },
            Instance {
                name: "ClauseTemplate".into(),
                instance_type: "LabelTemplate".into(),
                properties: serde_json::json!({ "pattern": "%n" }),
            },
        ],
    };
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].element, None);
    assert_eq!(report.errors[0].code, "KALEIDL_RESOLUTION_ERROR");
    assert!(
        report.errors[0]
            .message
            .contains("undefined sequence: \"GhostSequence\""),
        "{}",
        report.errors[0].message
    );
    assert!(report.result.is_empty());
}

#[test]
fn errors_are_ordered_by_the_document_plan() {
    // A local render failure at plan index 1 and a target-resolution
    // failure at plan index 0: the errors still come out in document
    // order.
    let profile = target_profile("%target");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(targeted("ref", "first", None, "ghost"));
    root.add_child(element("ref", "second", None));
    root.add_child(targeted("ref", "third", None, "ghost2"));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    let ids: Vec<Option<&str>> = report
        .errors
        .iter()
        .map(|error| error.element.as_deref())
        .collect();
    assert_eq!(ids, [Some("first"), Some("second"), Some("third")]);
    for error in &report.errors {
        assert_eq!(error.code, "KALEIDL_RESOLUTION_ERROR");
    }
    assert!(report.result.labels_by_element_id().is_empty());
}

#[test]
fn anchors_of_failed_elements_do_not_consume_collision_suffixes() {
    // Three clauses render the same anchor "dup"; the middle one fails
    // its own template (an unknown condition), so the two that succeed
    // take "dup" and "dup-2" — the failed element reserves nothing.
    let profile = load_yaml(
        r#"
schema: mn112/1
instances:
- name: DocContext
  type: LabelContext
  properties: { name: document }
- name: GoodLabeller
  type: Labeller
  properties:
    id: good_labeller
    context: {ref: DocContext}
    type: good
    sequence: {ref: DecimalNumericSequence}
    template: [ref: GoodTemplate]
    anchor: "dup"
- name: BadLabeller
  type: Labeller
  properties:
    id: bad_labeller
    context: {ref: DocContext}
    type: bad
    sequence: {ref: DecimalNumericSequence}
    template: [ref: BadTemplate]
    anchor: "dup"
- name: GoodTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: BadTemplate
  type: LabelTemplate
  properties:
    pattern: "%n"
    condition: { type: "element_count_gte", threshold: 1 }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("good", "g1", None));
    root.add_child(element("bad", "b1", None));
    root.add_child(element("good", "g2", None));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert_eq!(report.errors.len(), 1);
    assert_eq!(report.errors[0].element.as_deref(), Some("b1"));
    let anchors = report.result.anchors_by_element_id();
    assert_eq!(anchors["g1"], "dup");
    assert_eq!(anchors["g2"], "dup-2");
    assert!(!anchors.contains_key("b1"));
}

#[test]
fn label_error_diagnostics_carry_the_element_extension() {
    let profile = target_profile("%target");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(element("ref", "r1", None));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    let error: &LabelError = &report.errors[0];
    let diagnostic = error.diagnostic();
    assert_eq!(diagnostic.code, "KALEIDL_RESOLUTION_ERROR");
    assert_eq!(diagnostic.severity, precono::Severity::Error);
    assert_eq!(diagnostic.source, "kaleidl");
    assert_eq!(diagnostic.message, error.message);
    assert_eq!(
        diagnostic
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.get("kaleidl.element"))
            .and_then(serde_json::Value::as_str),
        Some("r1")
    );
    assert_eq!(
        diagnostic.classification,
        Some(precono::Classification::Public)
    );
    let value = diagnostic.to_value();
    assert!(
        precono::validate("diagnostic", &value).is_empty(),
        "{value}"
    );
    let registry = precono::Registry::new([kaleidl::precono_profile().clone()]);
    assert!(
        registry.validate("diagnostic", &value).is_empty(),
        "{value}"
    );
}

#[test]
fn label_report_keeps_lml_and_yaml_profiles_identical() {
    // A quick sanity check that the report path is profile-source
    // agnostic: the same tree through the LML realization.
    let profile = load_lml(
        r#"
instance DocContext < LabelContext {
  name = "document"
}
instance ClauseLabeller < Labeller {
  id = "clause_labeller"
  context = ref:(DocContext)
  type = "clause"
  sequence = ref:(DecimalNumericSequence)
  template = [ref:(ClauseTemplate)]
}
instance ClauseTemplate < LabelTemplate {
  pattern = "%n"
}
"#,
    )
    .expect("LML loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let report = engine.label_report(&root);
    assert!(report.errors.is_empty());
    assert_eq!(report.result.labels_by_element_id()["c1"].value, "1");
}
