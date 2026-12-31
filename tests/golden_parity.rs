//! Every expected labels map in the vendored testsuite vectors
//! (`vectors/expected/**/*-labels*.json`) is discovered and checked
//! against the engine with the profile, document and catalog the
//! conformance kit resolves (kaleidl/kaleidl-rs#149).
//!
//! The kit (`tools/conformance.py`) resolves an expected labels map in
//! two steps: the registered sets it knows by name (`contract_matrix.GOLDEN`
//! and the kit's `EXTRA_VECTORS` — a golden vector's filename does not
//! name its profile), and every other map by `_heuristic_metadata`:
//! `expected/<dir>/<name>-labels[-<lang>].json` mirrors
//! `documents/<dir>/<name>-tree.json` (or `<name>.json`) and
//! `profiles/<stem>_label_style.lml` (hyphens → underscores in the stem);
//! `-labels-<lang>` names `documents/[<dir>/]labels-<lang>.json` and a
//! CLDR/i18n run names `documents/[<dir>/]<doc-stem>-labels.json`.
//!
//! Discovery walks the expected directory, so a new vector tranche
//! (conventions, flavors, any heuristic-shaped set) is exercised with
//! no test-list edit.

use kaleidl::{Element, Engine, Label, Profile};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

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

/// One expected labels map resolved to its profile, document and
/// optional label catalog (all paths under `vectors/`).
struct VectorSet {
    profile: PathBuf,
    document: PathBuf,
    expected: PathBuf,
    labels: Option<PathBuf>,
}

/// The registered vector sets — the same table the conformance kit
/// carries (`contract_matrix.GOLDEN` + `EXTRA_VECTORS` in
/// `tools/conformance.py`): expected path relative to
/// `vectors/expected/`, profile relative to `vectors/profiles/`,
/// document relative to `vectors/documents/`, catalog relative to
/// `vectors/documents/`.
const REGISTERED: &[(&str, &str, &str, Option<&str>)] = &[
    (
        "golden-tree-labels.json",
        "iso_iec_label_style.lml",
        "golden-tree.json",
        None,
    ),
    (
        "multi-annex-tree-labels.json",
        "iso_iec_label_style.lml",
        "multi-annex-tree.json",
        None,
    ),
    (
        "list-levels-tree-labels.json",
        "iso_iec_label_style.lml",
        "list-levels-tree.json",
        None,
    ),
    (
        "directives-rules-tree-labels.json",
        "iso_iec_label_style.lml",
        "directives-rules-tree.json",
        None,
    ),
    (
        "clause-prefixed-tree-labels.json",
        "iso_iec_clause_prefixed_label_style.lml",
        "clause-prefixed-tree.json",
        None,
    ),
    (
        "vocab-tree-labels.json",
        "vocab-label-style.lml",
        "vocab-tree.json",
        None,
    ),
    (
        "vocab-tree-labels-fr.json",
        "vocab-label-style.lml",
        "vocab-tree.json",
        Some("labels-fr.json"),
    ),
    (
        "mn112a-tree-labels.json",
        "mn112a-label-style.lml",
        "mn112a-tree.json",
        None,
    ),
    (
        "mn112a-tree-labels-fr.json",
        "mn112a-label-style.lml",
        "mn112a-tree.json",
        Some("labels-fr.json"),
    ),
    (
        "sequences-tree-labels.json",
        "mn112-sequences.lml",
        "sequences-tree.json",
        None,
    ),
    (
        "zoo-tree-labels.json",
        "sequence_zoo_label_style.lml",
        "zoo-tree.json",
        None,
    ),
    (
        "gb-tree-labels.json",
        "gb_2020_label_style.lml",
        "gb-tree.json",
        None,
    ),
    (
        "gb-terms-tree-labels.json",
        "gb_2020_label_style.lml",
        "gb-terms-tree.json",
        None,
    ),
    (
        "jis-tree-labels.json",
        "jis_2019_label_style.lml",
        "jis-tree.json",
        None,
    ),
    (
        "explicit-number-tree-labels.json",
        "iso_iec_label_style.lml",
        "explicit-number-tree.json",
        None,
    ),
    (
        "numerals-2-tree-labels.json",
        "numerals_2_label_style.lml",
        "numerals-2-tree.json",
        None,
    ),
    (
        "ledger-financial-tree-labels.json",
        "chinese_ledger_financial_label_style.lml",
        "ledger-financial-tree.json",
        None,
    ),
    (
        "cldr-plurals-tree-labels.json",
        "cldr_plurals_label_style.lml",
        "cldr-plurals-tree.json",
        Some("cldr-plurals-labels.json"),
    ),
    (
        "i18n-sota-tree-labels.json",
        "i18n_sota_label_style.lml",
        "i18n-sota-tree.json",
        Some("i18n-sota-labels.json"),
    ),
    (
        "mixed-join-tree-labels.json",
        "mixed_join_label_style.lml",
        "mixed-join-tree.json",
        None,
    ),
    (
        "parent-separator-tree-labels.json",
        "parent_separator_label_style.lml",
        "parent-separator-tree.json",
        None,
    ),
    (
        "collection-tree-labels.json",
        "collection_label_style.lml",
        "collection-tree.json",
        None,
    ),
    (
        "modules-tree-labels.json",
        "modules/child.lml",
        "modules-tree.json",
        None,
    ),
    (
        "anchors-tree-labels.json",
        "anchors_label_style.lml",
        "anchors-tree.json",
        None,
    ),
];

