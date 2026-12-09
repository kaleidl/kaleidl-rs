//! Python-binding parity: the PyO3 module over the core engine must
//! reproduce the testsuite's golden-tree label map exactly. The vectors
//! are the vendored testsuite snapshot at the workspace root
//! (`vectors/profiles/iso_iec_label_style.yaml`,
//! `vectors/documents/golden-tree.json`,
//! `vectors/expected/golden-tree-labels.json`).
//!
//! The harness attaches to the Python interpreter through pyo3's
//! embedding entry (`Python::attach` — the successor of
//! `Python::with_gil`; the GIL can only be taken once per process, so
//! the assertions share one test) and drives the module's pyfunction
//! surface directly, feeding the tree through CPython's own `json`
//! module exactly as a Python host would.

use pyo3::prelude::*;
use pyo3::types::PyDict;
use serde_json::Value as Json;

use kaleidl_python::load_lml;
use kaleidl_python::load_profile;
use kaleidl_python::load_yaml;
use kaleidl_python::label;
use kaleidl_python::lookup_sequence;
use kaleidl_python::sequence_value;
use kaleidl_python::version;

fn vectors_dir() -> String {
    format!("{}/../../vectors", env!("CARGO_MANIFEST_DIR"))
}

fn read_vector(path: &str) -> Json {
    serde_json::from_str(
        &std::fs::read_to_string(format!("{}/{path}", vectors_dir())).expect("vector file"),
    )
    .expect("vector parse")
}

fn opt_string(entry: &Bound<'_, PyDict>, key: &str) -> Option<String> {
    match entry.get_item(key).expect("field read") {
        Some(value) if !value.is_none() => Some(value.extract().expect("string field")),
        _ => None,
    }
}

fn string_field(entry: &Bound<'_, PyDict>, key: &str) -> String {
    opt_string(entry, key).expect("string field")
}

