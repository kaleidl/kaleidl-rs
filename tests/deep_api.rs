//! The additive runtime surface from the testsuite API audit
//! (kaleidl/kaleidl#28 item 3): the full `Label` (hierarchical path,
//! sequence value, position, labeller id), the `Result` surface
//! (document-order labels, lookup by element identity,
//! `labels_by_element_id`), the `Profile` named lookups, and
//! `Element` completeness (`definition`, `add_child`, depth-first
//! iteration) — exercised over the vendored iso profile vectors, as
//! the gem fills those fields during the walk
//! (`lib/kaleidl/runtime/engine.rb`).

use kaleidl::{builtin_sequence, sequence_value, Element, Engine, Instance, Profile};
use std::collections::HashMap;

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

#[derive(serde::Deserialize)]
struct ExpectedEntry {
    assignment: String,
    reference: String,
}

fn vectors_dir() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

fn read_profile(name: &str) -> Profile {
    let text = std::fs::read_to_string(format!("{}/profiles/{name}", vectors_dir()))
        .expect("profile vector");
    serde_yaml::from_str(&text).expect("profile parse")
}

/// The golden-tree run over the vendored iso profile: the tree and the
/// finished engine. `Engine` holds no borrow of the tree, so both can
/// travel together.
fn golden_run() -> (Element, Engine) {
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!("{}/documents/golden-tree.json", vectors_dir()))
            .expect("document vector"),
    )
    .expect("document parse");
    let tree = parse_element(&doc["root"]);
    let mut engine = Engine::new(read_profile("iso_iec_label_style.yaml"), HashMap::new())
        .expect("engine build");
    engine.label(&tree).expect("label run");
    (tree, engine)
}

fn by_id<'a>(tree: &'a Element, id: &str) -> &'a Element {
    tree.iter()
        .find(|element| element.id == id)
        .unwrap_or_else(|| panic!("{id} in the walked tree"))
}

#[test]
fn result_labels_by_element_id_matches_the_vector_map() {
    let want_text = std::fs::read_to_string(format!(
        "{}/expected/golden-tree-labels.json",
        vectors_dir()
    ))
    .expect("expected vector");
    let want: HashMap<String, ExpectedEntry> =
        serde_json::from_str(&want_text).expect("expected parse");
    let (_tree, engine) = golden_run();
    let labels = engine.result().labels_by_element_id();
    assert_eq!(labels.len(), want.len(), "the id sets must match exactly");
    for (id, entry) in &want {
        let label = labels
            .get(id)
            .unwrap_or_else(|| panic!("no label assigned to {id}"));
        assert_eq!(label.value, entry.assignment, "assignment for {id}");
        assert_eq!(label.reference, entry.reference, "reference for {id}");
    }
}

#[test]
fn the_manifest_carries_every_label_record_in_document_order() {
    let want: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(format!(
            "{}/expected/golden-tree-labels.json",
            vectors_dir()
        ))
        .expect("expected vector"),
    )
    .expect("expected parse");
    let (tree, engine) = golden_run();
    let result = engine.result();
    let manifest = result.manifest();
    let entries = manifest.as_object().expect("an object keyed by element id");

    // Key order is the walk's: the labeled elements' ids as the tree
    // yields them.
    let walked: Vec<&str> = tree
        .iter()
        .filter(|element| result.label_for(element).is_some())
        .map(|element| element.id.as_str())
        .collect();
    assert!(entries
        .keys()
        .map(String::as_str)
        .eq(walked.iter().copied()));

    for (id, entry) in entries {
        assert_eq!(
            entry,
            &result.labels_by_element_id()[id].manifest(),
            "{id}: the entry is the label's own record"
        );
        let mut keys: Vec<&str> = entry
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "anchor",
                "assignment",
                "hierarchical",
                "labeller_id",
                "position",
                "reference",
                "sequence_value"
            ]
        );
        assert_eq!(entry["assignment"], want[id]["assignment"], "{id}");
        assert_eq!(entry["reference"], want[id]["reference"], "{id}");
    }
    // The provenance behind three golden-tree labels.
    assert_eq!(manifest["scope"]["hierarchical"], "1");
    assert_eq!(manifest["scope"]["sequence_value"], "1");
    assert_eq!(manifest["scope"]["position"], 1);
    assert_eq!(manifest["scope"]["labeller_id"], "clause_labeller");
    assert_eq!(manifest["general"]["hierarchical"], "1.1");
    assert_eq!(manifest["fig_arch"]["labeller_id"], "figure_labeller");
    assert_eq!(manifest["note_single"]["reference"], "Clause 2, NOTE");
    assert_eq!(manifest["note_single"]["labeller_id"], "note_labeller");

    // The text form is the same manifest, pretty-printed, newline-terminated.
    let text = result.manifest_json();
    assert!(text.ends_with('\n'));
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&text).unwrap(),
        manifest
    );
}