fn vectors_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("vectors")
}

/// The expected map name's `(base, lang)` parts — the kit's
/// `_LABELS_NAME`: `^(?P<base>.+)-labels(?:-(?P<lang>[A-Za-z0-9]+))?$`.
fn labels_name_parts(stem: &str) -> Option<(String, Option<String>)> {
    if let Some(base) = stem.strip_suffix("-labels") {
        return (!base.is_empty()).then(|| (base.to_string(), None));
    }
    let index = stem.rfind("-labels-")?;
    let base = &stem[..index];
    let lang = &stem[index + "-labels-".len()..];
    let is_lang = !lang.is_empty() && lang.bytes().all(|byte| byte.is_ascii_alphanumeric());
    (!base.is_empty() && is_lang).then(|| (base.to_string(), Some(lang.to_string())))
}

/// The kit's `_heuristic_metadata`: `(profile, document, catalog)` for
/// an expected map not in the registered table.
fn heuristic_vectors(
    vectors: &Path,
    rel_parent: &Path,
    base: &str,
    lang: Option<&str>,
    expected: &Path,
) -> Result<VectorSet, String> {
    let first_existing = |candidates: Vec<PathBuf>| -> Option<PathBuf> {
        candidates.into_iter().find(|path| path.is_file())
    };
    let documents = vectors.join("documents");
    let documents_parent = documents.join(rel_parent);
    let doc_stem = base.strip_suffix("-tree").unwrap_or(base);
    let document = first_existing(vec![
        documents_parent.join(format!("{base}-tree.json")),
        documents_parent.join(format!("{base}.json")),
        documents.join(format!("{base}-tree.json")),
        documents.join(format!("{base}.json")),
    ])
    .ok_or_else(|| format!("cannot resolve a document for {base} (lang {lang:?})"))?;
    let labels = if let Some(lang) = lang {
        first_existing(vec![
            documents_parent.join(format!("labels-{lang}.json")),
            documents.join(format!("labels-{lang}.json")),
        ])
    } else {
        first_existing(vec![
            documents_parent.join(format!("{doc_stem}-labels.json")),
            documents.join(format!("{doc_stem}-labels.json")),
            documents_parent.join(format!("{base}-labels.json")),
            documents.join(format!("{base}-labels.json")),
        ])
    };
    let profile_stem = doc_stem.replace('-', "_");
    let profiles = vectors.join("profiles");
    let profiles_parent = profiles.join(rel_parent);
    let profile = first_existing(vec![
        profiles_parent.join(format!("{profile_stem}_label_style.lml")),
        profiles.join(format!("{profile_stem}_label_style.lml")),
        profiles_parent.join(format!("{profile_stem}.lml")),
        profiles.join(format!("{profile_stem}.lml")),
    ])
    .ok_or_else(|| format!("cannot resolve a profile for {base} (lang {lang:?})"))?;
    Ok(VectorSet {
        profile,
        document,
        expected: expected.to_path_buf(),
        labels,
    })
}

/// Resolves one expected labels map the way the conformance kit does:
/// the registered table first, the heuristic path rules otherwise.
fn resolve_vector(vectors: &Path, expected: &Path) -> Result<VectorSet, String> {
    let expected_root = vectors.join("expected");
    let rel = expected
        .strip_prefix(&expected_root)
        .map_err(|_| format!("{} is outside vectors/expected", expected.display()))?;
    let rel_posix = rel.to_string_lossy().replace('\\', "/");
    if let Some((_, profile, document, labels)) = REGISTERED
        .iter()
        .find(|(registered, ..)| *registered == rel_posix)
    {
        return Ok(VectorSet {
            profile: vectors.join("profiles").join(profile),
            document: vectors.join("documents").join(document),
            expected: expected.to_path_buf(),
            labels: labels.map(|name| vectors.join("documents").join(name)),
        });
    }
    let stem = expected
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| format!("{rel_posix}: not a UTF-8 file name"))?;
    let (base, lang) = labels_name_parts(stem)
        .ok_or_else(|| format!("cannot parse the expected map name {rel_posix}"))?;
    let rel_parent = rel.parent().unwrap_or_else(|| Path::new(""));
    heuristic_vectors(vectors, rel_parent, &base, lang.as_deref(), expected)
}

