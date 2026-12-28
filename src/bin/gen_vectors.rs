//! Vector generator: runs the kaleidl-rs core over a testsuite vector
//! document and emits the expected labels map. The Rust port of the
//! testsuite's `tools/gen_vectors.rb` — and per the owner directive
//! (2026-12-10) the fleet's generation authority: the core crate is
//! the conformance implementation, so the expected maps regenerate
//! from this bin.
//!
//! Usage: gen_vectors <profile.lml|profile.yaml> <document.json>
//!        <out.json> [labels.json]
//!
//! The profile is given as the LML realization (the SSOT;
//! `load_profile` dispatches on the extension, so a .yaml path works
//! equally). The document JSON:
//! `{ "root": { type, id, context?, children? } }`.
//! The optional labels JSON is the host i18n vocabulary handed to
//! `Engine::new`. The output map is keyed by element id with
//! `assignment` and `reference` forms, serialized byte-identically
//! with the Ruby tool's `JSON.pretty_generate`: 2-space indentation,
//! document-order keys, no trailing newline.

use std::collections::HashMap;

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

/// Map a document node to the engine's content element (the Ruby
/// tool's `build`).
fn parse_element(value: &serde_json::Value) -> kaleidl::Element {
    kaleidl::Element {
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

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if !(3..=4).contains(&args.len()) {
        fail(
            "Usage: gen_vectors <profile.lml|profile.yaml> <document.json> <out.json> [labels.json]",
        );
    }
    let profile_path = &args[0];
    let document_path = &args[1];
    let out_path = &args[2];
    let labels_path = args.get(3).filter(|path| !path.is_empty());

    let profile = kaleidl::load_profile(profile_path)
        .unwrap_or_else(|err| fail(&format!("profile load failed: {err}")));
    let source = std::fs::read_to_string(document_path)
        .unwrap_or_else(|err| fail(&format!("cannot read {document_path}: {err}")));
    let document: serde_json::Value = serde_json::from_str(&source)
        .unwrap_or_else(|err| fail(&format!("document parse failed: {err}")));
    let tree = parse_element(&document["root"]);
    let labels: HashMap<String, String> = match labels_path {
        Some(path) => {
            let source = std::fs::read_to_string(path)
                .unwrap_or_else(|err| fail(&format!("cannot read {path}: {err}")));
            serde_json::from_str(&source)
                .unwrap_or_else(|err| fail(&format!("labels parse failed: {err}")))
        }
        None => HashMap::new(),
    };

    let mut engine = kaleidl::Engine::new(profile, labels)
        .unwrap_or_else(|err| fail(&format!("engine build failed: {err}")));
    engine
        .label(&tree)
        .unwrap_or_else(|err| fail(&format!("label run failed: {err}")));

    // The expected map: document-order entries keyed by element id.
    // Ruby hashes are insertion-ordered, so the Ruby tool's
    // transform_values over labels_by_element_id emits the walk order;
    // the tree's pre-order iteration reproduces it here.
    let result = engine.result();
    let mut entries: Vec<(String, String, String)> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for element in tree.iter() {
        if element.id.is_empty() {
            continue;
        }
        let Some(label) = result.label_for(element) else {
            continue;
        };
        if seen.insert(element.id.clone()) {
            entries.push((
                element.id.clone(),
                label.value.clone(),
                label.reference.clone(),
            ));
        } else {
            // Ruby hash semantics: re-assignment keeps the original
            // position and overwrites the value.
            if let Some(entry) = entries.iter_mut().find(|(id, _, _)| id == &element.id) {
                entry.1 = label.value.clone();
                entry.2 = label.reference.clone();
            }
        }
    }

    let text = serialize(&entries);
    std::fs::write(out_path, text)
        .unwrap_or_else(|err| fail(&format!("cannot write {out_path}: {err}")));
    eprintln!("labeled {} elements -> {out_path}", entries.len());
}

/// The Ruby `JSON.pretty_generate` envelope: two-space indentation,
/// `"key": value` separators, the closing brace on its own line, no
/// trailing newline.
fn serialize(entries: &[(String, String, String)]) -> String {
    if entries.is_empty() {
        return "{}".to_string();
    }
    let mut out = String::from("{");
    for (index, (id, assignment, reference)) in entries.iter().enumerate() {
        out.push_str(if index == 0 { "\n" } else { ",\n" });
        out.push_str(&format!(
            "  {}: {{\n    \"assignment\": {},\n    \"reference\": {}\n  }}",
            serde_json::to_string(id).expect("a string always serializes"),
            serde_json::to_string(assignment).expect("a string always serializes"),
            serde_json::to_string(reference).expect("a string always serializes"),
        ));
    }
    out.push_str("\n}");
    out
}