#[test]
fn hierarchical_of_a_subclause_is_its_dotted_path() {
    let (tree, engine) = golden_run();
    let result = engine.result();

    let general = by_id(&tree, "general");
    let label = result.label_for(general).expect("subclause labeled");
    assert_eq!(label.hierarchical.as_deref(), Some("1.1"));
    assert_eq!(label.value, "1.1");

    // The annex clause's path runs through the annex letter.
    let intro = by_id(&tree, "annex_a_intro");
    let label = result.label_for(intro).expect("annex clause labeled");
    assert_eq!(label.hierarchical.as_deref(), Some("A.1"));
    assert_eq!(label.reference, "Clause A.1");

    // The annex itself opens the chain.
    let annex_a = by_id(&tree, "annex_a");
    let label = result.label_for(annex_a).expect("annex labeled");
    assert_eq!(label.hierarchical.as_deref(), Some("A"));
}

#[test]
fn clause_positions_match_the_assignment_numbers() {
    let (tree, engine) = golden_run();
    let result = engine.result();

    for (id, position, sequence) in [
        ("scope", 1, "1"),
        ("requirements", 2, "2"),
        ("compliance", 3, "3"),
    ] {
        let label = result.label_for(by_id(&tree, id)).expect("clause labeled");
        assert_eq!(label.position, Some(position), "position of {id}");
        assert_eq!(label.sequence_value.as_deref(), Some(sequence));
    }
    // Annexes number independently: A is first, B second.
    let annex_a = result.label_for(by_id(&tree, "annex_a")).unwrap();
    assert_eq!(annex_a.position, Some(1));
    let annex_b = result.label_for(by_id(&tree, "annex_b")).unwrap();
    assert_eq!(annex_b.position, Some(2));

    // The assigning labeller travels with the label.
    assert_eq!(
        result.label_for(by_id(&tree, "scope")).unwrap().labeller_id,
        Some("clause_labeller".into())
    );
    assert_eq!(
        result
            .label_for(by_id(&tree, "scope"))
            .unwrap()
            .content_element
            .as_deref(),
        Some("scope")
    );
    assert_eq!(annex_a.labeller_id, Some("annex_labeller".into()));
    assert_eq!(
        result
            .label_for(by_id(&tree, "annex_a_intro"))
            .unwrap()
            .labeller_id,
        Some("annex_clause_labeller".into())
    );
}

#[test]
fn sequence_value_spot_checks_over_the_walk_and_the_registry() {
    let (tree, engine) = golden_run();
    let result = engine.result();
    // Annex sequence values come from the ISO style's upper-alpha
    // sequence (the vectors carry no roman-upper annex): A, then B.
    assert_eq!(
        result
            .label_for(by_id(&tree, "annex_a"))
            .unwrap()
            .sequence_value,
        Some("A".into())
    );
    assert_eq!(
        result
            .label_for(by_id(&tree, "annex_b"))
            .unwrap()
            .sequence_value,
        Some("B".into())
    );
    // A note without a numeric role still carries its position value.
    assert_eq!(
        result
            .label_for(by_id(&tree, "note_single"))
            .unwrap()
            .sequence_value,
        Some("1".into())
    );
    // Roman upper through the builtin registry (MN 112 default
    // sequences).
    let roman = builtin_sequence("RomanUpperNumericSequence").expect("builtin roman upper");
    assert_eq!(sequence_value(&roman, 1, None).expect("roman 1"), "I");
    assert_eq!(sequence_value(&roman, 4, None).expect("roman 4"), "IV");
}

