//! Ruby-binding parity: the magnus surface over the core engine must
//! reproduce the testsuite's golden-tree label map exactly. The vectors
//! are the vendored testsuite snapshot at the workspace root
//! (`vectors/profiles/iso_iec_label_style.yaml`,
//! `vectors/documents/golden-tree.json`,
//! `vectors/expected/golden-tree-labels.json`).
//!
//! The harness initializes the Ruby VM through magnus's embedding
//! entry (`Ruby::init` — magnus 0.9's `Ruby::with`-style test entry;
//! the VM can only start once per process, so the assertions share one
//! test) and drives the extension crate's magnus-typed functions
//! directly.

use magnus::{
    prelude::*, r_hash::ForEach, try_convert::TryConvert, IntoValue, RArray, RHash, Ruby,
    Value,
};
use serde_json::Value as Json;

use kaleidl_ruby as ext;

fn vectors_dir() -> String {
    format!("{}/../../vectors", env!("CARGO_MANIFEST_DIR"))
}

fn read_vector(path: &str) -> Json {
    serde_json::from_str(
        &std::fs::read_to_string(format!("{}/{path}", vectors_dir())).expect("vector file"),
    )
    .expect("vector parse")
}

// Test-side JSON → Ruby so the vectors feed the binding exactly as a
// Ruby host would pass them.
fn json_to_ruby(ruby: &Ruby, value: &Json) -> Value {
    match value {
        Json::Null => ruby.qnil().as_value(),
        Json::Bool(b) => b.into_value_with(ruby),
        Json::Number(number) => number
            .as_i64()
            .map(|i| i.into_value_with(ruby))
            .or_else(|| number.as_f64().map(|f| f.into_value_with(ruby)))
            .expect("finite number"),
        Json::String(s) => s.as_str().into_value_with(ruby),
        Json::Array(items) => {
            let array = ruby.ary_new();
            for item in items {
                array.push(json_to_ruby(ruby, item)).expect("push");
            }
            array.as_value()
        }
        Json::Object(map) => {
            let hash = ruby.hash_new();
            for (key, item) in map {
                hash.aset(key.as_str(), json_to_ruby(ruby, item)).expect("aset");
            }
            hash.as_value()
        }
    }
}

fn opt_string(value: Option<Value>) -> Option<String> {
    let value = value?;
    if value.is_nil() {
        return None;
    }
    Some(String::try_convert(value).expect("string field"))
}

fn string_field(hash: RHash, key: &str) -> String {
    opt_string(hash.get(key)).expect("string field")
}

