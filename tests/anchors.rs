//! Anchors (kaleidl/kaleidl-rs#136): a labeller's optional `anchor`
//! template renders with the label-template bindings, is unique per
//! document (collisions suffixed `-2`, `-3`, ...), is carried by `Label`
//! and the manifest, and relabel recomputes it so the incremental
//! result equals a fresh label.

use kaleidl::{
    load_lml, load_profile, load_profile_compiled, load_yaml, profile_to_compiled, profile_to_lml,
    Element, Engine, Session,
};
use std::collections::HashMap;

const ANCHOR_LML: &str = r#"
instance DocumentContext < LabelContext {
  name = "document"
}

instance ClauseContext < LabelContext {
  name = "clause"
}

instance ClauseLabeller < Labeller {
  id = "clause_labeller"
  context = ref:(DocumentContext)
  type = "clause"
  sequence = ref:(DecimalNumericSequence)
  template = [ref:(ClauseTemplate)]
  global_template = [ref:(ClauseGlobalTemplate)]
  anchor = "clause-%h"
}

instance SubclauseLabeller < Labeller {
  id = "subclause_labeller"
  context = ref:(ClauseContext)
  type = "subclause"
  parent = ref:(ClauseLabeller)
  sequence = ref:(DecimalNumericSequence)
  template = [ref:(SubclauseTemplate)]
  anchor = "sub-%h-n-%n-pn-%pn-parent-%parent-self-%self"
}

instance NoteLabeller < Labeller {
  id = "note_labeller"
  context = ref:(ClauseContext)
  type = "note"
  template = [ref:(NoteTemplate)]
  anchor = "note-of-%parent-self-%self"
}

instance ClauseTemplate < LabelTemplate {
  pattern = "%n"
}

instance ClauseGlobalTemplate < LabelTemplate {
  pattern = "Clause %n"
}

instance SubclauseTemplate < LabelTemplate {
  pattern = "%pn.%n"
}

instance NoteTemplate < LabelTemplate {
  pattern = "NOTE"
}
"#;

const ANCHOR_YAML: &str = r#"
schema: mn112/1
instances:
- name: DocumentContext
  type: LabelContext
  properties: { name: document }
- name: ClauseContext
  type: LabelContext
  properties: { name: clause }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocumentContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    global_template: [ref: ClauseGlobalTemplate]
    anchor: "clause-%h"
- name: SubclauseLabeller
  type: Labeller
  properties:
    id: subclause_labeller
    context: {ref: ClauseContext}
    type: subclause
    parent: {ref: ClauseLabeller}
    sequence: {ref: DecimalNumericSequence}
    template: [ref: SubclauseTemplate]
    anchor: "sub-%h-n-%n-pn-%pn-parent-%parent-self-%self"
- name: NoteLabeller
  type: Labeller
  properties:
    id: note_labeller
    context: {ref: ClauseContext}
    type: note
    template: [ref: NoteTemplate]
    anchor: "note-of-%parent-self-%self"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: ClauseGlobalTemplate
  type: LabelTemplate
  properties: { pattern: "Clause %n" }
- name: SubclauseTemplate
  type: LabelTemplate
  properties: { pattern: "%pn.%n" }
- name: NoteTemplate
  type: LabelTemplate
  properties: { pattern: "NOTE" }
"#;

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

fn numbered(etype: &str, id: &str, context: Option<&str>, number: &str) -> Element {
    let mut element = element(etype, id, context);
    element.number = Some(number.to_string());
    element
}

/// A clause declaring the clause context, with subclauses (inheriting
/// their carrier clause) and a note.
fn clause_tree() -> Element {
    let mut clause = element("clause", "c1", Some("ClauseContext"));
    clause.add_child(element("subclause", "s1", None));
    clause.add_child(element("subclause", "s2", None));
    clause.add_child(element("note", "n1", None));
    let mut second = element("clause", "c2", Some("ClauseContext"));
    second.add_child(element("subclause", "s3", None));
    let mut root = element("document", "doc", Some("DocumentContext"));
    root.add_child(clause);
    root.add_child(second);
    root
}