#[test]
fn labeller_by_id_round_trips_through_the_named_lookup() {
    let profile = read_profile("iso_iec_label_style.yaml");
    let clause = profile
        .labeller_by_id("clause_labeller")
        .expect("clause labeller by id");
    assert_eq!(clause.instance_type, "Labeller");
    assert_eq!(clause.name, "ClauseLabeller");
    // The named lookup lands on the same instance.
    assert_eq!(profile.labeller("ClauseLabeller"), Some(clause));
    // And the instance's id resolves back to itself.
    let id = clause.prop_str("id").expect("the labeller carries an id");
    assert_eq!(profile.labeller_by_id(id), Some(clause));

    assert!(profile.labeller_by_id("no_such_labeller").is_none());
    assert!(profile.labeller("NoSuchLabeller").is_none());
    // Typed lookups do not cross type boundaries: contexts, templates
    // and sequences resolve only through their own accessors.
    assert!(profile.labeller("DocumentContext").is_none());
    assert!(profile.context("ClauseLabeller").is_none());
}

#[test]
fn profile_style_element_and_label_tables_match_the_gem() {
    let profile = read_profile("iso_iec_label_style.yaml");
    assert_eq!(
        profile.style().map(|instance| instance.name.as_str()),
        Some("ISOIECLabelStyle")
    );
    assert!(profile.element("NoSuchElement").is_none());
    assert!(profile.label("NoSuchLabel").is_none());

    let empty = |name: &str, instance_type: &str| Instance {
        name: name.to_string(),
        instance_type: instance_type.to_string(),
        properties: serde_json::json!({}),
    };
    let with_models = Profile {
        instances: vec![
            empty("S", "LabelStyle"),
            empty("CE", "ContentElement"),
            empty("L", "Label"),
        ],
    };
    assert_eq!(with_models.style().map(|i| i.name.as_str()), Some("S"));
    assert_eq!(
        with_models.element("CE").map(|i| i.name.as_str()),
        Some("CE")
    );
    assert_eq!(with_models.label("L").map(|i| i.name.as_str()), Some("L"));
    assert!(with_models.element("S").is_none());
    assert!(with_models.label("CE").is_none());
}

#[test]
fn profile_named_lookups_and_listings_resolve_over_the_instances_table() {
    let profile = read_profile("iso_iec_label_style.yaml");
    let context = profile
        .context("DocumentContext")
        .expect("document context");
    assert_eq!(context.instance_type, "LabelContext");
    assert_eq!(context.prop_str("name"), Some("document"));
    let template = profile
        .template("ClauseLabelTemplate")
        .expect("clause template");
    assert_eq!(template.pattern(), "%n");
    assert!(profile.context("NoSuchContext").is_none());

    // The listings are declaration order over the typed tables.
    let labellers = profile.labeller_names();
    assert!(labellers.contains(&"ClauseLabeller"));
    assert!(labellers.contains(&"AnnexClauseLabeller"));
    assert!(profile.context_names().contains(&"DocumentContext"));
    assert!(profile.context_names().contains(&"AnnexContext"));
    assert!(profile.template_names().contains(&"ClauseLabelTemplate"));
    assert!(profile
        .template_names()
        .contains(&"AnnexGlobalLabelTemplate"));
    // The ISO style references the builtin registry sequences but
    // declares none of them as instances.
    assert!(profile.sequence_names().is_empty());
    assert!(profile.sequence("DecimalNumericSequence").is_none());

    // The sequences style declares profile instances: numeric and
    // character sequences both resolve.
    let sequences = read_profile("mn112-sequences.yaml");
    let numeric = sequences
        .sequence("Mn112ThreeIncrementSequence")
        .expect("declared numeric sequence");
    assert_eq!(numeric.instance_type, "NumericSequence");
    assert_eq!(
        sequences
            .sequence("Mn112RepeatCharacterSequence")
            .expect("declared character sequence")
            .instance_type,
        "CharacterSequence"
    );
    let names = sequences.sequence_names();
    assert!(names.contains(&"Mn112ThreeIncrementSequence"));
    assert!(names.contains(&"Mn112RepeatCharacterSequence"));
    assert_eq!(names.len(), sequences.sequence_names().len());
}

