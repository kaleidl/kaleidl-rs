//! Coverage-guided fuzzing of the engine (kaleidl/kaleidl-testsuite#96):
//! a profile (LML or YAML) and a document tree as JSON —
//! `{ "profile": "...", "document": {...} }` — are labeled, and the
//! labeling is held to the relabel:
//!
//! * `label` either fails with a typed error or succeeds — never panics;
//! * a `Session::relabel` of the root (the root plus one copy of its
//!   first child appended) must produce the same labels as a full
//!   `label` of the edited tree — the same equality the testsuite's
//!   `--relabel` fuzz pass holds the fleet to.
#![no_main]

use libfuzzer_sys::fuzz_target;
use std::collections::HashMap;

fn parse_element(value: &serde_json::Value) -> Option<kaleidl::Element> {
    let etype = value["type"].as_str()?;
    let id = value["id"].as_str()?;
    Some(kaleidl::Element {
        etype: etype.to_string(),
        id: id.to_string(),
        context: value["context"].as_str().map(str::to_string),
        definition: value["definition"].as_str().map(str::to_string),
        number: value["number"].as_str().map(str::to_string),
        target: value["target"].as_str().map(str::to_string),
        children: value["children"]
            .as_array()
            .map(|items| items.iter().filter_map(parse_element).collect())
            .unwrap_or_default(),
    })
}

fn load(profile_text: &str) -> Option<kaleidl::Profile> {
    if profile_text
        .lines()
        .any(|line| line.trim_start().starts_with("schema:"))
    {
        kaleidl::load_yaml(profile_text).ok()
    } else {
        kaleidl::load_lml(profile_text).ok()
    }
}

fuzz_target!(|data: &[u8]| {
    let Ok(text) = std::str::from_utf8(data) else {
        return;
    };
    let Ok(input) = serde_json::from_str::<serde_json::Value>(text) else {
        return;
    };
    let Some(profile_text) = input["profile"].as_str() else {
        return;
    };
    let Some(root) = parse_element(&input["document"]) else {
        return;
    };
    let Some(profile) = load(profile_text) else {
        return;
    };

    let mut engine = match kaleidl::Engine::new(profile.clone(), HashMap::new()) {
        Ok(engine) => engine,
        Err(_) => return,
    };
    if engine.label(&root).is_err() {
        return;
    }

    // The relabel of the root with one more child equals a full label of
    // the edited tree.
    let mut edited = root.clone();
    let added = match edited.children.first() {
        Some(first) => {
            let mut copy = first.clone();
            copy.id = format!("{}--added", first.id);
            copy.children.clear();
            copy
        }
        None => kaleidl::Element {
            etype: root.etype.clone(),
            id: format!("{}--added", root.id),
            context: root.context.clone(),
            definition: None,
            number: None,
            target: None,
            children: Vec::new(),
        },
    };
    edited.children.push(added);
    if engine.relabel(&[], &edited).is_err() {
        return;
    }
    let mut full = kaleidl::Engine::new(profile, HashMap::new()).expect("engine");
    if full.label(&edited).is_err() {
        // A full label refusing what the relabel accepted is a drift.
        panic!("relabel accepted an edited tree a full label refuses");
    }
    assert_eq!(
        engine.result().iter().collect::<Vec<_>>(),
        full.result().iter().collect::<Vec<_>>(),
        "relabel drifted from a full label of the edited tree"
    );
    assert_eq!(
        engine.result().manifest(),
        full.result().manifest(),
        "relabel manifest drifted from a full label of the edited tree"
    );
});
