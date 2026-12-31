//! The C ABI ops and the response envelope (kaleidl/kaleidl-rs#138):
//! every op against the shared vectors, the error codes, and the C
//! entry points' ownership contract.

use std::ffi::{CStr, CString};

use serde_json::{json, Value};

fn vectors() -> String {
    format!("{}/../vectors", env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|err| panic!("{path}: {err}"))
}

fn vector_json(relative: &str) -> Value {
    serde_json::from_str(&read(&format!("{}/{}", vectors(), relative)))
        .unwrap_or_else(|err| panic!("{relative}: {err}"))
}

/// The expected manifest record with the `anchor` member the core's
/// manifest carries (kaleidl/kaleidl-rs#136); the golden vectors carry
/// no anchors, so the expected value is null.
fn with_anchor_null(record: &Value) -> Value {
    let mut record = record.clone();
    record["anchor"] = Value::Null;
    record
}

fn call(op: &str, request: &Value) -> Value {
    let text = kaleidl_c::call(op, &request.to_string());
    serde_json::from_str(&text).unwrap_or_else(|err| panic!("{op}: envelope {text}: {err}"))
}

fn ok(op: &str, request: &Value) -> Value {
    let envelope = call(op, request);
    assert_eq!(envelope["ok"], true, "{op}: {envelope}");
    envelope["result"].clone()
}

fn err(op: &str, request: &Value) -> Value {
    let envelope = call(op, request);
    assert_eq!(envelope["ok"], false, "{op}: {envelope}");
    envelope["error"].clone()
}

const SMOKE_LML: &str = r#"LabelStyle "SmokeStyle" {
  name = "Smoke"
  labellers = ["id:clause_labeller"]
  contexts = [DocumentContext]
  templates = [ClauseTemplate]
  sequences = [DecimalNumericSequence]
}
LabelContext "DocumentContext" {
  name = "document"
}
LabelTemplate "ClauseTemplate" {
  pattern = "Clause %n"
}
Labeller "ClauseLabeller" {
  id = "clause_labeller"
  context = ref:(DocumentContext)
  type = "clause"
  sequence = ref:(DecimalNumericSequence)
  template = ref:(ClauseTemplate)
}
"#;

const SMOKE_DOCUMENT: &str = r#"{"root":{"type":"document","id":"doc","context":"DocumentContext","children":[{"type":"clause","id":"c1"}]}}"#;

fn smoke_request() -> Value {
    json!({ "profile": SMOKE_LML, "document": SMOKE_DOCUMENT })
}

const SMELLY_YAML: &str = r#"
schema: mn112/1
instances:
- name: Style
  type: LabelStyle
  properties:
    name: "Lint style"
    contexts: [ref: DocContext]
    labellers: ["id:clause_labeller"]
- name: DocContext
  type: LabelContext
  properties: { name: doc }
- name: EmptyContext
  type: LabelContext
  properties: { name: empty }
- name: clause_labeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
- name: other_labeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: subclause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
- name: dead_labeller
  type: Labeller
  properties: { id: dead, context: {ref: DocContext}, type: figure }
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: DecimalNumericSequence
  type: NumericSequence
  properties: { format: decimal }
"#;

const EXHAUST_YAML: &str = r#"
schema: mn112/1
instances:
- name: ExhaustStyle
  type: LabelStyle
  properties:
    name: "Exhaust style"
    labellers: ["id:clause_labeller"]
    contexts: [DocContext]
    templates: [ClauseTemplate]
    sequences: [ShortSequence]
- name: DocContext
  type: LabelContext
  properties: { name: document }
- name: ShortSequence
  type: CharacterSequence
  properties:
    characters: ["A"]
    expansion_rule: "none"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: ShortSequence}
    template: [ref: ClauseTemplate]
"#;

/// A profile whose `bad` labeller's template carries an unknown condition
/// type: rendering a `bad` element fails, every other element labels.
const BAD_CONDITION_YAML: &str = r#"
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
"#;

/// A profile that loads but has a labeller without a context: the
/// resolver refuses it when the engine is built.
const NO_CONTEXT_YAML: &str = r#"
schema: mn112/1
instances:
- name: NoContextLabeller
  type: Labeller
  properties:
    id: no_context
    type: clause
    template: [ref: ClauseTemplate]
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
"#;

