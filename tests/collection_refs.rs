//! Cross-references (kaleidl/kaleidl-rs#103): a collection is one
//! content tree, and any element may name a `target` — the id of
//! another element of the same tree — whose label its template renders
//! through the `%target` placeholders (`%target`, `%target_assignment`,
//! `%target_h`, `%target_parent`). The placeholders resolve after the
//! whole walk has labeled every element: forward references and
//! references across a collection's parts work the same way.

use kaleidl::{Element, Engine};
use std::collections::HashMap;

const COLLECTION_PROFILE: &str = r#"
LabelContext "CollectionContext" {
  name = "collection"
}

LabelContext "PartContext" {
  name = "part"
  parent = ref:(CollectionContext)
}

LabelTemplate "PartLabelTemplate" {
  pattern = "Part %n"
}

Labeller "PartLabeller" {
  id = "part_labeller"
  sequence = ref:(DecimalNumericSequence)
  context = ref:(CollectionContext)
  type = "part"
  template = ref:(PartLabelTemplate)
}

LabelTemplate "ClauseLabelTemplate" {
  pattern = "%pn.%n"
}

LabelTemplate "ClauseGlobalLabelTemplate" {
  pattern = "Clause %pn.%n"
}

Labeller "ClauseLabeller" {
  id = "clause_labeller"
  sequence = ref:(DecimalNumericSequence)
  context = ref:(PartContext)
  parent = ref:(PartLabeller)
  type = "clause"
  template = ref:(ClauseLabelTemplate)
  global_template = ref:(ClauseGlobalLabelTemplate)
}

LabelTemplate "CitationLabelTemplate" {
  pattern = "see %target"
}

Labeller "CitationLabeller" {
  id = "citation_labeller"
  context = ref:(PartContext)
  type = "citation"
  template = ref:(CitationLabelTemplate)
}

LabelTemplate "CrossCitationLabelTemplate" {
  pattern = "see %target of %target_parent"
}

Labeller "CrossCitationLabeller" {
  id = "cross_citation_labeller"
  context = ref:(PartContext)
  type = "cross_citation"
  template = ref:(CrossCitationLabelTemplate)
}

LabelTemplate "FormsLabelTemplate" {
  pattern = "%target|%target_assignment|%target_h|%target_parent"
}

Labeller "FormsLabeller" {
  id = "forms_labeller"
  context = ref:(PartContext)
  type = "forms_citation"
  template = ref:(FormsLabelTemplate)
}
"#;

fn el(etype: &str, id: &str) -> Element {
    Element {
        etype: etype.to_string(),
        id: id.to_string(),
        context: None,
        definition: None,
        number: None,
        target: None,
        children: Vec::new(),
    }
}

fn citation(etype: &str, id: &str, target: Option<&str>) -> Element {
    let mut element = el(etype, id);
    element.target = target.map(str::to_string);
    element
}

fn part(id: &str, children: Vec<Element>) -> Element {
    let mut element = el("part", id);
    element.context = Some("PartContext".to_string());
    element.children = children;
    element
}

/// Two parts; part 1 cites a clause of part 2 (a forward reference), a
/// forms citation reads every target form, and part 2 cites a clause of
/// part 1 in the cross-part wording.
fn collection() -> Element {
    let mut collection = el("collection", "coll");
    collection.context = Some("CollectionContext".to_string());
    collection.children = vec![
        part(
            "p1",
            vec![
                el("clause", "p1_c1"),
                {
                    let mut c = el("clause", "p1_c2");
                    c.children = vec![
                        citation("citation", "p1_cit", Some("p2_c1")),
                        citation("forms_citation", "p1_forms", Some("p2_c2")),
                    ];
                    c
                },
            ],
        ),
        part(
            "p2",
            vec![
                el("clause", "p2_c1"),
                {
                    let mut c = el("clause", "p2_c2");
                    c.children = vec![cross_citation("p2_cit", Some("p1_c2"))];
                    c
                },
            ],
        ),
    ];
    collection
}

fn cross_citation(id: &str, target: Option<&str>) -> Element {
    citation("cross_citation", id, target)
}

fn label_of<'a>(engine: &'a Engine, id: &str) -> &'a kaleidl::Label {
    engine
        .result()
        .labels_by_element_id()
        .get(id)
        .unwrap_or_else(|| panic!("no label for {id}"))
}

fn label_error(engine: &mut Engine, tree: &Element) -> String {
    match engine.label(tree) {
        Ok(_) => panic!("expected label() to fail"),
        Err(err) => err.to_string(),
    }
}