#[test]
fn anchors_render_with_the_label_bindings() {
    let profile = load_lml(ANCHOR_LML).expect("LML profile with anchors loads");
    let tree = clause_tree();
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&tree).expect("label");

    let labels = engine.result().labels_by_element_id();
    let anchors = engine.result().anchors_by_element_id();

    // Clause: anchor = "clause-%h"; h is the hierarchical path.
    assert_eq!(labels["c1"].anchor.as_deref(), Some("clause-1"));
    assert_eq!(labels["c2"].anchor.as_deref(), Some("clause-2"));
    assert_eq!(anchors["c1"], "clause-1");
    assert_eq!(anchors["c2"], "clause-2");

    // Subclause: n, pn, h, parent and self bind as in the label
    // templates — self is the rendered local label, parent the carrier
    // clause's global label.
    assert_eq!(labels["s1"].value, "1.1");
    assert_eq!(labels["s2"].value, "1.2");
    assert_eq!(
        labels["s1"].anchor.as_deref(),
        Some("sub-1.1-n-1-pn-1-parent-Clause 1-self-1.1")
    );
    assert_eq!(
        labels["s2"].anchor.as_deref(),
        Some("sub-1.2-n-2-pn-1-parent-Clause 1-self-1.2")
    );
    assert_eq!(
        labels["s3"].anchor.as_deref(),
        Some("sub-2.1-n-1-pn-2-parent-Clause 2-self-2.1")
    );
    // The note's template uses no sequence; parent is its clause's
    // global label, self its local label.
    assert_eq!(labels["n1"].value, "NOTE");
    assert_eq!(
        labels["n1"].anchor.as_deref(),
        Some("note-of-Clause 1-self-NOTE")
    );
    assert_eq!(anchors.len(), 6);
    // The unlabeled document root has no entry and no anchor.
    assert!(!anchors.contains_key("doc"));
}

#[test]
fn anchors_are_unique_and_collisions_take_numeric_suffixes() {
    let profile = load_yaml(
        r#"
schema: mn112/1
instances:
- name: ClauseContext
  type: LabelContext
  properties: { name: clause }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: ClauseContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    anchor: "dup"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", None);
    for id in ["a", "b", "c"] {
        root.add_child(element("clause", id, Some("ClauseContext")));
    }
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&root).expect("label");
    let anchors = engine.result().anchors_by_element_id();
    assert_eq!(anchors["a"], "dup");
    assert_eq!(anchors["b"], "dup-2");
    assert_eq!(anchors["c"], "dup-3");
}

#[test]
fn a_collision_with_a_suffixed_anchor_keeps_the_first_occurrence_and_skips_used_names() {
    // Four clauses whose rendered anchors are "a", "a", "a-2", "a":
    // the second takes "a-2"; the third rendered "a-2" collides with
    // it and takes "a-2-2"; the fourth skips the used "a-2" and takes
    // "a-3". The first occurrence always keeps the base form.
    let profile = load_yaml(
        r#"
schema: mn112/1
instances:
- name: ClauseContext
  type: LabelContext
  properties: { name: clause }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: ClauseContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    anchor: "%n"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", None);
    for (id, number) in [("c1", "a"), ("c2", "a"), ("c3", "a-2"), ("c4", "a")] {
        root.add_child(numbered("clause", id, Some("ClauseContext"), number));
    }
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&root).expect("label");
    let anchors = engine.result().anchors_by_element_id();
    assert_eq!(anchors["c1"], "a");
    assert_eq!(anchors["c2"], "a-2");
    assert_eq!(anchors["c3"], "a-2-2");
    assert_eq!(anchors["c4"], "a-3");
    // Labels carry their own anchor record.
    let labels = engine.result().labels_by_element_id();
    assert_eq!(labels["c3"].anchor.as_deref(), Some("a-2-2"));
}

#[test]
fn an_empty_rendered_anchor_assigns_none() {
    let profile = load_yaml(
        r#"
schema: mn112/1
instances:
- name: ClauseContext
  type: LabelContext
  properties: { name: clause }
- name: EmptyAnchorLabeller
  type: Labeller
  properties:
    id: empty_anchor
    context: {ref: ClauseContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    anchor: ""
- name: ParentAnchorLabeller
  type: Labeller
  properties:
    id: parent_anchor
    context: {ref: ClauseContext}
    type: subclause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    anchor: "%parent"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
"#,
    )
    .expect("profile loads");
    let mut clause = element("clause", "c1", Some("ClauseContext"));
    clause.add_child(element("subclause", "s1", Some("ClauseContext")));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&clause).expect("label");
    let labels = engine.result().labels_by_element_id();
    // The empty pattern renders empty; %parent on a self-associated
    // element binds nothing and renders empty too — no anchor, no error.
    assert_eq!(labels["c1"].anchor, None);
    assert_eq!(labels["s1"].anchor, None);
    assert!(engine.result().anchors_by_element_id().is_empty());
}