#[test]
fn result_iterates_in_document_order_and_resolves_by_element_identity() {
    let (tree, engine) = golden_run();
    let result = engine.result();
    assert_eq!(result.len(), 17);
    assert!(!result.is_empty());

    // Walk order: the first labeled element is the scope clause, the
    // last is the second annex.
    let references: Vec<&str> = result
        .iter()
        .map(|label| label.reference.as_str())
        .collect();
    assert_eq!(references.first(), Some(&"Clause 1"));
    assert_eq!(references.get(1), Some(&"1.1"));
    assert_eq!(references.last(), Some(&"Annex B"));

    // Local and global forms resolve by element identity.
    let scope = by_id(&tree, "scope");
    assert_eq!(result.local_for(scope), Some("1"));
    assert_eq!(result.global_for(scope), Some("Clause 1"));
    assert_eq!(
        result.label_for(scope).map(|label| label.value.as_str()),
        Some("1")
    );

    // The document root binds no labeller for its type.
    assert_eq!(result.label_for(&tree), None);
    assert_eq!(result.local_for(&tree), None);
    assert_eq!(result.global_for(&tree), None);

    // Identity, not equality — as the gem's compare_by_identity map: a
    // cloned equal element is a different node and resolves to nothing.
    let clone = scope.clone();
    assert_eq!(result.label_for(&clone), None);
}

#[test]
fn the_labels_map_and_the_result_stay_consistent() {
    let (_tree, engine) = golden_run();
    let by_id = engine.result().labels_by_element_id();
    assert_eq!(engine.labels.len(), by_id.len());
    for (id, label) in &engine.labels {
        let result_label = &by_id[id];
        assert_eq!(label.value, result_label.value);
        assert_eq!(label.reference, result_label.reference);
        assert_eq!(label.hierarchical, result_label.hierarchical);
        assert_eq!(label.sequence_value, result_label.sequence_value);
        assert_eq!(label.position, result_label.position);
        assert_eq!(label.labeller_id, result_label.labeller_id);
    }
}

#[test]
fn a_manual_result_records_labels_by_identity_and_omits_idless_elements() {
    let mut result = kaleidl::Result::new();
    assert!(result.is_empty());

    let clause = Element {
        etype: "clause".into(),
        id: "c1".into(),
        context: None,
        definition: None,
        number: None,
        target: None,
        children: Vec::new(),
    };
    result.add(
        &clause,
        kaleidl::Label {
            value: "1".into(),
            reference: "Clause 1".into(),
            hierarchical: Some("1".into()),
            sequence_value: Some("1".into()),
            position: Some(1),
            labeller_id: Some("clause_labeller".into()),
            content_element: Some("c1".into()),
            anchor: None,
        },
    );
    assert_eq!(result.len(), 1);
    assert_eq!(result.local_for(&clause), Some("1"));
    assert_eq!(result.global_for(&clause), Some("Clause 1"));
    assert_eq!(result.labels_by_element_id()["c1"].position, Some(1));

    // An id-less element is kept by identity but omitted from the id
    // map, as the gem's labels_by_element_id does.
    let anon = Element {
        etype: "note".into(),
        id: String::new(),
        context: None,
        definition: None,
        number: None,
        target: None,
        children: Vec::new(),
    };
    result.add(
        &anon,
        kaleidl::Label {
            value: "NOTE".into(),
            reference: "NOTE".into(),
            hierarchical: None,
            sequence_value: None,
            position: Some(1),
            labeller_id: None,
            content_element: None,
            anchor: None,
        },
    );
    assert_eq!(result.len(), 2);
    assert_eq!(result.local_for(&anon), Some("NOTE"));
    assert_eq!(result.labels_by_element_id().len(), 1);
}