#[test]
fn ruby_parity() {
    Ruby::init(|ruby| {
        // load_profile over the vendored ISO/IEC style, Engine.label
        // over the golden tree: the returned map must equal the
        // expected label map exactly (assignment + reference), and the
        // new Label fields must be present with sane values.
        let profile = ext::load_profile(
            ruby,
            format!("{}/profiles/iso_iec_label_style.yaml", vectors_dir()),
        )
        .expect("load_profile");
        let tree = RHash::try_convert(json_to_ruby(
            ruby,
            &read_vector("documents/golden-tree.json")["root"],
        ))
        .expect("tree hash");
        let labels = ext::label(ruby, profile, tree, None).expect("label");

        let expected: serde_json::Map<String, Json> =
            match read_vector("expected/golden-tree-labels.json") {
                Json::Object(map) => map,
                other => panic!("expected vector is an object, got {other}"),
            };

        // The key sets match exactly: every element id the testsuite
        // expects is assigned, and no extra ids appear.
        let mut assigned = 0;
        labels
            .foreach(|id: String, entry: Value| -> Result<ForEach, magnus::Error> {
                assigned += 1;
                let entry = RHash::try_convert(entry).expect("label entry hash");
                let want = expected
                    .get(id.as_str())
                    .unwrap_or_else(|| panic!("no expected label for {id}"));
                assert_eq!(
                    string_field(entry, "value"),
                    want["assignment"].as_str().expect("assignment"),
                    "assignment for {id}"
                );
                assert_eq!(
                    string_field(entry, "reference"),
                    want["reference"].as_str().expect("reference"),
                    "reference for {id}"
                );
                Ok(ForEach::Continue)
            })
            .expect("labels foreach");
        assert_eq!(assigned, expected.len(), "the id sets must match exactly");

        // The full Label surface for a known element: the scope clause
        // is 1 — position 1, sequence value 1, hierarchical "1",
        // assigned by clause_labeller.
        let scope = RHash::try_convert(labels.get("scope").expect("scope labeled"))
            .expect("scope entry");
        assert_eq!(string_field(scope, "hierarchical"), "1");
        assert_eq!(string_field(scope, "sequence_value"), "1");
        let position: usize = TryConvert::try_convert(scope.get("position").expect("position"))
            .expect("position integer");
        assert_eq!(position, 1);
        assert_eq!(string_field(scope, "labeller_id"), "clause_labeller");

        // The dotted path chains through the parent labeller.
        let general = RHash::try_convert(labels.get("general").expect("general labeled"))
            .expect("general entry");
        assert_eq!(string_field(general, "hierarchical"), "1.1");
        let annex_a = RHash::try_convert(labels.get("annex_a").expect("annex labeled"))
            .expect("annex entry");
        assert_eq!(string_field(annex_a, "hierarchical"), "A");
        assert_eq!(string_field(annex_a, "reference"), "Annex A");

        // load_yaml and load_lml realize the same profile instance
        // data as load_profile.
        let yaml_source = std::fs::read_to_string(format!(
            "{}/profiles/iso_iec_label_style.yaml",
            vectors_dir()
        ))
        .expect("yaml source");
        let lml_source = std::fs::read_to_string(format!(
            "{}/profiles/iso_iec_label_style.lml",
            vectors_dir()
        ))
        .expect("lml source");
        let from_yaml = ext::load_yaml(ruby, yaml_source).expect("load_yaml");
        let from_lml = ext::load_lml(ruby, lml_source).expect("load_lml");
        for realization in [from_yaml, from_lml] {
            let instances: RArray = TryConvert::try_convert(
                realization.get("instances").expect("instances"),
            )
            .expect("instances array");
            assert_eq!(instances.len(), 92, "iso style instance count");
            let mut names = Vec::new();
            for index in 0..instances.len() {
                let instance: RHash =
                    instances.entry(index as isize).expect("instance entry");
                names.push(string_field(instance, "name"));
            }
            assert!(names.contains(&"ClauseLabeller".to_string()));
            assert!(names.contains(&"DocumentContext".to_string()));
        }

        // sequence_value: the builtin registry by name, a spec hash,
        // and base-sequence resolution through a lookup map.
        let roman = ext::sequence_value(
            ruby,
            "RomanUpperNumericSequence".into_value_with(ruby),
            4,
            None,
        )
        .expect("roman upper");
        assert_eq!(roman, "IV");

        let spec = ruby.hash_new();
        spec.aset("type", "NumericSequence")?;
        let properties = ruby.hash_new();
        properties.aset("initial_value", 10)?;
        properties.aset("increment", 5)?;
        properties.aset("format", "decimal")?;
        spec.aset("properties", properties)?;
        let stepped =
            ext::sequence_value(ruby, spec.as_value(), 2, None).expect("spec sequence");
        assert_eq!(stepped, "15");

        let base_lookup = ruby.hash_new();
        let base_spec = ruby.hash_new();
        base_spec.aset("type", "NumericSequence")?;
        let base_properties = ruby.hash_new();
        base_properties.aset("format", "alpha_upper")?;
        base_spec.aset("properties", base_properties)?;
        base_lookup.aset("Mn112AlphaBase", base_spec)?;
        let derived = ruby.hash_new();
        derived.aset("type", "NumericSequence")?;
        let derived_properties = ruby.hash_new();
        derived_properties.aset("format", "decimal")?;
        derived_properties.aset("base_sequence", "Mn112AlphaBase")?;
        derived.aset("properties", derived_properties)?;
        let resolved = ext::sequence_value(ruby, derived.as_value(), 3, Some(base_lookup))
            .expect("base-resolved sequence");
        assert_eq!(resolved, "C");

        // lookup_sequence: the builtin registry spec, nil when absent.
        let alpha = ext::lookup_sequence(ruby, "AlphaUpperNumericSequence".to_string())
            .expect("lookup_sequence ok")
            .expect("alpha upper is a MN 112 default");
        assert_eq!(string_field(alpha, "type"), "NumericSequence");
        assert!(
            ext::lookup_sequence(ruby, "NoSuchSequence".to_string())
                .expect("lookup_sequence ok")
                .is_none()
        );

        // version: the fleet scheme, engine 0.1 + runtime increment 1.
        assert_eq!(ext::version(), "0.1.1");

        Ok(())
    })
    .expect("ruby vm");
}
