//! Incremental relabel (kaleidl/kaleidl-rs#91): `Engine::relabel(path,
//! subtree)` equals a full `Engine::label` of the edited tree — the
//! labels keyed by element id, the document-order result and the
//! manifest record — for every subtree of the vector documents.

use kaleidl::{Element, Engine, Profile};
use std::collections::HashMap;

fn vectors_dir() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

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

struct VectorSet {
    profile: &'static str,
    document: &'static str,
}

const SETS: &[VectorSet] = &[
    VectorSet {
        profile: "iso_iec_label_style.yaml",
        document: "golden-tree.json",
    },
    VectorSet {
        profile: "iso_iec_label_style.yaml",
        document: "multi-annex-tree.json",
    },
    VectorSet {
        profile: "iso_iec_label_style.yaml",
        document: "list-levels-tree.json",
    },
    VectorSet {
        profile: "iso_iec_label_style.yaml",
        document: "directives-rules-tree.json",
    },
    VectorSet {
        profile: "iso_iec_label_style.yaml",
        document: "explicit-number-tree.json",
    },
    VectorSet {
        profile: "parent_separator_label_style.yaml",
        document: "parent-separator-tree.json",
    },
    VectorSet {
        profile: "mn112a-label-style.yaml",
        document: "mn112a-tree.json",
    },
    VectorSet {
        profile: "mn112-sequences.yaml",
        document: "sequences-tree.json",
    },
    VectorSet {
        profile: "sequence_zoo_label_style.yaml",
        document: "zoo-tree.json",
    },
    VectorSet {
        profile: "gb_2020_label_style.yaml",
        document: "gb-tree.json",
    },
    VectorSet {
        profile: "gb_2020_label_style.yaml",
        document: "gb-terms-tree.json",
    },
    VectorSet {
        profile: "jis_2019_label_style.yaml",
        document: "jis-tree.json",
    },
    VectorSet {
        profile: "chinese_ledger_financial_label_style.yaml",
        document: "ledger-financial-tree.json",
    },
    VectorSet {
        profile: "numerals_2_label_style.yaml",
        document: "numerals-2-tree.json",
    },
    VectorSet {
        profile: "mixed_join_label_style.yaml",
        document: "mixed-join-tree.json",
    },
];

fn profile_of(set: &VectorSet) -> Profile {
    let text = std::fs::read_to_string(format!("{}/profiles/{}", vectors_dir(), set.profile))
        .expect("profile vector");
    serde_yaml::from_str(&text).expect("profile parse")
}

fn document_of(set: &VectorSet) -> serde_json::Value {
    let text = std::fs::read_to_string(format!("{}/documents/{}", vectors_dir(), set.document))
        .expect("document vector");
    serde_json::from_str(&text).expect("document parse")
}

fn all_paths(node: &serde_json::Value, prefix: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    out.push(prefix.clone());
    if let Some(children) = node["children"].as_array() {
        for (index, child) in children.iter().enumerate() {
            prefix.push(index);
            all_paths(child, prefix, out);
            prefix.pop();
        }
    }
}

fn replace_at(node: &mut serde_json::Value, path: &[usize], replacement: serde_json::Value) {
    let Some((last, head)) = path.split_last() else {
        *node = replacement;
        return;
    };
    let mut parent = node;
    for &index in head {
        parent = &mut parent["children"][index];
    }
    parent["children"][*last] = replacement;
}

/// The three edits a subtree gets: a child appended (a counter moves),
/// the last child removed, and the subtree replaced unchanged.
fn mutate(node: &serde_json::Value, kind: usize) -> serde_json::Value {
    let mut mutated = node.clone();
    match kind {
        0 => {
            let template = mutated["children"]
                .as_array()
                .and_then(|children| children.first().cloned())
                .unwrap_or_else(|| {
                    serde_json::json!({
                        "type": "clause",
                        "id": "new-clause",
                        "context": "ClauseContext",
                        "children": []
                    })
                });
            let mut added = template.clone();
            added["id"] = serde_json::json!(format!(
                "{}--added",
                template["id"].as_str().unwrap_or("node")
            ));
            added["children"] = serde_json::json!([]);
            if let Some(children) = mutated["children"].as_array_mut() {
                children.push(added);
            } else {
                mutated["children"] = serde_json::json!([added]);
            }
        }
        1 => {
            if let Some(children) = mutated["children"].as_array_mut() {
                children.pop();
            }
        }
        _ => {}
    }
    mutated
}

fn assert_same(got: &Engine, want: &Engine, context: &str) {
    assert_eq!(got.labels, want.labels, "labels differ: {context}");
    assert_eq!(
        got.result().iter().collect::<Vec<_>>(),
        want.result().iter().collect::<Vec<_>>(),
        "result entries differ: {context}"
    );
    assert_eq!(
        got.result().manifest(),
        want.result().manifest(),
        "manifest differs: {context}"
    );
}