/// Every `*-labels*.json` file under `dir`, sorted.
fn collect_labels_maps(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        if path.is_dir() {
            collect_labels_maps(&path, out)?;
        } else if let Some(name) = path.file_name().and_then(|name| name.to_str()) {
            let stem = name.strip_suffix(".json").unwrap_or("");
            if labels_name_parts(stem).is_some() {
                out.push(path);
            }
        }
    }
    Ok(())
}

fn load_labels(path: &Path) -> HashMap<String, String> {
    let text = std::fs::read_to_string(path)
        .unwrap_or_else(|err| panic!("labels table {}: {err}", path.display()));
    serde_json::from_str(&text)
        .unwrap_or_else(|err| panic!("labels parse {}: {err}", path.display()))
}

fn assert_set(set: &VectorSet) {
    let profile_text = set
        .profile
        .to_str()
        .unwrap_or_else(|| panic!("non-UTF-8 profile path {}", set.profile.display()));
    let profile: Profile = kaleidl::load_profile(profile_text)
        .unwrap_or_else(|err| panic!("profile {}: {err}", set.profile.display()));
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(&set.document)
            .unwrap_or_else(|err| panic!("document {}: {err}", set.document.display())),
    )
    .unwrap_or_else(|err| panic!("document parse {}: {err}", set.document.display()));
    let expected_text = std::fs::read_to_string(&set.expected)
        .unwrap_or_else(|err| panic!("expected {}: {err}", set.expected.display()));
    let want: HashMap<String, ExpectedEntry> =
        serde_json::from_str(&expected_text).expect("expected parse");

    let tree = parse_element(&doc["root"]);
    let labels = set.labels.as_deref().map(load_labels).unwrap_or_default();
    let mut engine = Engine::new(profile, labels).expect("engine build");
    engine.label(&tree).expect("label run");

    let got: HashMap<&String, (&str, &str)> = engine
        .labels
        .iter()
        .map(|(id, label)| (id, (label.value.as_str(), label.reference.as_str())))
        .collect();
    let want: HashMap<&String, (&str, &str)> = want
        .iter()
        .map(|(id, entry)| (id, (entry.assignment.as_str(), entry.reference.as_str())))
        .collect();
    assert_eq!(got, want, "vector set {} differs", set.expected.display());
}

#[test]
fn every_expected_labels_map_matches_reference() {
    let vectors = vectors_dir();
    let expected_root = vectors.join("expected");
    let mut maps = Vec::new();
    collect_labels_maps(&expected_root, &mut maps).expect("walk vectors/expected");
    maps.sort();
    assert!(
        !maps.is_empty(),
        "no expected labels map under {}",
        expected_root.display()
    );
    let mut unresolved = Vec::new();
    for expected in &maps {
        let rel = expected
            .strip_prefix(&expected_root)
            .unwrap_or(expected)
            .display();
        match resolve_vector(&vectors, expected) {
            Ok(set) => {
                for (kind, path) in [
                    ("profile", Some(&set.profile)),
                    ("document", Some(&set.document)),
                    ("labels", set.labels.as_ref()),
                ] {
                    if let Some(path) = path {
                        assert!(
                            path.is_file(),
                            "{rel}: resolved {kind} {} does not exist",
                            path.display()
                        );
                    }
                }
                assert_set(&set);
            }
            Err(err) => unresolved.push(format!("{rel}: {err}")),
        }
    }
    assert!(
        unresolved.is_empty(),
        "expected maps the kit rules cannot resolve:\n{}",
        unresolved.join("\n")
    );
}

#[test]
fn iso_reference_rule() {
    let vectors = vectors_dir();
    let profile_text = vectors.join("profiles/iso_iec_label_style.yaml");
    let profile: Profile =
        serde_yaml::from_str(&std::fs::read_to_string(&profile_text).expect("profile vector"))
            .expect("profile parse");
    let doc: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(vectors.join("documents/golden-tree.json"))
            .expect("document vector"),
    )
    .expect("document parse");
    let tree = parse_element(&doc["root"]);
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(&tree).expect("label run");
    let labels: HashMap<String, Label> = engine.labels.clone();
    assert_eq!(labels["scope"].reference, "Clause 1");
    assert_eq!(labels["general"].reference, "1.1");
    assert_eq!(labels["annex_a_intro"].reference, "Clause A.1");
}