/// A profile whose clauses carry an anchor pattern.
const ANCHOR_LML: &str = r#"
instance Doc < LabelContext { name = "document" }
instance L < Labeller {
  id = "l"
  context = ref:(Doc)
  type = "clause"
  sequence = ref:(DecimalNumericSequence)
  template = ref:(T)
  anchor = "clause-%h"
}
instance T < LabelTemplate { pattern = "%n" }
"#;

#[test]
fn version_is_the_crate_version() {
    assert_eq!(kaleidl_c::version(), env!("CARGO_PKG_VERSION"));
    assert!(!kaleidl_c::version().is_empty());
}

#[test]
fn label_labels_the_golden_tree_in_both_realizations() {
    let expected = vector_json("expected/golden-tree-labels.json");
    let manifest = vector_json("expected/golden-tree-manifest.json");
    let document = vector_json("documents/golden-tree.json");
    let mut results = Vec::new();
    for format in ["lml", "yaml"] {
        let profile = read(&format!(
            "{}/profiles/iso_iec_label_style.{format}",
            vectors()
        ));
        let request = json!({ "profile": profile, "format": format, "document": document });
        let result = ok("label", &request);
        assert_eq!(result["anchors"], json!({}), "{format}");
        let labels = result["labels"].as_object().expect("labels object");
        let expected_object = expected.as_object().expect("expected object");
        assert!(
            labels.keys().eq(expected_object.keys()),
            "{format}: ids in document order"
        );
        for (id, want) in expected_object {
            assert_eq!(
                labels[id]["assignment"], want["assignment"],
                "{format} {id}"
            );
            assert_eq!(labels[id]["reference"], want["reference"], "{format} {id}");
        }
        // Each label carries its full provenance record (the manifest).
        let manifest_object = manifest.as_object().expect("manifest object");
        for (id, want) in manifest_object {
            assert_eq!(
                &labels[id],
                &with_anchor_null(want),
                "{format} manifest record {id}"
            );
        }
        results.push(result);
    }
    assert_eq!(results[0], results[1], "LML and YAML agree");
}

#[test]
fn label_defaults_to_lml_and_accepts_document_object_or_string_or_bare_root() {
    let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
    let document_text = read(&format!("{}/documents/golden-tree.json", vectors()));
    let document: Value = serde_json::from_str(&document_text).unwrap();

    let from_object = ok(
        "label",
        &json!({ "profile": profile, "document": document }),
    );
    let from_string = ok(
        "label",
        &json!({ "profile": profile, "document": document_text }),
    );
    let from_bare_root = ok(
        "label",
        &json!({ "profile": profile, "document": document["root"] }),
    );
    assert_eq!(from_object, from_string);
    assert_eq!(from_object, from_bare_root);
    assert_eq!(from_object["labels"]["scope"]["assignment"], "1");
    assert_eq!(from_object["labels"]["scope"]["reference"], "Clause 1");
    assert_eq!(from_object["labels"]["scope"]["hierarchical"], "1");
    assert_eq!(from_object["labels"]["scope"]["sequence_value"], "1");
    assert_eq!(from_object["labels"]["scope"]["position"], 1);
    assert_eq!(
        from_object["labels"]["scope"]["labeller_id"],
        "clause_labeller"
    );
}

#[test]
fn label_applies_a_host_label_catalog() {
    let profile = read(&format!("{}/profiles/vocab-label-style.yaml", vectors()));
    let document = vector_json("documents/vocab-tree.json");
    let labels = vector_json("documents/labels-fr.json");
    let expected = vector_json("expected/vocab-tree-labels-fr.json");
    let result = ok(
        "label",
        &json!({
            "profile": profile,
            "format": "yaml",
            "document": document,
            "labels": labels,
        }),
    );
    let got = result["labels"].as_object().expect("labels object");
    assert!(got.keys().eq(expected.as_object().unwrap().keys()));
    for (id, want) in expected.as_object().unwrap() {
        assert_eq!(got[id]["assignment"], want["assignment"], "{id}");
        assert_eq!(got[id]["reference"], want["reference"], "{id}");
    }
}

