//! CRLF handling: a CRLF (or CR-only) profile must parse identically
//! to its LF twin — the LML path normalizes line endings once at the
//! input so no `\r` reaches any mapped value, and the YAML path is
//! verified to behave the same (serde_yaml's CRLF handling, proved
//! rather than assumed). Raised by the kaleidl-ruby windows leg
//! (kaleidl/kaleidl-ruby#8): the native `load_profile` leaked `\r`
//! into `definition` values on CRLF `.lml` input.

use kaleidl::{load_lml, load_yaml, Element, Engine};
use std::collections::HashMap;

fn lf_source() -> String {
    r#"
LabelContext "Doc" {
  name = "document"
}
Labeller "ClauseLabeller" {
  id = "clause_labeller"
  sequence = ref:(DecimalNumericSequence)
  context = ref:(Doc)
  type = "clause"
  template = ref:(T)
  definition "one line"
  count = 3
}
LabelTemplate "T" {
  pattern = "%n"
}
"#
    .to_string()
}

fn crlf_source() -> String {
    lf_source().replace('\n', "\r\n")
}

fn cr_source() -> String {
    lf_source().replace('\n', "\r")
}

fn label_document(profile: kaleidl::Profile) -> HashMap<String, (String, String)> {
    let tree = Element {
        etype: "clause".to_string(),
        id: "c1".to_string(),
        context: Some("Doc".to_string()),
        definition: Some("the clause".to_string()),
        number: None,
        target: None,
        children: Vec::new(),
    };
    let mut engine = Engine::new(profile, HashMap::new()).expect("engine build");
    engine.label(&tree).expect("label run");
    engine
        .labels
        .iter()
        .map(|(id, label)| (id.clone(), (label.value.clone(), label.reference.clone())))
        .collect()
}

#[test]
fn a_crlf_profile_parses_identically_to_its_lf_twin() {
    let lf = load_lml(&lf_source()).expect("the LF profile must load");
    let crlf = load_lml(&crlf_source()).expect("the CRLF profile must load");
    assert_eq!(crlf.instances, lf.instances);
}

#[test]
fn a_cr_only_profile_parses_identically_to_its_lf_twin() {
    let lf = load_lml(&lf_source()).expect("the LF profile must load");
    let cr = load_lml(&cr_source()).expect("the CR profile must load");
    assert_eq!(cr.instances, lf.instances);
}

#[test]
fn a_crlf_profile_yields_definition_values_without_carriage_returns() {
    let crlf = load_lml(&crlf_source()).expect("the CRLF profile must load");
    let labeller = crlf
        .instances
        .iter()
        .find(|i| i.name == "ClauseLabeller")
        .expect("labeller present");
    let definition = labeller.prop_str("definition").expect("definition present");
    assert!(
        !definition.contains('\r'),
        "definition leaked a CR: {definition:?}"
    );
    assert_eq!(definition, "one line");
}

#[test]
fn a_crlf_profile_labels_identically_to_its_lf_twin() {
    let lf = label_document(load_lml(&lf_source()).expect("the LF profile must load"));
    let crlf = label_document(load_lml(&crlf_source()).expect("the CRLF profile must load"));
    assert_eq!(crlf, lf);
}

#[test]
fn the_yaml_path_parses_a_crlf_profile_identically_to_its_lf_twin() {
    let yaml_lf = "\
schema: mn112/1
instances:
- name: Doc
  type: LabelContext
  properties:
    name: document
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    definition: one line
";
    let lf = load_yaml(yaml_lf).expect("the LF YAML profile must load");
    let crlf = load_yaml(&yaml_lf.replace('\n', "\r\n")).expect("the CRLF YAML profile must load");
    assert_eq!(crlf.instances, lf.instances);
    assert!(!crlf.instances[1]
        .prop_str("definition")
        .expect("definition present")
        .contains('\r'));
}
