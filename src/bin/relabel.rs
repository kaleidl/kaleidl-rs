//! Incremental relabel check (kaleidl/kaleidl-rs#91).
//!
//! Usage: relabel [--manifest] <profile> <document.json> [labels.json]
//!
//! Labels the document, applies the differential fuzzer's deterministic
//! edit (kaleidl/kaleidl-testsuite tools/fuzz.sh --relabel: the root's
//! first child — or the root when it has no children — replaced by
//! itself plus one appended copy of its first child, its id suffixed
//! `--added`), and relabels through `Session::relabel`. The result is
//! checked against a full `label` of the edited tree — the labels in
//! document order and the manifest; a drift prints both and exits 1.
//! Prints the labels map of the edited document
//! (`{ id: { assignment, reference } }`), or the manifest with
//! `--manifest`: the text the fuzzer's `rs` row diffs.

use std::collections::HashMap;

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

fn read(path: &str) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|err| {
        eprintln!("relabel: {path}: {err}");
        std::process::exit(1);
    })
}

/// The fuzzer's edit (tools/fuzz.sh --relabel): the replaced node, its
/// path and the edited root.
fn fuzz_edit(root: &serde_json::Value) -> (Vec<usize>, serde_json::Value, serde_json::Value) {
    let has_children = root["children"]
        .as_array()
        .is_some_and(|children| !children.is_empty());
    let path: Vec<usize> = if has_children { vec![0] } else { vec![] };
    let node = if has_children {
        &root["children"][0]
    } else {
        root
    };
    let mut replacement = node.clone();
    let mut template = replacement["children"]
        .as_array()
        .and_then(|children| children.first())
        .cloned()
        .unwrap_or_else(|| {
            let mut stripped = replacement.clone();
            stripped["children"] = serde_json::json!([]);
            stripped
        });
    template["id"] = serde_json::json!(format!("{}--added", template["id"].as_str().unwrap_or("")));
    template["children"] = serde_json::json!([]);
    match replacement["children"].as_array_mut() {
        Some(children) => children.push(template),
        None => replacement["children"] = serde_json::json!([template]),
    }
    let mut edited = root.clone();
    if has_children {
        edited["children"][0] = replacement.clone();
    } else {
        edited = replacement.clone();
    }
    (path, replacement, edited)
}

fn main() {
    let mut as_manifest = false;
    let mut paths: Vec<String> = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--manifest" => as_manifest = true,
            other => paths.push(other.to_string()),
        }
    }
    if !(2..=3).contains(&paths.len()) {
        eprintln!("usage: relabel [--manifest] <profile> <document.json> [labels.json]");
        std::process::exit(2);
    }
    let profile = match kaleidl::load_profile(&paths[0]) {
        Ok(profile) => profile,
        Err(err) => {
            eprintln!("{}: {err}", paths[0]);
            std::process::exit(1);
        }
    };
    let document_text = read(&paths[1]);
    let document: serde_json::Value = match serde_json::from_str(&document_text) {
        Ok(document) => document,
        Err(err) => {
            eprintln!("{}: {err}", paths[1]);
            std::process::exit(1);
        }
    };
    let root = document.get("root").unwrap_or(&document);
    let labels: HashMap<String, String> = match paths.get(2) {
        Some(path) => match serde_json::from_str(&read(path)) {
            Ok(labels) => labels,
            Err(err) => {
                eprintln!("{}: {err}", path);
                std::process::exit(1);
            }
        },
        None => HashMap::new(),
    };

    let (path, replacement, edited) = fuzz_edit(root);
    let mut session =
        match kaleidl::Session::label(profile.clone(), labels.clone(), parse_element(root)) {
            Ok(session) => session,
            Err(err) => {
                eprintln!("relabel: label failed: {err}");
                std::process::exit(1);
            }
        };
    if let Err(err) = session.relabel(&path, parse_element(&replacement)) {
        eprintln!("relabel: relabel failed: {err}");
        std::process::exit(1);
    }
    let mut full = kaleidl::Engine::new(profile, labels).expect("engine");
    if let Err(err) = full.label(&parse_element(&edited)) {
        eprintln!("relabel: full label failed: {err}");
        std::process::exit(1);
    }
    let drifted = session.result().iter().ne(full.result().iter())
        || session.result().manifest() != full.result().manifest();
    if drifted {
        eprintln!("relabel drifted from a full label at {path:?}");
        eprintln!("relabel:\n{}", session.result().manifest_json());
        eprintln!("full:\n{}", full.result().manifest_json());
        std::process::exit(1);
    }

    if as_manifest {
        print!("{}", session.result().manifest_json());
        return;
    }
    let mut out = serde_json::Map::new();
    for label in session.result().iter() {
        if let Some(id) = label.content_element.as_deref().filter(|id| !id.is_empty()) {
            out.insert(
                id.to_string(),
                serde_json::json!({ "assignment": label.value, "reference": label.reference }),
            );
        }
    }
    println!("{}", serde_json::Value::Object(out));
}