#[test]
fn manifest_returns_every_label_record_in_document_order() {
    let expected = vector_json("expected/golden-tree-manifest.json");
    let expected = Value::Object(
        expected
            .as_object()
            .expect("expected manifest")
            .iter()
            .map(|(id, record)| (id.clone(), with_anchor_null(record)))
            .collect(),
    );
    let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
    let document = vector_json("documents/golden-tree.json");
    let result = ok(
        "manifest",
        &json!({ "profile": profile, "document": document }),
    );
    assert_eq!(result, expected);
}

#[test]
fn label_and_manifest_carry_anchors() {
    let profile = ANCHOR_LML;
    let document = json!({
        "root": {
            "type": "document",
            "id": "doc",
            "context": "Doc",
            "children": [
                {"type": "clause", "id": "c1"},
                {"type": "clause", "id": "c2"}
            ]
        }
    });
    let request = json!({ "profile": profile, "document": document });
    let result = ok("label", &request);
    assert_eq!(
        result["anchors"],
        json!({ "c1": "clause-1", "c2": "clause-2" })
    );
    assert_eq!(result["labels"]["c1"]["anchor"], "clause-1");
    assert_eq!(result["labels"]["c2"]["anchor"], "clause-2");
    let manifest = ok("manifest", &request);
    assert_eq!(manifest["c1"]["anchor"], "clause-1");
    assert_eq!(manifest["c2"]["anchor"], "clause-2");
}

#[test]
fn compile_matches_its_source_and_the_compiled_form_labels_identically() {
    let expected = vector_json("expected/golden-tree-labels.json");
    let document = vector_json("documents/golden-tree.json");
    let lml = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
    let yaml = read(&format!("{}/profiles/iso_iec_label_style.yaml", vectors()));
    let compiled_lml = ok("compile", &json!({ "profile": lml }))["compiled"]
        .as_str()
        .expect("compiled string")
        .to_string();
    assert!(compiled_lml.contains("kaleidl-profile-compiled/1"));
    let compiled_yaml = ok("compile", &json!({ "profile": yaml, "format": "yaml" }))["compiled"]
        .as_str()
        .expect("compiled string")
        .to_string();
    assert_eq!(compiled_lml, compiled_yaml);

    let result = ok(
        "label",
        &json!({
            "profile": compiled_lml,
            "format": "compiled",
            "document": document,
        }),
    );
    let labels = result["labels"].as_object().expect("labels object");
    assert!(labels.keys().eq(expected.as_object().unwrap().keys()));
    for (id, want) in expected.as_object().unwrap() {
        assert_eq!(labels[id]["assignment"], want["assignment"], "{id}");
        assert_eq!(labels[id]["reference"], want["reference"], "{id}");
    }
}

