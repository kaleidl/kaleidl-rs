//! Profile lint (kaleidl/kaleidl-rs#101): every vector profile carries no
//! `error` finding, and each check fires on the shape it is about.

use kaleidl::{lint, load_profile, Finding};

fn vectors() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

fn profile_paths() -> Vec<String> {
    let mut paths: Vec<String> = std::fs::read_dir(format!("{}/profiles", vectors()))
        .expect("profiles dir")
        .map(|entry| entry.expect("entry").path().to_string_lossy().to_string())
        .filter(|path| path.ends_with(".lml") || path.ends_with(".yaml"))
        .collect();
    paths.sort();
    paths
}

fn codes_for<'a>(findings: &'a [Finding], instance: &str) -> Vec<&'a str> {
    findings
        .iter()
        .filter(|finding| finding.instance.as_deref() == Some(instance))
        .map(|finding| finding.code.as_str())
        .collect()
}

#[test]
fn every_vector_profile_lints_without_an_error() {
    for path in profile_paths() {
        let profile = load_profile(&path).unwrap_or_else(|err| panic!("{path}: {err}"));
        let errors: Vec<Finding> = lint(&profile)
            .into_iter()
            .filter(|finding| finding.severity == "error")
            .collect();
        assert!(errors.is_empty(), "{}: {errors:#?}", path);
    }
}

#[test]
fn the_iso_iec_profile_has_no_dead_instances() {
    let profile =
        load_profile(&format!("{}/profiles/iso_iec_label_style.yaml", vectors())).expect("profile");
    let dead: Vec<Finding> = lint(&profile)
        .into_iter()
        .filter(|finding| finding.code == "unreachable_instance")
        .collect();
    assert!(dead.is_empty(), "{dead:#?}");
}

const SMELLY: &str = r#"
schema: mn112/1
instances:
- name: Style
  type: LabelStyle
  properties:
    name: "Lint style"
    contexts: [ref: DocContext]
    labellers: ["id:clause_labeller"]
- name: DocContext
  type: LabelContext
  properties: { name: doc }
- name: EmptyContext
  type: LabelContext
  properties: { name: empty }
- name: clause_labeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
- name: other_labeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: subclause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
- name: dead_labeller
  type: Labeller
  properties: { id: dead, context: {ref: DocContext}, type: figure }
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: DecimalNumericSequence
  type: NumericSequence
  properties: { format: decimal }
"#;

#[test]
fn each_check_names_its_instance_and_the_errors_sort_first() {
    let profile = kaleidl::load_yaml(SMELLY).expect("profile");
    let findings = lint(&profile);
    assert_eq!(findings[0].severity, "error");
    assert_eq!(
        codes_for(&findings, "dead_labeller"),
        ["labeller_without_template", "unreachable_instance"]
    );
    assert_eq!(
        codes_for(&findings, "EmptyContext"),
        ["context_without_labeller", "unreachable_instance"]
    );
    // The style's `id:clause_labeller` reaches the first labeller with
    // that id; the duplicate is both ambiguous and unreachable.
    assert_eq!(
        codes_for(&findings, "other_labeller"),
        ["duplicate_labeller_id", "unreachable_instance"]
    );
    assert_eq!(
        codes_for(&findings, "DecimalNumericSequence"),
        ["sequence_shadows_builtin"]
    );
    assert!(codes_for(&findings, "clause_labeller").is_empty());
    assert!(codes_for(&findings, "ClauseTemplate").is_empty());
    let duplicate = findings
        .iter()
        .find(|finding| finding.code == "duplicate_labeller_id")
        .expect("duplicate finding");
    assert!(duplicate.message.contains("\"clause_labeller\""));
}

#[test]
fn a_profile_without_a_style_reports_nothing_as_dead() {
    let profile = kaleidl::load_yaml(
        r#"
schema: mn112/1
instances:
- name: DocContext
  type: LabelContext
  properties: { name: doc }
"#,
    )
    .expect("profile");
    let findings = lint(&profile);
    assert!(
        findings
            .iter()
            .all(|finding| finding.code != "unreachable_instance"),
        "{findings:#?}"
    );
}

#[test]
fn profile_lint_is_the_module_function() {
    let profile = kaleidl::load_yaml(SMELLY).expect("profile");
    assert_eq!(profile.lint(), lint(&profile));
}