#[test]
fn a_collection_is_one_tree_and_a_citation_renders_its_targets_label() {
    let profile = kaleidl::load_lml(COLLECTION_PROFILE).expect("profile loads");
    let tree = collection();
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&tree).expect("labels");

    // The parts and clauses number per part, the tree's own contexts
    // doing the scoping — no collection concept in the engine.
    assert_eq!(label_of(&engine, "p1").value, "Part 1");
    assert_eq!(label_of(&engine, "p2").value, "Part 2");
    assert_eq!(label_of(&engine, "p1_c1").value, "1.1");
    assert_eq!(label_of(&engine, "p1_c1").reference, "Clause 1.1");
    assert_eq!(label_of(&engine, "p2_c1").value, "2.1");
    assert_eq!(label_of(&engine, "p2_c1").reference, "Clause 2.1");

    // `%target` is the target's reference form; the target is later in
    // the walk (a forward reference).
    assert_eq!(label_of(&engine, "p1_cit").value, "see Clause 2.1");
    assert_eq!(label_of(&engine, "p1_forms").value, "Clause 2.2|2.2|2.2|Part 2");
    // `%target_parent` is the global label of the target's carrier: the
    // "of Part 1" of a reference into another part.
    assert_eq!(label_of(&engine, "p2_cit").value, "see Clause 1.2 of Part 1");
}

#[test]
fn target_references_chain_and_resolve_recursively() {
    let profile = kaleidl::load_lml(COLLECTION_PROFILE).expect("profile loads");
    let mut p1 = part(
        "p1",
        vec![el("clause", "p1_c1"), el("clause", "p1_c2")],
    );
    // A citation of a citation: its target's own label is a reference.
    p1.children.push(citation("citation", "first", Some("p1_c2")));
    p1.children
        .push(citation("citation", "second", Some("first")));
    let mut tree = el("collection", "coll");
    tree.context = Some("CollectionContext".to_string());
    tree.children = vec![p1];
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&tree).expect("labels");
    assert_eq!(label_of(&engine, "first").value, "see Clause 1.2");
    assert_eq!(label_of(&engine, "second").value, "see see Clause 1.2");
}

#[test]
fn target_errors_name_the_problem() {
    let profile = kaleidl::load_lml(COLLECTION_PROFILE).expect("profile loads");

    // A target id that names no labeled element.
    let mut tree = el("collection", "coll");
    tree.context = Some("CollectionContext".to_string());
    tree.children = vec![part(
        "p1",
        vec![citation("citation", "c", Some("absent"))],
    )];
    let mut engine = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    let err = label_error(&mut engine, &tree);
    assert!(err.contains("target reference names no labeled element"), "{err}");

    // `%target` on an element that carries no target.
    let mut tree = el("collection", "coll");
    tree.context = Some("CollectionContext".to_string());
    tree.children = vec![part("p1", vec![citation("citation", "c", None)])];
    let mut engine = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    let err = label_error(&mut engine, &tree);
    assert!(err.contains("uses %target but the element has no target"), "{err}");

    // A cycle through two citations.
    let mut tree = el("collection", "coll");
    tree.context = Some("CollectionContext".to_string());
    tree.children = vec![part(
        "p1",
        vec![
            citation("citation", "a", Some("b")),
            citation("citation", "b", Some("a")),
        ],
    )];
    let mut engine = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    let err = label_error(&mut engine, &tree);
    assert!(err.contains("cyclic target reference"), "{err}");

    // `%target_h` on a target that carries no hierarchical label.
    let mut tree = el("collection", "coll");
    tree.context = Some("CollectionContext".to_string());
    tree.children = vec![part(
        "p1",
        vec![
            citation("citation", "seqless", Some("p1_c1")),
            el("clause", "p1_c1"),
            citation("forms_citation", "f", Some("seqless")),
        ],
    )];
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let err = label_error(&mut engine, &tree);
    assert!(err.contains("has no hierarchical label"), "{err}");
}

#[test]
fn relabel_re_resolves_target_references() {
    let profile = kaleidl::load_lml(COLLECTION_PROFILE).expect("profile loads");
    let tree = collection();
    let mut engine = Engine::new(profile.clone(), HashMap::new()).expect("engine");
    engine.label(&tree).expect("labels");
    assert_eq!(label_of(&engine, "p2_cit").value, "see Clause 1.2 of Part 1");

    // Insert a clause before p1_c2: every later clause of part 1 moves
    // by one, and the citation in part 2 must follow its target.
    let moved = part(
        "p1",
        vec![
            el("clause", "p1_c1"),
            el("clause", "p1_new"),
            {
                let mut c = el("clause", "p1_c2");
                c.children = vec![
                    citation("citation", "p1_cit", Some("p2_c1")),
                    citation("forms_citation", "p1_forms", Some("p2_c2")),
                ];
                c
            },
        ],
    );
    engine.relabel(&[0], &moved).expect("relabel");
    assert_eq!(label_of(&engine, "p1_c2").value, "1.3");
    assert_eq!(label_of(&engine, "p2_cit").value, "see Clause 1.3 of Part 1");
    assert_eq!(label_of(&engine, "p1_cit").value, "see Clause 2.1");

    // The relabel equals a full label of the edited tree.
    let mut edited = collection();
    edited.children[0] = moved;
    let mut full = Engine::new(profile, HashMap::new()).expect("engine");
    full.label(&edited).expect("labels");
    for (id, label) in full.result().labels_by_element_id() {
        assert_eq!(
            label_of(&engine, id).value,
            label.value,
            "label of {id} after relabel"
        );
        assert_eq!(label_of(&engine, id).reference, label.reference, "{id}");
    }
}