#[test]
fn verify_reports_conformance_and_mismatches() {
    let expected = vector_json("expected/golden-tree-labels.json");
    let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
    let document = vector_json("documents/golden-tree.json");

    let conformant = ok(
        "verify",
        &json!({ "profile": profile, "document": document, "expected": expected }),
    );
    assert_eq!(conformant, json!({ "conformant": true, "mismatches": [] }));

    // `expected` may be a JSON string carrying the map.
    let conformant_string = ok(
        "verify",
        &json!({
            "profile": profile,
            "document": document,
            "expected": expected.to_string(),
        }),
    );
    assert_eq!(conformant_string, conformant);

    // A tampered expectation is a successful response with conformant:false.
    let mut tampered = expected.clone();
    tampered["scope"]["assignment"] = json!("9");
    tampered["ghost"] = json!({ "reference": "Clause 99" });
    let result = ok(
        "verify",
        &json!({ "profile": profile, "document": document, "expected": tampered }),
    );
    assert_eq!(result["conformant"], false);
    let mismatches = result["mismatches"].as_array().expect("mismatches array");
    assert!(
        mismatches.contains(&json!({
            "element": "scope",
            "field": "assignment",
            "expected": "9",
            "actual": "1",
        })),
        "{mismatches:?}"
    );
    assert!(
        mismatches.contains(&json!({
            "element": "ghost",
            "field": "reference",
            "expected": "Clause 99",
            "actual": null,
        })),
        "{mismatches:?}"
    );
    // The ghost's assignment is not in its expected record, so unchecked.
    assert_eq!(mismatches.len(), 2, "{mismatches:?}");

    // Smoke expectations: a string pins the assignment form only.
    let wrong_string = ok(
        "verify",
        &json!({
            "profile": SMOKE_LML,
            "document": SMOKE_DOCUMENT,
            "expected": { "c1": "Wrong" },
        }),
    );
    assert_eq!(
        wrong_string,
        json!({
            "conformant": false,
            "mismatches": [{
                "element": "c1",
                "field": "assignment",
                "expected": "Wrong",
                "actual": "Clause 1",
            }],
        })
    );

    // An element the engine labels that `expected` omits is a mismatch on
    // both forms (expected absent).
    let missing = ok(
        "verify",
        &json!({ "profile": SMOKE_LML, "document": SMOKE_DOCUMENT, "expected": {} }),
    );
    assert_eq!(
        missing,
        json!({
            "conformant": false,
            "mismatches": [
                { "element": "c1", "field": "assignment", "expected": null, "actual": "Clause 1" },
                { "element": "c1", "field": "reference", "expected": null, "actual": "Clause 1" },
            ],
        })
    );

    let good_string = ok(
        "verify",
        &json!({
            "profile": SMOKE_LML,
            "document": SMOKE_DOCUMENT,
            "expected": { "c1": { "assignment": "Clause 1", "reference": "Clause 1" } },
        }),
    );
    assert_eq!(good_string, json!({ "conformant": true, "mismatches": [] }));
}

#[test]
fn lint_returns_profile_findings() {
    let result = ok("lint", &json!({ "profile": SMELLY_YAML, "format": "yaml" }));
    let findings = result["findings"].as_array().expect("findings array");
    assert_eq!(findings[0]["severity"], "error");
    assert_eq!(findings[0]["code"], "labeller_without_template");
    assert_eq!(findings[0]["instance"], "dead_labeller");
    assert!(findings[0]["message"].as_str().is_some());
    assert!(findings.contains(&json!({
        "code": "sequence_shadows_builtin",
        "severity": "warning",
        "instance": "DecimalNumericSequence",
        "message": "sequence \"DecimalNumericSequence\" shadows the built-in sequence of the same name",
    })));

    // A vector profile lints without an error finding.
    let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
    let clean = ok("lint", &json!({ "profile": profile }));
    let clean_findings = clean["findings"].as_array().expect("findings array");
    assert!(clean_findings
        .iter()
        .all(|finding| finding["severity"] != "error"));
}

#[test]
fn lint_document_reports_tree_findings() {
    // The golden tree is clean: no findings, and no profile is needed.
    let golden = vector_json("documents/golden-tree.json");
    let result = ok("lint_document", &json!({ "document": golden }));
    assert_eq!(result, json!({ "findings": [] }));

    let document = json!({
        "root": {
            "type": "document",
            "id": "doc",
            "children": [
                { "type": "clause" },
                { "type": "clause", "id": "x" },
                { "type": "note", "id": "x" },
                { "type": "clause", "id": "self", "target": "self" },
                { "type": "clause", "id": "dangling", "target": "ghost" }
            ]
        }
    });
    let expected = json!({
        "findings": [
            {
                "code": "missing_element_id",
                "severity": "warning",
                "element": null,
                "message": "Element of type 'clause' has no id."
            },
            {
                "code": "duplicate_element_id",
                "severity": "error",
                "element": "x",
                "message": "Element id 'x' is used by more than one element."
            },
            {
                "code": "self_target",
                "severity": "error",
                "element": "self",
                "message": "Element 'self' targets itself."
            },
            {
                "code": "dangling_target",
                "severity": "error",
                "element": "dangling",
                "message": "Element 'dangling' targets unknown element id 'ghost'."
            }
        ]
    });
    // The document may be given inline or as a JSON string.
    assert_eq!(
        ok("lint_document", &json!({ "document": document })),
        expected
    );
    assert_eq!(
        ok(
            "lint_document",
            &json!({ "document": document.to_string() })
        ),
        expected
    );

    let missing = err("lint_document", &json!({}));
    assert_eq!(missing["code"], "KALEIDL_ERROR");
    assert_eq!(missing["message"], "missing request field: document");
    let malformed = err("lint_document", &json!({ "document": "{not json" }));
    assert_eq!(malformed["code"], "KALEIDL_PARSE_ERROR");
    let typeless = err("lint_document", &json!({ "document": { "id": "no_type" } }));
    assert_eq!(typeless["code"], "KALEIDL_PARSE_ERROR");
}

