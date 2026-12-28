// Quickstart: load a profile, build a content tree, print its labels.
//
//   cargo run --example quickstart
use std::collections::HashMap;

use kaleidl::{load_profile, Element, Engine};

fn element(etype: &str, id: &str, context: &str) -> Element {
    Element {
        etype: etype.into(),
        id: id.into(),
        context: Some(context.into()),
        definition: None,
        number: None,
        target: None,
        children: Vec::new(),
    }
}

fn main() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/vectors/profiles/iso_iec_label_style.yaml"
    );
    let profile = load_profile(path).unwrap();

    // An element carrying a `context` declares where a labeling scope
    // starts; descendants inherit the nearest one.
    let mut scope = element("clause", "scope", "ClauseContext");
    scope.add_child(element("subclause", "general", "ClauseContext"));
    let mut doc = element("document", "doc", "DocumentContext");
    doc.add_child(scope);

    let mut engine = Engine::new(profile, HashMap::new()).unwrap();
    engine.label(&doc).unwrap();

    let labels = engine.result().labels_by_element_id();
    println!("{} | {}", labels["scope"].value, labels["scope"].reference);
    println!(
        "{} | {}",
        labels["general"].value, labels["general"].reference
    );
}
