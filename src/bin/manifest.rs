//! Label manifest: the provenance of every label — the full label record
//! of each labeled element as JSON keyed by element id, in document
//! order (kaleidl/kaleidl-rs#85).
//!
//! Usage: manifest <profile.lml|profile.yaml> <document.json> [labels.json]
//!
//! Each entry carries:
//!   assignment      the rendered local label (the gem's `value`)
//!   reference       the rendered reference label
//!   hierarchical    the ancestor-chain path the labeller chains through
//!   sequence_value  the raw sequence value at the element's position
//!   position        1-based position among its like-labeled siblings
//!   labeller_id     the id of the assigning labeller
//! (null when the labeller carries no sequence / declares no id).

use std::collections::HashMap;

use serde_json::{Map, Value};

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

fn parse_element(value: &serde_json::Value) -> kaleidl::Element {
    kaleidl::Element {
        etype: value["type"].as_str().unwrap_or("").to_string(),
        id: value["id"].as_str().unwrap_or("").to_string(),
        context: value["context"].as_str().map(str::to_string),
        definition: value["definition"].as_str().map(str::to_string),
        number: value["number"].as_str().map(str::to_string),
        children: value["children"]
            .as_array()
            .map(|a| a.iter().map(parse_element).collect())
            .unwrap_or_default(),
    }
}

fn manifest_entry(label: &kaleidl::Label) -> Value {
    let mut entry = Map::new();
    entry.insert("assignment".into(), label.value.clone().into());
    entry.insert("reference".into(), label.reference.clone().into());
    entry.insert("hierarchical".into(), label.hierarchical.clone().into());
    entry.insert("sequence_value".into(), label.sequence_value.clone().into());
    entry.insert(
        "position".into(),
        label
            .position
            .map(|p| p as u64)
            .map_or(Value::Null, Value::from),
    );
    entry.insert("labeller_id".into(), label.labeller_id.clone().into());
    Value::Object(entry)
}

fn manifest(
    profile_path: &str,
    document_path: &str,
    labels_path: Option<&str>,
) -> Result<String, String> {
    let profile =
        kaleidl::load_profile(profile_path).map_err(|err| format!("profile load failed: {err}"))?;
    let source = std::fs::read_to_string(document_path)
        .map_err(|err| format!("cannot read {document_path}: {err}"))?;
    let document: serde_json::Value =
        serde_json::from_str(&source).map_err(|err| format!("document parse failed: {err}"))?;
    let tree = parse_element(&document["root"]);
    let labels: HashMap<String, String> = match labels_path {
        Some(path) => {
            let text = std::fs::read_to_string(path)
                .map_err(|err| format!("cannot read {path}: {err}"))?;
            serde_json::from_str(&text).map_err(|err| format!("labels parse failed: {err}"))?
        }
        None => HashMap::new(),
    };
    let mut engine = kaleidl::Engine::new(profile, labels).map_err(|err| err.to_string())?;
    engine.label(&tree).map_err(|err| err.to_string())?;
    let result = engine.result();
    // An insertion-ordered map: re-inserting an id keeps the original
    // position and overwrites the value (Ruby hash semantics, as in
    // gen_vectors).
    let mut out = Map::new();
    for element in tree.iter() {
        if element.id.is_empty() {
            continue;
        }
        if let Some(label) = result.label_for(element) {
            out.insert(element.id.clone(), manifest_entry(label));
        }
    }
    let mut text =
        serde_json::to_string_pretty(&Value::Object(out)).map_err(|err| err.to_string())?;
    text.push('\n');
    Ok(text)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !(2..=3).contains(&args.len()) {
        fail("Usage: manifest <profile.lml|profile.yaml> <document.json> [labels.json]");
    }
    let labels_path = args
        .get(2)
        .filter(|path| !path.is_empty())
        .map(|s| s.as_str());
    match manifest(&args[0], &args[1], labels_path) {
        Ok(text) => print!("{text}"),
        Err(err) => fail(&err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vectors() -> String {
        format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
    }

    #[test]
    fn the_golden_tree_manifest_carries_the_provenance() {
        let text = manifest(
            &format!("{}/profiles/iso_iec_label_style.yaml", vectors()),
            &format!("{}/documents/golden-tree.json", vectors()),
            None,
        )
        .expect("manifest runs");
        let doc: Value = serde_json::from_str(&text).unwrap();
        // The two forms stay what the expected map asserts.
        let expected: Value = serde_json::from_str(
            &std::fs::read_to_string(format!("{}/expected/golden-tree-labels.json", vectors()))
                .unwrap(),
        )
        .unwrap();
        for (id, entry) in doc.as_object().unwrap() {
            let want = &expected[id];
            assert_eq!(entry["assignment"], want["assignment"], "{id}");
            assert_eq!(entry["reference"], want["reference"], "{id}");
        }
        // Provenance: the first clause — sequence value 1, position 1,
        // hierarchical path 1, assigned by clause_labeller.
        let scope = &doc["scope"];
        assert_eq!(scope["sequence_value"], "1");
        assert_eq!(scope["position"], 1);
        assert_eq!(scope["hierarchical"], "1");
        assert_eq!(scope["labeller_id"], "clause_labeller");
        // A subclause chains through its ancestor's hierarchical path.
        let general = &doc["general"];
        assert_eq!(general["hierarchical"], "1.1");
        assert_eq!(general["position"], 1);
        // A figure counts its own sequence under the same clause path.
        let figure = &doc["fig_arch"];
        assert_eq!(figure["sequence_value"], "1");
        assert_eq!(figure["position"], 1);
        assert_eq!(figure["hierarchical"], "1");
        assert_eq!(figure["labeller_id"], "figure_labeller");
        // The note counts per clause, and its reference names the clause.
        let note = &doc["note_single"];
        assert_eq!(note["reference"], "Clause 2, NOTE");
        assert_eq!(note["labeller_id"], "note_labeller");
    }
}