#[test]
fn label_report_matches_label_on_a_clean_run_and_carries_anchors() {
    let expected = vector_json("expected/golden-tree-labels.json");
    let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
    let document = vector_json("documents/golden-tree.json");
    let request = json!({ "profile": profile, "document": document });
    let report = ok("label_report", &request);
    let label = ok("label", &request);
    assert_eq!(report["errors"], json!([]));
    assert_eq!(report["labels"], label["labels"]);
    assert_eq!(report["anchors"], label["anchors"]);
    let labels = report["labels"].as_object().expect("labels object");
    assert!(labels.keys().eq(expected.as_object().unwrap().keys()));
    for (id, want) in expected.as_object().unwrap() {
        assert_eq!(labels[id]["assignment"], want["assignment"], "{id}");
        assert_eq!(labels[id]["reference"], want["reference"], "{id}");
    }

    // Anchors flow through the report like the label op.
    let anchor_document = json!({
        "root": {
            "type": "document",
            "id": "doc",
            "context": "Doc",
            "children": [
                { "type": "clause", "id": "c1" },
                { "type": "clause", "id": "c2" }
            ]
        }
    });
    let anchor_request = json!({ "profile": ANCHOR_LML, "document": anchor_document });
    let report = ok("label_report", &anchor_request);
    assert_eq!(report["errors"], json!([]));
    assert_eq!(
        report["anchors"],
        json!({ "c1": "clause-1", "c2": "clause-2" })
    );
    assert_eq!(report["labels"]["c1"]["anchor"], "clause-1");
    assert_eq!(report["labels"]["c2"]["anchor"], "clause-2");
    let label = ok("label", &anchor_request);
    assert_eq!(report["labels"], label["labels"]);
    assert_eq!(report["anchors"], label["anchors"]);
}

#[test]
fn label_report_records_a_per_element_error_and_continues() {
    let document = json!({
        "root": {
            "type": "document",
            "id": "doc",
            "context": "DocContext",
            "children": [
                { "type": "clause", "id": "c1" },
                { "type": "bad", "id": "b1" }
            ]
        }
    });
    let result = ok(
        "label_report",
        &json!({ "profile": BAD_CONDITION_YAML, "format": "yaml", "document": document }),
    );
    assert_eq!(
        result["labels"],
        json!({
            "c1": {
                "assignment": "1",
                "reference": "1",
                "hierarchical": "1",
                "sequence_value": "1",
                "position": 1,
                "labeller_id": "clause_labeller",
                "anchor": null
            }
        })
    );
    assert_eq!(result["anchors"], json!({}));
    let errors = result["errors"].as_array().expect("errors array");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["element"], "b1");
    assert_eq!(errors[0]["code"], "KALEIDL_ERROR");
    assert!(errors[0]["message"]
        .as_str()
        .unwrap()
        .contains("unknown label context condition type"));
}

#[test]
fn label_report_planning_failure_is_an_elementless_error() {
    let document = json!({
        "root": {
            "type": "document",
            "id": "doc",
            "context": "DocContext",
            "children": [
                { "type": "clause", "id": "c1" },
                { "type": "clause", "id": "c2" }
            ]
        }
    });
    let result = ok(
        "label_report",
        &json!({ "profile": EXHAUST_YAML, "format": "yaml", "document": document }),
    );
    assert_eq!(result["labels"], json!({}));
    assert_eq!(result["anchors"], json!({}));
    let errors = result["errors"].as_array().expect("errors array");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["element"], Value::Null);
    assert_eq!(errors[0]["code"], "KALEIDL_SEQUENCE_EXHAUSTED");
    assert!(errors[0]["message"]
        .as_str()
        .unwrap()
        .contains("sequence exhausted"));
}

