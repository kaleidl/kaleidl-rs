//! The labeller's `parent_separator`: the separator between the parent's
//! hierarchical path and this labeller's own value, for an asset numbered
//! "1-1" under a clause whose own subclauses stay "1.1", so that the
//! asset's parts chain from "1-1" (subfigure "1-1-1").

use kaleidl::{load_yaml, Element, Engine};
use std::collections::HashMap;

const PROFILE: &str = r#"
schema: mn112/1
instances:
- name: AssetStyle
  type: LabelStyle
  properties:
    name: "Assets numbered by clause"
    labellers:
    - "id:clause_labeller"
    - "id:subclause_labeller"
    - "id:figure_labeller"
    - "id:subfigure_labeller"
    contexts:
    - ref: DocumentContext
    - ref: ClauseContext
    templates:
    - ref: ClauseTemplate
    - ref: SubclauseTemplate
    - ref: FigureTemplate
- name: DocumentContext
  type: LabelContext
  properties:
    name: "document"
- name: ClauseContext
  type: LabelContext
  properties:
    name: "clause"
    parent: {ref: DocumentContext}
- name: ClauseTemplate
  type: LabelTemplate
  properties:
    pattern: "%n"
- name: SubclauseTemplate
  type: LabelTemplate
  properties:
    pattern: "%pn.%n"
- name: FigureTemplate
  type: LabelTemplate
  properties:
    pattern: "%pn-%n"
- name: ClauseLabeller
  type: Labeller
  properties:
    id: "clause_labeller"
    sequence: {ref: DecimalNumericSequence}
    context: {ref: DocumentContext}
    type: "clause"
    template: {ref: ClauseTemplate}
- name: SubclauseLabeller
  type: Labeller
  properties:
    id: "subclause_labeller"
    sequence: {ref: DecimalNumericSequence}
    context: {ref: ClauseContext}
    parent: {ref: ClauseLabeller}
    type: "subclause"
    template: {ref: SubclauseTemplate}
- name: FigureLabeller
  type: Labeller
  properties:
    id: "figure_labeller"
    sequence: {ref: DecimalNumericSequence}
    context: {ref: ClauseContext}
    parent: {ref: ClauseLabeller}
    type: "figure"
    template: {ref: FigureTemplate}
    parent_separator: "-"
- name: SubfigureLabeller
  type: Labeller
  properties:
    id: "subfigure_labeller"
    sequence: {ref: DecimalNumericSequence}
    context: {ref: ClauseContext}
    parent: {ref: FigureLabeller}
    type: "subfigure"
    template: {ref: FigureTemplate}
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

#[test]
fn an_asset_and_its_parts_join_with_the_declared_separator() {
    let mut figure = node("figure", "f", None);
    figure.add_child(node("subfigure", "sf", None));
    let mut subclause = node("subclause", "sc", None);
    subclause.add_child(figure);
    let mut clause = node("clause", "c", Some("ClauseContext"));
    clause.add_child(subclause);
    let mut root = node("document", "doc", Some("DocumentContext"));
    root.add_child(clause);

    let profile = load_yaml(PROFILE).expect("profile parse");
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(&root).expect("label run");
    let labels = engine.result().labels_by_element_id();

    // the clause tree keeps its full stops
    assert_eq!(labels["sc"].value, "1.1");
    assert_eq!(labels["f"].value, "1-1");
    assert_eq!(labels["f"].hierarchical.as_deref(), Some("1-1"));
    assert_eq!(labels["sf"].value, "1-1-1");
    assert_eq!(labels["sf"].reference, "1-1-1");
}
