//! The labeller's `hierarchical_separator` and the `%h` placeholder
//! (MN 112 "Hierarchical paths"): a lettered part whose subclauses join
//! with a space and then chain with dots — "A", "A 1", "A 1.1", "A 2" —
//! the mixed ancestor join metanorma-bsh#21 asked for.

use kaleidl::{load_yaml, Element, Engine};
use std::collections::HashMap;

const PROFILE: &str = r#"
schema: mn112/1
instances:
- name: PartStyle
  type: LabelStyle
  properties:
    name: "Lettered parts with a spaced clause chain"
    labellers:
    - "id:part_labeller"
    - "id:clause_labeller"
    contexts:
    - ref: DocumentContext
    templates:
    - ref: PartTemplate
    - ref: ClauseTemplate
- name: DocumentContext
  type: LabelContext
  properties:
    name: "document"
- name: PartTemplate
  type: LabelTemplate
  properties:
    pattern: "%n"
- name: ClauseTemplate
  type: LabelTemplate
  properties:
    pattern: "%h"
- name: PartLabeller
  type: Labeller
  properties:
    id: "part_labeller"
    sequence: {ref: AlphaUpperNumericSequence}
    context: {ref: DocumentContext}
    type: "part"
    template: {ref: PartTemplate}
    hierarchical_separator: " "
- name: ClauseLabeller
  type: Labeller
  properties:
    id: "clause_labeller"
    sequence: {ref: DecimalNumericSequence}
    context: {ref: DocumentContext}
    parent: {ref: PartLabeller}
    type: "clause"
    template: {ref: ClauseTemplate}
"#;

fn node(etype: &str, id: &str, context: Option<&str>) -> Element {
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

fn run(tree: &Element) -> HashMap<String, kaleidl::Label> {
    let profile = load_yaml(PROFILE).expect("profile parse");
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(tree).expect("label run");
    engine.result().labels_by_element_id().clone()
}

#[test]
fn a_lettered_part_joins_its_clause_chain_with_a_space_then_dots() {
    let mut part_a = node("part", "part_a", None);
    let mut a1 = node("clause", "a1", None);
    a1.add_child(node("clause", "a1a", None));
    a1.add_child(node("clause", "a1b", None));
    part_a.add_child(a1);
    part_a.add_child(node("clause", "a2", None));
    let mut part_b = node("part", "part_b", None);
    part_b.add_child(node("clause", "b1", None));
    let mut root = node("document", "doc", Some("DocumentContext"));
    root.add_child(part_a);
    root.add_child(part_b);

    let labels = run(&root);
    let value = |id: &str| labels[id].value.clone();

    assert_eq!(value("part_a"), "A");
    assert_eq!(value("a1"), "A 1");
    assert_eq!(value("a1a"), "A 1.1");
    assert_eq!(value("a1b"), "A 1.2");
    assert_eq!(value("a2"), "A 2");
    assert_eq!(value("part_b"), "B");
    assert_eq!(value("b1"), "B 1");

    assert_eq!(labels["a1"].hierarchical.as_deref(), Some("A 1"));
    assert_eq!(labels["a1a"].hierarchical.as_deref(), Some("A 1.1"));
}

#[test]
fn the_separator_defaults_to_a_full_stop() {
    // Without hierarchical_separator the hierarchical path joins with "."
    // — the behaviour every existing profile relies on (the golden vectors
    // assert it too).
    let mut tree = node("document", "doc", Some("DocumentContext"));
    let mut part = node("part", "p", None);
    part.add_child(node("clause", "c", None));
    tree.add_child(part);
    let profile = PROFILE.replace("hierarchical_separator: \" \"", "");
    let profile = load_yaml(&profile).expect("profile parse");
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(&tree).expect("label run");
    assert_eq!(
        engine.result().labels_by_element_id()["c"].value.as_str(),
        "A.1"
    );
}