#[test]
fn label_report_input_problems_are_error_envelopes() {
    let missing_profile = err("label_report", &json!({ "document": SMOKE_DOCUMENT }));
    assert_eq!(missing_profile["code"], "KALEIDL_ERROR");
    assert_eq!(missing_profile["message"], "missing request field: profile");

    let missing_document = err("label_report", &json!({ "profile": SMOKE_LML }));
    assert_eq!(missing_document["code"], "KALEIDL_ERROR");
    assert_eq!(
        missing_document["message"],
        "missing request field: document"
    );

    let parse_error = err(
        "label_report",
        &json!({ "profile": "not a profile", "document": SMOKE_DOCUMENT }),
    );
    assert_eq!(parse_error["code"], "KALEIDL_PARSE_ERROR");

    let resolver_error = err(
        "label_report",
        &json!({
            "profile": NO_CONTEXT_YAML,
            "format": "yaml",
            "document": SMOKE_DOCUMENT,
        }),
    );
    assert_eq!(
        resolver_error["code"], "KALEIDL_RESOLUTION_ERROR",
        "{resolver_error}"
    );
    assert!(resolver_error["message"]
        .as_str()
        .unwrap()
        .contains("declares no context"));

    let bad_format = err(
        "label_report",
        &json!({ "profile": SMOKE_LML, "format": "toml", "document": SMOKE_DOCUMENT }),
    );
    assert_eq!(bad_format["code"], "KALEIDL_ERROR");
}

#[test]
fn validate_reports_instances_and_maps_load_failures() {
    let profile = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
    let expected_instances = kaleidl::load_lml(&profile)
        .expect("profile loads")
        .instances
        .len();
    let result = ok("validate", &json!({ "profile": profile }));
    assert_eq!(
        result,
        json!({ "valid": true, "instances": expected_instances })
    );

    let parse_error = err("validate", &json!({ "profile": "not a profile" }));
    assert_eq!(parse_error["code"], "KALEIDL_PARSE_ERROR", "{parse_error}");
    assert!(!parse_error["message"].as_str().unwrap().is_empty());

    let unresolved = "schema: mn112/1\ninstances:\n- name: A\n  type: LabelStyle\n  properties: {labellers: [{ref: Nowhere}]}\n";
    let resolution_error = err(
        "validate",
        &json!({ "profile": unresolved, "format": "yaml" }),
    );
    assert_eq!(
        resolution_error["code"], "KALEIDL_RESOLUTION_ERROR",
        "{resolution_error}"
    );

    let wrong_schema = err(
        "validate",
        &json!({ "profile": "schema: mn112/2\ninstances: []\n", "format": "yaml" }),
    );
    assert_eq!(
        wrong_schema["code"], "KALEIDL_PARSE_ERROR",
        "{wrong_schema}"
    );
}

#[test]
fn to_lml_returns_the_canonical_realization() {
    let lml = read(&format!("{}/profiles/iso_iec_label_style.lml", vectors()));
    let yaml = read(&format!("{}/profiles/iso_iec_label_style.yaml", vectors()));
    let from_lml = ok("to_lml", &json!({ "profile": lml }))["lml"]
        .as_str()
        .expect("lml string")
        .to_string();
    let from_yaml = ok("to_lml", &json!({ "profile": yaml, "format": "yaml" }))["lml"]
        .as_str()
        .expect("lml string")
        .to_string();
    assert_eq!(from_lml, from_yaml);
    assert!(from_lml.contains("LabelStyle"));
    let reloaded = kaleidl::load_lml(&from_lml).expect("canonical LML reloads");
    assert_eq!(
        kaleidl::profile_to_lml(&reloaded).expect("serializes"),
        from_lml
    );

    let parse_error = err("to_lml", &json!({ "profile": "not a profile" }));
    assert_eq!(parse_error["code"], "KALEIDL_PARSE_ERROR", "{parse_error}");
}