#[test]
fn labellers_without_anchor_assign_none_and_the_manifest_carries_null() {
    let vectors = format!("{}/vectors", env!("CARGO_MANIFEST_DIR"));
    let profile = load_profile(&format!("{vectors}/profiles/iso_iec_label_style.yaml"))
        .expect("golden profile");
    let document: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{vectors}/documents/golden-tree.json"))
            .expect("golden tree"),
    )
    .expect("document JSON");
    let tree = parse_element(&document["root"]);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&tree).expect("label");
    assert!(engine.result().anchors_by_element_id().is_empty());
    for label in engine.result().iter() {
        assert_eq!(label.anchor, None);
    }
    let manifest = engine.result().manifest();
    for (id, entry) in manifest.as_object().expect("manifest object") {
        assert_eq!(entry["anchor"], serde_json::Value::Null, "{id}");
        assert_eq!(
            entry,
            &engine.result().labels_by_element_id()[id].manifest(),
            "{id}"
        );
    }
}

#[test]
fn manifest_records_anchor_values() {
    let profile = load_lml(ANCHOR_LML).expect("profile");
    let tree = clause_tree();
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&tree).expect("label");
    let manifest = engine.result().manifest();
    assert_eq!(manifest["c1"]["anchor"], "clause-1");
    assert_eq!(
        manifest["s1"]["anchor"],
        "sub-1.1-n-1-pn-1-parent-Clause 1-self-1.1"
    );
    let keys: Vec<&str> = manifest["c1"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "assignment",
            "reference",
            "hierarchical",
            "sequence_value",
            "position",
            "labeller_id",
            "anchor"
        ]
    );
}

#[test]
fn anchors_by_element_id_omits_id_less_elements_and_takes_the_last_anchor_of_a_repeated_id() {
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
- name: NoteTemplate
  type: LabelTemplate
  properties: { pattern: "NOTE" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "x", None));
    root.add_child(element("clause", "anon", None));
    root.children[1].id = String::new();
    root.add_child(element("clause", "x", None));
    // A repeated id whose last element carries no anchor leaves the
    // last rendered anchor standing; an idless element is omitted.
    root.add_child(element("clause", "mixed", None));
    root.add_child(element("note", "mixed", None));
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&root).expect("label");
    let anchors = engine.result().anchors_by_element_id();
    // Four clauses number 1..4; the second "x" clause takes the last
    // anchor, and the note after "mixed" carries no anchor.
    assert_eq!(anchors["x"], "clause-3");
    assert_eq!(anchors["mixed"], "clause-4");
    assert!(!anchors.contains_key("anon"));
    assert!(!anchors.contains_key("doc"));
    assert_eq!(anchors.len(), 2);
}

#[test]
fn the_anchor_property_round_trips_lml_yaml_lml_and_compiled() {
    let lml = load_lml(ANCHOR_LML).expect("LML loads");
    let yaml = load_yaml(ANCHOR_YAML).expect("YAML loads");
    assert_eq!(lml, yaml, "the realizations derive identical instance data");
    assert_eq!(
        lml.labeller("ClauseLabeller").unwrap().prop_str("anchor"),
        Some("clause-%h")
    );
    assert_eq!(
        yaml.labeller("SubclauseLabeller")
            .unwrap()
            .prop_str("anchor"),
        Some("sub-%h-n-%n-pn-%pn-parent-%parent-self-%self")
    );
    // to-lml round-trips the property.
    let written = profile_to_lml(&lml).expect("LML writes");
    assert!(written.contains("anchor = \"clause-%h\""), "{written}");
    assert_eq!(load_lml(&written).expect("LML reloads"), lml);
    // compile / loadProfileCompiled round-trips it.
    let bytes = profile_to_compiled(&lml).expect("compile");
    let compiled = load_profile_compiled(&bytes).expect("compiled loads");
    assert_eq!(compiled, lml);
    assert_eq!(
        compiled
            .labeller("ClauseLabeller")
            .unwrap()
            .prop_str("anchor"),
        Some("clause-%h")
    );
}

