//! LML serialization: `profile_to_lml` writes a loaded profile back to
//! the canonical LML realization, and the output parses back to the same
//! instance data — from either realization, for every vector profile.
//! Mirrors kaleidl-ts test/lml-writer.test.ts and pure-Ruby
//! spec/lml/writer_spec.rb.

use kaleidl::{load_lml, load_profile, profile_to_lml, write_instance, Error, Instance, Profile};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::PathBuf;

fn profiles_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("vectors/profiles")
}

fn profile_path(name: &str) -> String {
    profiles_dir().join(name).to_string_lossy().into_owned()
}

fn records(profile: &Profile) -> BTreeMap<String, Instance> {
    profile
        .instances
        .iter()
        .map(|instance| (instance.name.clone(), instance.clone()))
        .collect()
}

fn yaml_profiles() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(profiles_dir())
        .expect("vectors/profiles")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.ends_with(".yaml"))
        .collect();
    names.sort();
    names
}

#[test]
fn profile_to_lml_emits_canonical_headers_references_and_inline_blocks() {
    let gb = load_profile(&profile_path("gb_2020_label_style.yaml")).expect("gb profile");
    let text = profile_to_lml(&gb).expect("gb serializes");
    assert!(text.starts_with("instance GB2020LabelStyle < LabelStyle {"));
    assert!(text.contains("sequence = ref:(DecimalNumericSequence)"));

    let iso = load_profile(&profile_path("iso_iec_label_style.yaml")).expect("iso profile");
    let iso_text = profile_to_lml(&iso).expect("iso serializes");
    assert!(iso_text.contains("condition = { type = \"element_count_gt\" threshold = 1 }"));
    assert!(iso_text
        .contains("template = [ref:(NoteSingleLabelTemplate), ref:(NoteMultipleLabelTemplate)]"));
    assert!(iso_text.contains("definition {\n"));
}

#[test]
fn profile_to_lml_round_trips_every_yaml_vector_profile() {
    for name in yaml_profiles() {
        let base = name.trim_end_matches(".yaml");
        let profile = load_profile(&profile_path(&name)).expect("yaml profile loads");
        let lml = profile_to_lml(&profile).expect("yaml profile serializes");
        let reparsed = load_lml(&lml).expect("serialized LML reparses");
        assert_eq!(
            records(&reparsed),
            records(&profile),
            "{base}: YAML -> LML -> Profile keeps the instance data"
        );
        assert_eq!(
            profile_to_lml(&reparsed).expect("reparsed serializes"),
            lml,
            "{base}: serialization is deterministic"
        );
    }
}

#[test]
fn profile_to_lml_round_trips_every_lml_vector_profile() {
    for name in yaml_profiles() {
        let base = name.trim_end_matches(".yaml");
        let profile = load_lml_file_for(&format!("{base}.lml"));
        let lml = profile_to_lml(&profile).expect("lml profile serializes");
        let reparsed = load_lml(&lml).expect("serialized LML reparses");
        assert_eq!(
            records(&reparsed),
            records(&profile),
            "{base}: LML -> Profile -> LML keeps the instance data"
        );
    }
}

fn load_lml_file_for(name: &str) -> Profile {
    let source = std::fs::read_to_string(profiles_dir().join(name)).expect("lml fixture");
    load_lml(&source).expect("lml profile loads")
}

#[test]
fn write_instance_formats_refs_arrays_blocks_and_prose() {
    let instance = Instance {
        name: "Labeller".to_string(),
        instance_type: "Labeller".to_string(),
        properties: json!({
            "sequence": {"ref": "DecimalNumericSequence"},
            "template": [{"ref": "A"}, {"ref": "B"}],
            "condition": {"type": "element_count_gt", "threshold": 1},
            "quoted": "say \"hi\"\nnext",
            "definition": "line one\nline two",
            "count": 3,
        }),
    };
    let text = write_instance(&instance).expect("instance serializes");
    assert_eq!(
        text,
        "instance Labeller < Labeller {\n  \
sequence = ref:(DecimalNumericSequence)\n  \
template = [ref:(A), ref:(B)]\n  \
condition = { type = \"element_count_gt\" threshold = 1 }\n  \
quoted = \"say \\\"hi\\\"\\nnext\"\n  \
definition {\nline one\nline two\n  }\n  \
count = 3\n}"
    );
}

#[test]
fn profile_to_lml_of_an_empty_profile_is_a_single_newline() {
    let profile = Profile {
        instances: Vec::new(),
    };
    assert_eq!(profile_to_lml(&profile).unwrap(), "\n");
}

#[test]
fn unserializable_values_are_refused() {
    let float = Instance {
        name: "S".to_string(),
        instance_type: "NumericSequence".to_string(),
        properties: json!({ "ratio": 1.5 }),
    };
    assert!(matches!(write_instance(&float), Err(Error::Other(_))));

    let flag = Instance {
        name: "S".to_string(),
        instance_type: "LabelStyle".to_string(),
        properties: json!({ "enabled": true }),
    };
    assert!(matches!(write_instance(&flag), Err(Error::Other(_))));

    let null = Instance {
        name: "S".to_string(),
        instance_type: "LabelStyle".to_string(),
        properties: json!({ "empty": null }),
    };
    assert!(matches!(write_instance(&null), Err(Error::Other(_))));
}