#[test]
fn sequences_lists_the_builtin_sequences() {
    let result = ok("sequences", &json!({}));
    let builtins: Vec<String> =
        serde_json::from_value(result["builtins"].clone()).expect("builtins string array");
    let definitions: Value = serde_json::from_str(&read(&format!(
        "{}/../src/builtins.json",
        env!("CARGO_MANIFEST_DIR")
    )))
    .expect("builtins.json");
    let names: Vec<String> = definitions["sequences"]
        .as_object()
        .expect("sequences object")
        .keys()
        .cloned()
        .collect();
    assert_eq!(builtins, names);
    assert!(builtins.contains(&"DecimalNumericSequence".to_string()));
    assert!(builtins.contains(&"AlphaUpperNumericSequence".to_string()));
    assert!(builtins.contains(&"RomanUpperNumericSequence".to_string()));

    // An empty request string is an empty request object.
    let text = kaleidl_c::call("sequences", "");
    let envelope: Value = serde_json::from_str(&text).expect("envelope");
    assert_eq!(envelope["ok"], true);
    assert_eq!(envelope["result"], result);
}

#[test]
fn error_envelope_maps_unknown_ops_and_request_shape() {
    let unknown = err("no_such_op", &json!({}));
    assert_eq!(unknown["code"], "KALEIDL_ERROR");
    assert!(unknown["message"].as_str().unwrap().contains("unknown op"));
    // An unknown op is an error even when the request is malformed.
    let unknown_bad_request: Value =
        serde_json::from_str(&kaleidl_c::call("no_such_op", "not json")).unwrap();
    assert_eq!(unknown_bad_request["error"]["code"], "KALEIDL_ERROR");

    let malformed: Value = serde_json::from_str(&kaleidl_c::call("label", "{")).unwrap();
    assert_eq!(malformed["ok"], false);
    assert_eq!(malformed["error"]["code"], "KALEIDL_PARSE_ERROR");

    let array_request: Value = serde_json::from_str(&kaleidl_c::call("label", "[]")).unwrap();
    assert_eq!(array_request["error"]["code"], "KALEIDL_ERROR");

    let missing_profile = err("label", &json!({ "document": SMOKE_DOCUMENT }));
    assert_eq!(missing_profile["code"], "KALEIDL_ERROR");
    assert_eq!(missing_profile["message"], "missing request field: profile");
    assert_eq!(
        err(
            "label",
            &json!({ "profile": 7, "document": SMOKE_DOCUMENT })
        )["code"],
        "KALEIDL_ERROR"
    );
    let bad_format = err(
        "label",
        &json!({ "profile": SMOKE_LML, "format": "toml", "document": SMOKE_DOCUMENT }),
    );
    assert_eq!(bad_format["code"], "KALEIDL_ERROR");
    assert!(bad_format["message"]
        .as_str()
        .unwrap()
        .contains("unknown profile format"));

    let missing_document = err("label", &json!({ "profile": SMOKE_LML }));
    assert_eq!(missing_document["code"], "KALEIDL_ERROR");
    assert_eq!(
        missing_document["message"],
        "missing request field: document"
    );
    let malformed_document = err(
        "label",
        &json!({ "profile": SMOKE_LML, "document": "{not json" }),
    );
    assert_eq!(malformed_document["code"], "KALEIDL_PARSE_ERROR");
    let typeless_element = err(
        "label",
        &json!({ "profile": SMOKE_LML, "document": { "id": "no_type" } }),
    );
    assert_eq!(typeless_element["code"], "KALEIDL_PARSE_ERROR");

    let bad_labels = err(
        "label",
        &json!({ "profile": SMOKE_LML, "document": SMOKE_DOCUMENT, "labels": [] }),
    );
    assert_eq!(bad_labels["code"], "KALEIDL_ERROR");
    let bad_label_value = err(
        "label",
        &json!({
            "profile": SMOKE_LML,
            "document": SMOKE_DOCUMENT,
            "labels": { "clause": 7 },
        }),
    );
    assert_eq!(bad_label_value["code"], "KALEIDL_ERROR");

    let missing_expected = err(
        "verify",
        &json!({ "profile": SMOKE_LML, "document": SMOKE_DOCUMENT }),
    );
    assert_eq!(missing_expected["code"], "KALEIDL_ERROR");
    assert_eq!(
        missing_expected["message"],
        "missing request field: expected"
    );
    let non_object_expected = err(
        "verify",
        &json!({
            "profile": SMOKE_LML,
            "document": SMOKE_DOCUMENT,
            "expected": ["c1"],
        }),
    );
    assert_eq!(non_object_expected["code"], "KALEIDL_ERROR");
}