#[cfg(feature = "tools")]
#[test]
fn check_realization_treats_anchor_like_any_other_property() {
    let dir =
        std::env::temp_dir().join(format!("kaleidl-anchor-realization-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("scratch dir");
    let lml_path = dir.join("anchor.lml");
    let yaml_path = dir.join("anchor.yaml");
    std::fs::write(&lml_path, ANCHOR_LML).expect("write LML");
    std::fs::write(&yaml_path, ANCHOR_YAML).expect("write YAML");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_check_realization"))
        .arg(&lml_path)
        .arg(&yaml_path)
        .output()
        .expect("check_realization runs");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("EQUIVALENT"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    // A differing anchor is a real difference.
    let differing = ANCHOR_YAML.replace("anchor: \"clause-%h\"", "anchor: \"other-%h\"");
    std::fs::write(&yaml_path, &differing).expect("write differing YAML");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_check_realization"))
        .arg(&lml_path)
        .arg(&yaml_path)
        .output()
        .expect("check_realization runs");
    assert!(!output.status.success(), "a differing anchor must fail");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn anchor_target_placeholders_resolve_like_label_templates() {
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
    anchor: "clause-%h"
- name: RefLabeller
  type: Labeller
  properties:
    id: ref_labeller
    context: {ref: DocContext}
    type: ref
    template: [ref: RefTemplate]
    anchor: "ref-%target_h-%target-self-%self"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: ClauseGlobalTemplate
  type: LabelTemplate
  properties: { pattern: "Clause %n" }
- name: RefTemplate
  type: LabelTemplate
  properties: { pattern: "%target" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(element("clause", "c2", None));
    let mut r1 = element("ref", "r1", None);
    r1.target = Some("c1".to_string());
    root.add_child(r1);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&root).expect("label");
    let labels = engine.result().labels_by_element_id();
    // c1 has hierarchical "1" and reference "Clause 1".
    assert_eq!(labels["c1"].anchor.as_deref(), Some("clause-1"));
    assert_eq!(labels["c2"].anchor.as_deref(), Some("clause-2"));
    // r1's local label is the target's reference; in its anchor
    // %target_h is the target's hierarchical path, %target its
    // reference and %self its own resolved local label.
    assert_eq!(labels["r1"].value, "Clause 1");
    assert_eq!(
        labels["r1"].anchor.as_deref(),
        Some("ref-1-Clause 1-self-Clause 1")
    );
}

#[test]
fn a_local_label_using_a_target_resolves_inside_an_anchor_using_self() {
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
    anchor: "clause-%self"
- name: RefLabeller
  type: Labeller
  properties:
    id: ref_labeller
    context: {ref: DocContext}
    type: ref
    template: [ref: RefTemplate]
    anchor: "self-%self"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "Clause %n" }
- name: RefTemplate
  type: LabelTemplate
  properties: { pattern: "%target" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    let mut r1 = element("ref", "r1", None);
    r1.target = Some("c1".to_string());
    root.add_child(r1);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&root).expect("label");
    let labels = engine.result().labels_by_element_id();
    // c1's anchor renders %self from its plain local label.
    assert_eq!(labels["c1"].value, "Clause 1");
    assert_eq!(labels["c1"].anchor.as_deref(), Some("clause-Clause 1"));
    // r1's local label uses %target; its anchor's %self carries that
    // marker through and resolves to the target's reference label.
    assert_eq!(labels["r1"].value, "Clause 1");
    assert_eq!(labels["r1"].anchor.as_deref(), Some("self-Clause 1"));
}

const ANCHOR_ONLY_TARGET_YAML: &str = r#"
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
- name: RefLabeller
  type: Labeller
  properties:
    id: ref_labeller
    context: {ref: DocContext}
    type: ref
    template: [ref: RefTemplate]
    anchor: "ref-%target_h"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "Clause %n" }
- name: RefTemplate
  type: LabelTemplate
  properties: { pattern: "Ref" }
"#;

#[test]
fn an_anchor_only_target_marker_is_resolved() {
    // The templates carry no `%target` marker: only the anchor does, so
    // the render pass must still resolve the target before rendering the
    // anchor.
    let profile = load_yaml(ANCHOR_ONLY_TARGET_YAML).expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    let mut r1 = element("ref", "r1", None);
    r1.target = Some("c1".to_string());
    root.add_child(r1);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&root).expect("label");
    let labels = engine.result().labels_by_element_id();
    assert_eq!(labels["r1"].value, "Ref");
    assert_eq!(labels["r1"].anchor.as_deref(), Some("ref-1"));
}

#[test]
fn an_anchor_only_target_marker_with_a_dangling_target_errors() {
    let profile = load_yaml(ANCHOR_ONLY_TARGET_YAML).expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    let mut r1 = element("ref", "r1", None);
    r1.target = Some("missing".to_string());
    root.add_child(r1);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    match engine.label(&root) {
        Err(kaleidl::Error::Resolution(_)) => {}
        Err(other) => panic!("expected a resolution error, got {other:?}"),
        Ok(_) => panic!("a dangling target must fail"),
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
            .map(|items| items.iter().map(parse_element).collect())
            .unwrap_or_default(),
    }
}

fn assert_same_result(got: &kaleidl::Result, want: &kaleidl::Result, context: &str) {
    assert_eq!(
        got.iter().collect::<Vec<_>>(),
        want.iter().collect::<Vec<_>>(),
        "result entries differ: {context}"
    );
    assert_eq!(
        got.labels_by_element_id(),
        want.labels_by_element_id(),
        "labels differ: {context}"
    );
    assert_eq!(
        got.anchors_by_element_id(),
        want.anchors_by_element_id(),
        "anchors differ: {context}"
    );
    assert_eq!(
        got.manifest(),
        want.manifest(),
        "manifest differs: {context}"
    );
}

fn assert_same(got: &Engine, want: &Engine, context: &str) {
    assert_eq!(got.labels, want.labels, "labels differ: {context}");
    assert_same_result(got.result(), want.result(), context);
}

#[test]
fn relabel_recomputes_anchors_like_a_fresh_label() {
    let profile = load_lml(ANCHOR_LML).expect("profile");
    let tree = clause_tree();
    // Replace clause c1 (path [0]) with a clause carrying a new
    // subclause: every following anchor shifts.
    let mut replacement = element("clause", "c1", Some("ClauseContext"));
    replacement.add_child(element("subclause", "s0", None));
    replacement.add_child(element("subclause", "s1", None));
    replacement.add_child(element("subclause", "s2", None));
    replacement.add_child(element("note", "n1", None));
    let mut edited_root = tree.clone();
    edited_root.children[0] = replacement.clone();

    let mut full = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    full.label(&edited_root).expect("full label");
    let mut incremental = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    incremental.label(&tree).expect("label");
    incremental.relabel(&[0], &replacement).expect("relabel");
    assert_same(&incremental, &full, "clause replacement");

    // A second relabel appending a subclause at path [0] again.
    let mut replacement_two = element("clause", "c1", Some("ClauseContext"));
    replacement_two.add_child(element("subclause", "s0", None));
    replacement_two.add_child(element("subclause", "s1", None));
    replacement_two.add_child(element("subclause", "s2", None));
    replacement_two.add_child(element("subclause", "s_extra", None));
    replacement_two.add_child(element("note", "n1", None));
    let mut edited_twice = edited_root.clone();
    edited_twice.children[0] = replacement_two.clone();
    let mut full_two = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    full_two.label(&edited_twice).expect("full label");
    incremental
        .relabel(&[0], &replacement_two)
        .expect("relabel twice");
    assert_same(&incremental, &full_two, "chained relabel");
}

#[test]
fn relabel_shifts_collision_suffixes_like_a_fresh_label() {
    let profile = load_yaml(
        r#"
schema: mn112/1
instances:
- name: ClauseContext
  type: LabelContext
  properties: { name: clause }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: ClauseContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    anchor: "dup"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", None);
    for id in ["c1", "c2", "c3"] {
        root.add_child(element("clause", id, Some("ClauseContext")));
    }
    // Replace the whole document (path []) with a leading extra clause:
    // the extra "dup" shifts every later suffix by one, including the
    // unchanged c1..c3 — the reuse path rebuilds the labels whose
    // anchors moved.
    let mut edited_root = root.clone();
    edited_root
        .children
        .insert(0, element("clause", "c0", Some("ClauseContext")));
    let mut full = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    full.label(&edited_root).expect("full label");
    let mut incremental = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    incremental.label(&root).expect("label");
    incremental
        .relabel(&[], &edited_root)
        .expect("relabel root");
    assert_same(
        &incremental,
        &full,
        "root replacement with a new leading clause",
    );
    // The anchors are re-derived: c0, c1, c2, c3 take dup..dup-4.
    let anchors = full.result().anchors_by_element_id();
    assert_eq!(anchors["c0"], "dup");
    assert_eq!(anchors["c1"], "dup-2");
    assert_eq!(anchors["c2"], "dup-3");
    assert_eq!(anchors["c3"], "dup-4");
    // And the unchanged labels carried over the new anchors.
    let incremental_anchors = incremental.result().anchors_by_element_id();
    assert_eq!(incremental_anchors["c1"], "dup-2");
    assert_eq!(
        incremental.result().labels_by_element_id()["c1"]
            .anchor
            .as_deref(),
        Some("dup-2")
    );
}

#[test]
fn session_relabel_matches_a_full_label_with_anchors() {
    let profile = load_lml(ANCHOR_LML).expect("profile");
    let tree = clause_tree();
    let mut replacement = element("clause", "c1", Some("ClauseContext"));
    replacement.add_child(element("subclause", "s1", None));
    let mut edited = tree.clone();
    edited.children[0] = replacement.clone();

    let mut full = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    full.label(&edited).expect("full label");
    let mut session = Session::label(profile, HashMap::new(), tree).expect("session");
    session.relabel(&[0], replacement).expect("session relabel");
    assert_same_result(session.result(), full.result(), "session relabel");
}

#[test]
fn relabel_with_targets_recomputes_anchors_like_a_fresh_label() {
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
    anchor: "clause-%h"
- name: RefLabeller
  type: Labeller
  properties:
    id: ref_labeller
    context: {ref: DocContext}
    type: ref
    template: [ref: RefTemplate]
    anchor: "ref-%target_h-%target-self-%self"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: ClauseGlobalTemplate
  type: LabelTemplate
  properties: { pattern: "Clause %n" }
- name: RefTemplate
  type: LabelTemplate
  properties: { pattern: "%target" }
"#,
    )
    .expect("profile loads");
    let mut root = element("document", "doc", Some("DocContext"));
    root.add_child(element("clause", "c1", None));
    root.add_child(element("clause", "c2", None));
    let mut r1 = element("ref", "r1", None);
    r1.target = Some("c1".to_string());
    root.add_child(r1.clone());

    // Prepend a clause: c1 and c2 shift, and r1's target-derived local
    // label and anchor move with them.
    let mut edited = element("document", "doc", Some("DocContext"));
    edited.add_child(element("clause", "c0", None));
    edited.add_child(element("clause", "c1", None));
    edited.add_child(element("clause", "c2", None));
    edited.add_child(r1.clone());

    let mut full = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    full.label(&edited).expect("full label");
    assert_eq!(
        full.result().labels_by_element_id()["r1"].anchor.as_deref(),
        Some("ref-2-Clause 2-self-Clause 2")
    );
    let mut incremental = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    incremental.label(&root).expect("label");
    incremental.relabel(&[], &edited).expect("relabel root");
    assert_same(&incremental, &full, "root replacement with targets");

    // Retarget r1 (path [3] in the edited tree) at c2: its label and
    // anchor re-resolve to c2's label.
    let mut retargeted = r1.clone();
    retargeted.target = Some("c2".to_string());
    let mut edited_twice = edited.clone();
    edited_twice.children[3] = retargeted.clone();
    let mut full_two = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    full_two.label(&edited_twice).expect("full label");
    assert_eq!(
        full_two.result().labels_by_element_id()["r1"]
            .anchor
            .as_deref(),
        Some("ref-3-Clause 3-self-Clause 3")
    );
    incremental
        .relabel(&[3], &retargeted)
        .expect("relabel target");
    assert_same(&incremental, &full_two, "retargeted ref");
}
