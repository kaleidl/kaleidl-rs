//! Realization equivalence check: loads an LML and a YAML realization
//! of the same profile and deep-compares the derived instance data —
//! the Rust port of the testsuite's `tools/check_realization.rb` (the
//! method the reference gem's spec/yaml_realization_spec.rb uses).
//!
//! Usage: check_realization <profile.lml> <profile.yaml>
//!
//! The derived instance data is the style record plus one record per
//! typed instance (labellers, contexts, templates, sequences), keyed
//! `labeller:<name>` etc. and sorted by name — the shape of the Ruby
//! tool's `instance_data` hash. Records project the raw realization
//! data the way the gem models do (single-ref collections and model
//! defaults normalize — see [`normalize_properties`]), so equivalent
//! realizations compare equal while any semantic difference fails.
//! EQUIVALENT to stderr with exit 0 on match; the differing keys
//! (truncated to 300 characters) and NOT EQUIVALENT to stderr with
//! exit 1 otherwise.

use std::collections::{BTreeMap, BTreeSet};

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

/// The model-attribute defaults the gem declares (`default:` on the
/// hsh-mapped attributes: LabelTemplate#direction,
/// NumericSequence#char_direction/initial_value/increment,
/// CharacterSequence#char_direction/direction). lutaml-model applies a
/// default to an attribute left unset, so a realization that omits the
/// key and one that spells the default out derive the SAME instance;
/// the projection drops default-equal properties to make that visible
/// to the comparison (a real change ltr -> rtl survives — it is not a
/// default).
fn model_defaults() -> [(&'static str, serde_json::Value); 4] {
    [
        ("direction", serde_json::json!("ltr")),
        ("char_direction", serde_json::json!("ltr")),
        ("initial_value", serde_json::json!(1)),
        ("increment", serde_json::json!(1)),
    ]
}

/// The projection of one realization's raw property table onto the
/// derived instance data the gem models produce:
///
/// - a collection-typed reference property (`template`,
///   `global_template`, ...) written as a bare `{ref:}` object is the
///   one-element collection the loader hydrates (`collection: true`),
///   so it normalizes to a singleton array;
/// - a property equal to its model default is dropped (unset carries
///   the default).
fn normalize_properties(properties: &serde_json::Value) -> serde_json::Value {
    let Some(map) = properties.as_object() else {
        return properties.clone();
    };
    let mut out = serde_json::Map::new();
    for (key, value) in map {
        let value = match value {
            serde_json::Value::Object(object) if object.contains_key("ref") => {
                serde_json::Value::Array(vec![value.clone()])
            }
            value => value.clone(),
        };
        if model_defaults()
            .iter()
            .any(|(name, default)| name == key && *default == value)
        {
            continue;
        }
        out.insert(key.clone(), value);
    }
    serde_json::Value::Object(out)
}

/// The instance record the comparison keys on: the name, the type and
/// the normalized property table — the projection of the gem model's
/// `to_hash` onto the raw realization data.
fn record(instance: &kaleidl::Instance) -> serde_json::Value {
    serde_json::json!({
        "name": instance.name,
        "type": instance.instance_type,
        "properties": normalize_properties(&instance.properties),
    })
}

/// The derived instance data (the Ruby tool's `instance_data`): the
/// style plus every typed instance, keyed and sorted by name.
fn instance_data(profile: &kaleidl::Profile) -> BTreeMap<String, serde_json::Value> {
    let mut data = BTreeMap::new();
    if let Some(style) = profile
        .instances
        .iter()
        .find(|instance| instance.instance_type == "LabelStyle")
    {
        data.insert("style".to_string(), record(style));
    }
    let mut names = profile.labeller_names();
    names.sort_unstable();
    for name in names {
        if let Some(instance) = profile.labeller(name) {
            data.insert(format!("labeller:{name}"), record(instance));
        }
    }
    let mut names = profile.context_names();
    names.sort_unstable();
    for name in names {
        if let Some(instance) = profile.context(name) {
            data.insert(format!("context:{name}"), record(instance));
        }
    }
    let mut names = profile.template_names();
    names.sort_unstable();
    for name in names {
        if let Some(instance) = profile.template(name) {
            data.insert(format!("template:{name}"), record(instance));
        }
    }
    let mut names = profile.sequence_names();
    names.sort_unstable();
    for name in names {
        if let Some(instance) = profile.sequence(name) {
            data.insert(format!("sequence:{name}"), record(instance));
        }
    }
    data
}

/// The Ruby tool's `inspect[0, 300]`: the diagnostic form, sliced to
/// 300 characters (by character, not byte).
fn truncated(value: Option<&serde_json::Value>) -> String {
    let text = value
        .map(serde_json::to_string)
        .unwrap_or_else(|| Ok("nil".to_string()))
        .unwrap_or_else(|_| "?".to_string());
    text.chars().take(300).collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        fail("Usage: check_realization <profile.lml> <profile.yaml>");
    }
    let lml = kaleidl::load_profile(&args[0])
        .unwrap_or_else(|err| fail(&format!("profile load failed ({}): {err}", args[0])));
    let yaml = kaleidl::load_profile(&args[1])
        .unwrap_or_else(|err| fail(&format!("profile load failed ({}): {err}", args[1])));

    let lml_data = instance_data(&lml);
    let yaml_data = instance_data(&yaml);

    if yaml_data == lml_data {
        eprintln!("EQUIVALENT ({} instances)", lml_data.len());
        return;
    }

    let keys: BTreeSet<&String> = lml_data.keys().chain(yaml_data.keys()).collect();
    for key in keys {
        let (lml_value, yaml_value) = (lml_data.get(key), yaml_data.get(key));
        if lml_value != yaml_value {
            eprintln!("DIFFERS: {key}");
            eprintln!("  lml:  {}", truncated(lml_value));
            eprintln!("  yaml: {}", truncated(yaml_value));
        }
    }
    eprintln!("NOT EQUIVALENT");
    std::process::exit(1);
}