#[test]
fn sequence_exhaustion_maps_to_kaleidl_sequence_exhausted() {
    let document = json!({
        "root": {
            "type": "document",
            "id": "doc",
            "context": "DocContext",
            "children": [
                { "type": "clause", "id": "c1" },
                { "type": "clause", "id": "c2" },
            ],
        },
    });
    let error = err(
        "label",
        &json!({ "profile": EXHAUST_YAML, "format": "yaml", "document": document }),
    );
    assert_eq!(error["code"], "KALEIDL_SEQUENCE_EXHAUSTED", "{error}");
    assert!(error["message"]
        .as_str()
        .unwrap()
        .contains("sequence exhausted"));
}

#[test]
fn c_entry_points_follow_the_ownership_contract() {
    let version = unsafe { CStr::from_ptr(kaleidl_c::kaleidl_version()) }
        .to_str()
        .expect("version is UTF-8");
    assert_eq!(version, kaleidl_c::version());

    let op = CString::new("sequences").unwrap();
    let request = CString::new("{}").unwrap();
    let response = unsafe { kaleidl_c::kaleidl_call(op.as_ptr(), request.as_ptr()) };
    assert!(!response.is_null());
    let text = unsafe { CStr::from_ptr(response) }
        .to_str()
        .unwrap()
        .to_string();
    unsafe { kaleidl_c::kaleidl_free(response) };
    let envelope: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(envelope["ok"], true);

    assert!(unsafe { kaleidl_c::kaleidl_call(std::ptr::null(), request.as_ptr()) }.is_null());
    assert!(unsafe { kaleidl_c::kaleidl_call(op.as_ptr(), std::ptr::null()) }.is_null());
    unsafe { kaleidl_c::kaleidl_free(std::ptr::null_mut()) };

    // Non-UTF-8 input is a KALEIDL_PARSE_ERROR envelope, not a crash.
    let bad_op = CString::new(vec![0xffu8]).unwrap();
    let bad_response = unsafe { kaleidl_c::kaleidl_call(bad_op.as_ptr(), request.as_ptr()) };
    assert!(!bad_response.is_null());
    let bad_text = unsafe { CStr::from_ptr(bad_response) }
        .to_str()
        .unwrap()
        .to_string();
    unsafe { kaleidl_c::kaleidl_free(bad_response) };
    let bad_envelope: Value = serde_json::from_str(&bad_text).unwrap();
    assert_eq!(bad_envelope["ok"], false);
    assert_eq!(bad_envelope["error"]["code"], "KALEIDL_PARSE_ERROR");
    let bad_request = CString::new(vec![0xffu8]).unwrap();
    let bad_req_response = unsafe { kaleidl_c::kaleidl_call(op.as_ptr(), bad_request.as_ptr()) };
    assert!(!bad_req_response.is_null());
    let bad_req_text = unsafe { CStr::from_ptr(bad_req_response) }
        .to_str()
        .unwrap()
        .to_string();
    unsafe { kaleidl_c::kaleidl_free(bad_req_response) };
    let bad_req_envelope: Value = serde_json::from_str(&bad_req_text).unwrap();
    assert_eq!(bad_req_envelope["ok"], false);
    assert_eq!(bad_req_envelope["error"]["code"], "KALEIDL_PARSE_ERROR");
}

#[test]
fn smoke_profile_labels_the_smoke_document() {
    let result = ok("label", &smoke_request());
    assert_eq!(result["labels"]["c1"]["assignment"], "Clause 1");
    assert_eq!(result["labels"]["c1"]["reference"], "Clause 1");
    assert_eq!(result["anchors"], json!({}));
}