fn check_set(set: &VectorSet) {
    let profile = profile_of(set);
    let document = document_of(set);
    let root_json = &document["root"];
    let tree = parse_element(root_json);
    let mut prefix = Vec::new();
    let mut paths = Vec::new();
    all_paths(root_json, &mut prefix, &mut paths);

    for path in &paths {
        for kind in 0..3 {
            let replaced = mutate(json_at(root_json, path), kind);
            let mut edited_root = root_json.clone();
            replace_at(&mut edited_root, path, replaced.clone());

            let mut full = Engine::new(profile.clone(), HashMap::new()).expect("engine");
            full.label(&parse_element(&edited_root))
                .expect("full label");

            let mut incremental = Engine::new(profile.clone(), HashMap::new()).expect("engine");
            incremental.label(&tree).expect("label");
            incremental
                .relabel(path, &parse_element(&replaced))
                .expect("relabel");

            let context = format!("{} {} path {path:?} kind {kind}", set.document, set.profile);
            assert_same(&incremental, &full, &context);

            // A second relabel on the same engine (the snapshot was
            // spliced) must stay equal to a full walk too.
            if kind != 2 {
                let replaced_twice = mutate(json_at(&edited_root, path), (kind + 1) % 2);
                let mut edited_twice = edited_root.clone();
                replace_at(&mut edited_twice, path, replaced_twice.clone());
                let mut full_twice = Engine::new(profile.clone(), HashMap::new()).expect("engine");
                full_twice
                    .label(&parse_element(&edited_twice))
                    .expect("full label");
                let mut chained = Engine::new(profile.clone(), HashMap::new()).expect("engine");
                chained.label(&tree).expect("label");
                chained
                    .relabel(path, &parse_element(&replaced))
                    .expect("relabel");
                chained
                    .relabel(path, &parse_element(&replaced_twice))
                    .expect("relabel twice");
                assert_same(&chained, &full_twice, &format!("{context} (chained)"));
            }
        }
    }
}

fn json_at<'a>(root: &'a serde_json::Value, path: &[usize]) -> &'a serde_json::Value {
    let mut node = root;
    for &index in path {
        node = &node["children"][index];
    }
    node
}

#[test]
fn relabel_equals_label_for_every_vector_subtree() {
    for set in SETS {
        check_set(set);
    }
}

#[test]
fn relabel_requires_a_prior_label() {
    let set = &SETS[0];
    let profile = profile_of(set);
    let document = document_of(set);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    let subtree = parse_element(&document["root"]);
    let err = match engine.relabel(&[0], &subtree) {
        Ok(_) => panic!("relabel without a prior label must fail"),
        Err(err) => err,
    };
    assert!(err
        .to_string()
        .contains("relabel requires a completed label()"));
}

#[test]
fn relabel_refuses_a_path_the_tree_does_not_have() {
    let set = &SETS[0];
    let profile = profile_of(set);
    let document = document_of(set);
    let tree = parse_element(&document["root"]);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    engine.label(&tree).expect("label");
    let err = match engine.relabel(&[99], &parse_element(&document["root"])) {
        Ok(_) => panic!("an out-of-range path must fail"),
        Err(err) => err,
    };
    assert!(err.to_string().contains("not in the labeled tree"));
}

#[test]
fn checkpoint_exposes_the_plan_paths_and_counters() {
    let set = &SETS[0];
    let profile = profile_of(set);
    let document = document_of(set);
    let tree = parse_element(&document["root"]);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine");
    assert!(engine.checkpoint().is_none());
    engine.label(&tree).expect("label");
    let checkpoint = engine.checkpoint().expect("checkpoint after label");
    assert!(checkpoint.paths().len() >= engine.labels.len());
    assert!(
        checkpoint.paths().windows(2).all(|pair| pair[0] < pair[1]),
        "the checkpoint paths are in document order"
    );
    assert!(!checkpoint.counts().is_empty());
    assert!(!checkpoint.totals().is_empty());
    assert_eq!(checkpoint.context_at(&[0]), Some("ClauseContext"));
    assert_eq!(checkpoint.context_at(&[99]), None);
}

#[test]
fn a_session_keeps_the_tree_alive_across_relabels() {
    use kaleidl::Session;
    let set = &SETS[0];
    let profile = profile_of(set);
    let document = document_of(set);
    let root_json = &document["root"];
    let mut prefix = Vec::new();
    let mut paths = Vec::new();
    all_paths(root_json, &mut prefix, &mut paths);
    for path in &paths {
        for kind in 0..3 {
            let replaced = mutate(json_at(root_json, path), kind);
            let mut edited_root = root_json.clone();
            replace_at(&mut edited_root, path, replaced.clone());
            let mut full = Engine::new(profile.clone(), HashMap::new()).expect("engine");
            full.label(&parse_element(&edited_root))
                .expect("full label");
            let mut session =
                Session::label(profile.clone(), HashMap::new(), parse_element(root_json))
                    .expect("session label");
            session
                .relabel(path, parse_element(&replaced))
                .expect("session relabel");
            assert_same_result(session.result(), full.result(), "session");
            if kind != 2 {
                let replaced_twice = mutate(json_at(&edited_root, path), (kind + 1) % 2);
                let mut edited_twice = edited_root.clone();
                replace_at(&mut edited_twice, path, replaced_twice.clone());
                let mut full_twice = Engine::new(profile.clone(), HashMap::new()).expect("engine");
                full_twice
                    .label(&parse_element(&edited_twice))
                    .expect("full label");
                session
                    .relabel(path, parse_element(&replaced_twice))
                    .expect("relabel twice");
                assert_same_result(session.result(), full_twice.result(), "session chained");
            }
        }
    }
}

fn assert_same_result(got: &kaleidl::Result, want: &kaleidl::Result, context: &str) {
    assert_eq!(
        got.iter().collect::<Vec<_>>(),
        want.iter().collect::<Vec<_>>(),
        "result entries differ: {context}"
    );
    assert_eq!(
        got.manifest(),
        want.manifest(),
        "manifest differs: {context}"
    );
}