#[test]
fn elements_add_children_and_iterate_depth_first() {
    let element = |id: &str| Element {
        etype: "clause".into(),
        id: id.into(),
        context: None,
        definition: None,
        number: None,
        target: None,
        children: Vec::new(),
    };
    let mut root = Element {
        etype: "document".into(),
        id: "doc".into(),
        context: None,
        definition: Some("the document".into()),
        number: None,
        target: None,
        children: Vec::new(),
    };
    let mut clause = element("c1");
    clause.add_child(element("c1_s1"));
    root.add_child(clause);
    root.add_child(element("c2"));

    // Pre-order: the element itself, then each child's subtree.
    let ids: Vec<&str> = root.iter().map(|element| element.id.as_str()).collect();
    assert_eq!(ids, vec!["doc", "c1", "c1_s1", "c2"]);

    assert_eq!(root.definition.as_deref(), Some("the document"));
    assert_eq!(root.children.len(), 2);

    // add_child returns the parent for chaining.
    root.add_child(element("n1")).add_child(element("n2"));
    assert_eq!(root.children.len(), 4);
    assert_eq!(root.iter().count(), 6);
}

#[test]
fn resolver_validates_style_references_and_exposes_the_gem_accessors() {
    use kaleidl::{Error, Resolver};
    let instance = |name: &str, instance_type: &str, properties: serde_json::Value| Instance {
        name: name.to_string(),
        instance_type: instance_type.to_string(),
        properties,
    };
    let missing_style = Profile {
        instances: vec![
            instance(
                "S",
                "LabelStyle",
                serde_json::json!({"name": "S", "labellers": ["id:nope"]}),
            ),
            instance(
                "DocumentContext",
                "LabelContext",
                serde_json::json!({"name": "document"}),
            ),
        ],
    };
    match Resolver::new(missing_style) {
        Err(err) => assert!(
            err.0.contains("references undefined instances: id:nope"),
            "got {}",
            err.0
        ),
        Ok(_) => panic!("undefined style labeller reference must fail"),
    }
    let missing_context = Profile {
        instances: vec![instance(
            "L",
            "Labeller",
            serde_json::json!({"id": "l", "context": {"ref": "NoSuch"}, "type": "clause"}),
        )],
    };
    match Resolver::new(missing_context) {
        Err(err) => assert!(
            err.0.contains("references undefined context"),
            "got {}",
            err.0
        ),
        Ok(_) => panic!("undefined labeller context must fail"),
    }

    let resolver = Resolver::new(read_profile("iso_iec_label_style.yaml")).expect("resolver");
    assert_eq!(resolver.context_name("ClauseContext"), Some("clause"));
    assert!(resolver
        .contexts_with_parent("ClauseContext")
        .iter()
        .any(|name| name == "SubclauseContext"));
    assert!(resolver
        .contexts_named("clause")
        .iter()
        .any(|name| name == "ClauseContext"));
    assert_eq!(
        resolver
            .lookup_sequence("DecimalNumericSequence")
            .map(|i| i.name),
        Some("DecimalNumericSequence".to_string())
    );
    assert_eq!(
        resolver
            .sequence_value("DecimalNumericSequence", 2)
            .ok()
            .flatten(),
        Some("2".to_string())
    );
    assert_eq!(resolver.sequence_value("", 2).ok().flatten(), None);
    assert!(matches!(
        resolver.sequence_value("NoSuchSequence", 1),
        Err(Error::Resolution(_))
    ));
    assert!(resolver.descendant_labeller("ClauseLabeller", "SubclauseLabeller"));
    assert!(!resolver.descendant_labeller("SubclauseLabeller", "ClauseLabeller"));
    let subclause = resolver
        .profile()
        .labeller("SubclauseLabeller")
        .expect("subclause");
    assert_eq!(
        resolver.parent_labeller_name(subclause),
        Some("ClauseLabeller".to_string())
    );
}

#[test]
fn engine_accepts_a_resolver_and_element_exposes_label_context() {
    use kaleidl::Resolver;
    let resolver = Resolver::new(read_profile("iso_iec_label_style.yaml")).expect("resolver");
    let engine = Engine::new(resolver, HashMap::new()).expect("engine from resolver");
    assert_eq!(
        engine.resolved().profile().style().map(|i| i.name.as_str()),
        Some("ISOIECLabelStyle")
    );
    let element = Element {
        etype: "clause".into(),
        id: "c1".into(),
        context: Some("ClauseContext".into()),
        definition: None,
        number: None,
        target: None,
        children: Vec::new(),
    };
    assert_eq!(element.label_context(), Some("ClauseContext"));
}
