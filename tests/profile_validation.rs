//! MN 112 "Validation": a conforming processor rejects a realization
//! with invalid syntax, YAML aliases/custom tags/repeated mapping keys,
//! a wrong schema or missing keys, duplicate instance names,
//! malformed `{ref:}` mappings, or references resolving to nothing.

use kaleidl::{load_lml, load_yaml, Error};

const HEADER: &str = "schema: mn112/1\ninstances:\n";

fn yaml(body: &str) -> Result<kaleidl::Profile, Error> {
    load_yaml(&format!("{HEADER}{body}"))
}

fn expect_parse(result: Result<kaleidl::Profile, Error>, name: &str) {
    match result {
        Err(Error::Parse(_)) => {}
        other => panic!("{name}: expected ParseError, got {other:?}"),
    }
}

#[test]
fn rejects_a_wrong_schema_and_missing_or_extra_keys() {
    expect_parse(
        load_yaml("schema: mn112/2\ninstances: []\n"),
        "wrong schema",
    );
    expect_parse(load_yaml("instances: []\n"), "missing schema");
    expect_parse(
        yaml("- name: A\n  type: LabelStyle\n  extra: 1\n  properties: {}\n"),
        "instance with unknown key",
    );
    expect_parse(
        yaml("- name: A\n  type: LabelStyle\n"),
        "instance missing properties",
    );
}

#[test]
fn rejects_an_unknown_model_and_duplicate_instance_names() {
    expect_parse(
        yaml("- name: A\n  type: NotAModel\n  properties: {}\n"),
        "unknown model",
    );
    expect_parse(
        yaml(
            "- name: A\n  type: LabelStyle\n  properties: {}\n\
             - name: A\n  type: LabelContext\n  properties: {}\n",
        ),
        "duplicate names",
    );
}

#[test]
fn rejects_malformed_and_unresolved_references() {
    expect_parse(
        yaml("- name: A\n  type: LabelStyle\n  properties: {x: {ref: B, extra: 1}}\n"),
        "ref extra key",
    );
    expect_parse(
        yaml("- name: A\n  type: LabelStyle\n  properties: {x: {ref: 3}}\n"),
        "ref non-string",
    );
    match yaml("- name: A\n  type: LabelStyle\n  properties: {labellers: [{ref: Nowhere}]}\n") {
        Err(Error::Resolution(_)) => {}
        other => panic!("unresolved ref: expected ResolutionError, got {other:?}"),
    }
    let profile = yaml(
        "- name: A\n  type: Labeller\n  properties: {sequence: {ref: DecimalNumericSequence}}\n\
         - name: S\n  type: LabelStyle\n  properties: {}\n",
    )
    .expect("a built-in sequence reference resolves");
    assert_eq!(
        profile.labeller("A").unwrap().prop_str("sequence"),
        None,
        "the reference is a mapping, not a plain string"
    );
    assert_eq!(
        profile.labeller("A").unwrap().ref_("sequence"),
        "DecimalNumericSequence"
    );
}

#[test]
fn rejects_yaml_aliases_custom_tags_and_repeated_keys() {
    let alias = format!(
        "{HEADER}- name: A\n  type: LabelStyle\n  properties: &a {{}}\n\
         - name: B\n  type: LabelContext\n  properties: *a\n"
    );
    expect_parse(load_yaml(&alias), "alias");
    let anchor_only = "schema: mn112/1\ninstances:\n\
        - name: A\n  type: LabelStyle\n  properties: &a {}\n";
    load_yaml(anchor_only).expect("an anchor without an alias is not a rejection");
    expect_parse(
        yaml("- name: A\n  type: LabelStyle\n  properties: {x: !foo bar}\n"),
        "custom tag",
    );
    expect_parse(
        load_yaml(&format!(
            "{HEADER}- name: A\n  type: LabelStyle\n  properties: {{}}\n  properties: {{}}\n"
        )),
        "repeated mapping key",
    );
}

#[test]
fn an_alias_like_text_inside_quotes_or_scalars_is_not_rejected() {
    let profile = yaml(
        "- name: A\n  type: LabelStyle\n  properties:\n    definition: \"see *foo and # bar\"\n",
    )
    .expect("quoted asterisks are plain text");
    assert_eq!(profile.instances.len(), 1);
}

#[test]
fn rejects_invalid_yaml_syntax_with_a_parse_error() {
    match load_yaml("schema: mn112/1\ninstances: [unclosed\n") {
        Err(Error::Parse(err)) => {
            let message = err.to_string();
            assert!(
                message.contains("YAML profile parse failed"),
                "the parse failure carries the loader context: {message}"
            );
        }
        other => panic!("invalid YAML syntax: expected ParseError, got {other:?}"),
    }
}

#[test]
fn lml_enforces_the_same_validation_rules() {
    let duplicate = "instance S < LabelStyle { name = \"S\" }\n\
                     instance S < LabelStyle { name = \"T\" }\n";
    match load_lml(duplicate) {
        Err(err) => match Error::from(err) {
            Error::Parse(_) => {}
            other => panic!("LML duplicate: expected ParseError, got {other:?}"),
        },
        Ok(_) => panic!("LML duplicate instance names must be rejected"),
    }
    let unknown = "instance X < NotAKnownModel { name = \"X\" }\n";
    match load_lml(unknown) {
        Err(err) => match Error::from(err) {
            Error::Parse(_) => {}
            other => panic!("LML unknown type: expected ParseError, got {other:?}"),
        },
        Ok(_) => panic!("LML unknown model must be rejected"),
    }
    let unresolved = "instance S < LabelStyle { name = \"S\" }\n\
                      instance L < Labeller { id = \"l\" context = MissingContext type = \"clause\" }\n";
    match load_lml(unresolved) {
        Err(err) => match Error::from(err) {
            Error::Resolution(_) => {}
            other => panic!("LML unresolved ref: expected ResolutionError, got {other:?}"),
        },
        Ok(_) => panic!("LML unresolved reference must be rejected"),
    }
    let valid = "instance S < LabelStyle { name = \"S\" }\n\
                 instance L < Labeller { id = \"l\" sequence = ref:(DecimalNumericSequence) }\n";
    load_lml(valid).expect("a built-in sequence reference resolves in LML");
}
