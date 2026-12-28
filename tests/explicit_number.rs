//! An element's explicit `number` (an author's `number="3bis"` or
//! `number="0"`): the engine uses it as the sequence value and chains
//! it into the descendants' hierarchical labels; an all-digit number
//! moves the counter, any other leaves it alone.

use kaleidl::{Element, Engine, Profile};
use std::collections::HashMap;

fn iso_profile() -> Profile {
    let path = format!(
        "{}/vectors/profiles/iso_iec_label_style.yaml",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_yaml::from_str(&std::fs::read_to_string(path).expect("profile vector"))
        .expect("profile parse")
}

fn node(etype: &str, id: &str, context: Option<&str>, number: Option<&str>) -> Element {
    Element {
        etype: etype.into(),
        id: id.into(),
        context: context.map(str::to_string),
        definition: None,
        number: number.map(str::to_string),
        target: None,
        children: Vec::new(),
    }
}

fn clause(id: &str, number: Option<&str>) -> Element {
    node("clause", id, Some("ClauseContext"), number)
}

fn run(tree: &Element) -> HashMap<String, kaleidl::Label> {
    let mut engine = Engine::new(iso_profile(), HashMap::new()).expect("engine build");
    engine.label(tree).expect("label run");
    engine.result().labels_by_element_id().clone()
}

#[test]
fn an_explicit_number_replaces_the_value_and_digits_move_the_counter() {
    let mut bis = clause("c3bis", Some("3bis"));
    bis.add_child(node("subclause", "c3bis_1", Some("ClauseContext"), None));
    let mut root = node("document", "doc", Some("DocumentContext"), None);
    root.add_child(clause("c0", Some("0")));
    root.add_child(clause("c1", None));
    root.add_child(clause("c2", None));
    root.add_child(clause("c3", None));
    root.add_child(bis);
    root.add_child(clause("c4", None));
    root.add_child(clause("c10", Some("10")));
    root.add_child(clause("c11", None));

    let labels = run(&root);
    let value = |id: &str| labels[id].sequence_value.clone().unwrap();

    assert_eq!(
        ["c0", "c1", "c2", "c3", "c3bis", "c4", "c10", "c11"].map(value),
        ["0", "1", "2", "3", "3bis", "4", "10", "11"]
    );
    assert_eq!(labels["c3bis_1"].hierarchical.as_deref(), Some("3bis.1"));
    assert_eq!(labels["c3bis"].position, None);
    assert_eq!(labels["c4"].position, Some(4));
    assert_eq!(labels["c11"].position, Some(11));
}