#[test]
fn py_parity() {
    Python::attach(|py| {
        // load_profile over the vendored ISO/IEC style, label() over
        // the golden tree: the returned map must equal the expected
        // label map exactly (assignment + reference), and the new
        // Label fields must be present with sane values.
        let profile = load_profile(
            py,
            format!("{}/profiles/iso_iec_label_style.yaml", vectors_dir()),
        )
        .expect("load_profile");
        let json = py.import("json").expect("json module");
        let tree = json
            .call_method1(
                "loads",
                (read_vector("documents/golden-tree.json")["root"].to_string(),),
            )
            .expect("tree parse");
        let labels = label(py, &profile, &tree, None).expect("label");

        let expected: serde_json::Map<String, Json> =
            match read_vector("expected/golden-tree-labels.json") {
                Json::Object(map) => map,
                other => panic!("expected vector is an object, got {other}"),
            };

        // The key sets match exactly: every element id the testsuite
        // expects is assigned, and no extra ids appear.
        let mut assigned = 0;
        for (id, entry) in labels.iter() {
            assigned += 1;
            let id: String = id.extract().expect("element id");
            let entry: Bound<'_, PyDict> = entry
                .cast_into()
                .unwrap_or_else(|_| panic!("label entry for {id} is not a dict"));
            let want = expected
                .get(id.as_str())
                .unwrap_or_else(|| panic!("no expected label for {id}"));
            assert_eq!(
                string_field(&entry, "value"),
                want["assignment"].as_str().expect("assignment"),
                "assignment for {id}"
            );
            assert_eq!(
                string_field(&entry, "reference"),
                want["reference"].as_str().expect("reference"),
                "reference for {id}"
            );
        }
        assert_eq!(assigned, expected.len(), "the id sets must match exactly");

        // The full Label surface for a known element: the scope clause
        // is 1 — position 1, sequence value 1, hierarchical "1",
        // assigned by clause_labeller.
        let scope: Bound<'_, PyDict> = labels
            .get_item("scope")
            .expect("scope lookup")
            .expect("scope labeled")
            .cast_into()
            .expect("scope entry");
        assert_eq!(string_field(&scope, "hierarchical"), "1");
        assert_eq!(string_field(&scope, "sequence_value"), "1");
        let position: usize = scope
            .get_item("position")
            .expect("position read")
            .expect("position")
            .extract()
            .expect("position integer");
        assert_eq!(position, 1);
        assert_eq!(string_field(&scope, "labeller_id"), "clause_labeller");

        // The dotted path chains through the parent labeller.
        let general: Bound<'_, PyDict> = labels
            .get_item("general")
            .expect("general lookup")
            .expect("general labeled")
            .cast_into()
            .expect("general entry");
        assert_eq!(string_field(&general, "hierarchical"), "1.1");
        let annex_a: Bound<'_, PyDict> = labels
            .get_item("annex_a")
            .expect("annex lookup")
            .expect("annex labeled")
            .cast_into()
            .expect("annex entry");
        assert_eq!(string_field(&annex_a, "hierarchical"), "A");
        assert_eq!(string_field(&annex_a, "reference"), "Annex A");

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
        let from_yaml = load_yaml(py, yaml_source).expect("load_yaml");
        let from_lml = load_lml(py, lml_source).expect("load_lml");
        for realization in [&from_yaml, &from_lml] {
            let instances: Vec<Bound<'_, PyDict>> = realization
                .get_item("instances")
                .expect("instances read")
                .expect("instances")
                .extract()
                .expect("instances list");
            assert_eq!(instances.len(), 92, "iso style instance count");
            let names: Vec<String> = instances
                .iter()
                .map(|instance| string_field(instance, "name"))
                .collect();
            assert!(names.contains(&"ClauseLabeller".to_string()));
            assert!(names.contains(&"DocumentContext".to_string()));
        }

        // sequence_value: the builtin registry by name, a spec dict,
        // and base-sequence resolution through a lookup dict.
        let roman_name = "RomanUpperNumericSequence".into_pyobject(py).unwrap();
        let roman = sequence_value(roman_name.as_any(), 4, None).expect("roman");
        assert_eq!(roman, "IV");

        let spec = PyDict::new(py);
        spec.set_item("type", "NumericSequence").unwrap();
        let properties = PyDict::new(py);
        properties.set_item("initial_value", 10).unwrap();
        properties.set_item("increment", 5).unwrap();
        properties.set_item("format", "decimal").unwrap();
        spec.set_item("properties", properties).unwrap();
        let stepped = sequence_value(&spec, 2, None).expect("spec sequence");
        assert_eq!(stepped, "15");

        let base_lookup = PyDict::new(py);
        let base_spec = PyDict::new(py);
        base_spec.set_item("type", "NumericSequence").unwrap();
        let base_properties = PyDict::new(py);
        base_properties.set_item("format", "alpha_upper").unwrap();
        base_spec.set_item("properties", base_properties).unwrap();
        base_lookup.set_item("Mn112AlphaBase", base_spec).unwrap();
        let derived = PyDict::new(py);
        derived.set_item("type", "NumericSequence").unwrap();
        let derived_properties = PyDict::new(py);
        derived_properties.set_item("format", "decimal").unwrap();
        derived_properties.set_item("base_sequence", "Mn112AlphaBase").unwrap();
        derived.set_item("properties", derived_properties).unwrap();
        let resolved = sequence_value(&derived, 3, Some(&base_lookup))
            .expect("base-resolved sequence");
        assert_eq!(resolved, "C");

        // lookup_sequence: the builtin registry spec, None when absent.
        let alpha = lookup_sequence(py, "AlphaUpperNumericSequence".to_string())
            .expect("lookup_sequence ok")
            .expect("alpha upper is a MN 112 default");
        assert_eq!(string_field(&alpha, "type"), "NumericSequence");
        assert!(
            lookup_sequence(py, "NoSuchSequence".to_string())
                .expect("lookup_sequence ok")
                .is_none()
        );

        // version: the fleet scheme, engine 0.1 + runtime increment 1.
        assert_eq!(version(), "0.1.1");
    });
}
