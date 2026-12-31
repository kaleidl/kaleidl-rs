//! The convention and Metanorma flavor profile catalogues
//! (kaleidl/kaleidl-rs#155): `conventions()` / `convention(id)` and
//! `flavors()` / `flavor(id)` over the embedded `conventions.json`
//! (`kaleidl-conventions/1`) and `flavors.json` (`kaleidl-flavors/1`),
//! with the CLI's `profile list` / `init` reading the same accessors.

use kaleidl::{
    convention, conventions, flavor, flavors, load_lml, load_yaml, parse_conventions,
    parse_flavors, CONVENTIONS_JSON, CONVENTIONS_SCHEMA, FLAVORS_JSON, FLAVORS_SCHEMA,
};

const CONVENTION_IDS: [&str; 7] = [
    "ietf-rfc",
    "ieee-sa",
    "legal",
    "patents",
    "academic",
    "book",
    "markdown-docs",
];

#[test]
fn conventions_are_returned_in_catalogue_order_with_their_sources() {
    let catalogue = conventions();
    let ids: Vec<&str> = catalogue.iter().map(|entry| entry.id.as_str()).collect();
    assert_eq!(ids, CONVENTION_IDS);
    for entry in &catalogue {
        assert!(!entry.title.is_empty(), "{}", entry.id);
        assert!(!entry.description.is_empty(), "{}", entry.id);
        assert!(!entry.lml.is_empty(), "{}", entry.id);
        assert!(!entry.yaml.is_empty(), "{}", entry.id);
    }
    let ietf = convention("ietf-rfc").expect("ietf-rfc is in the catalogue");
    assert_eq!(ietf, catalogue[0]);
    assert!(load_lml(&ietf.lml).is_ok());
    assert!(load_yaml(&ietf.yaml).is_ok());
    assert!(convention("no-such-convention").is_none());
}

#[test]
fn flavors_are_returned_in_stable_id_order_with_their_sources() {
    let catalogue = flavors();
    assert_eq!(catalogue.len(), 36);
    assert!(catalogue.windows(2).all(|pair| pair[0].id <= pair[1].id));
    assert_eq!(catalogue.first().unwrap().id.as_str(), "bipm");
    assert_eq!(catalogue.last().unwrap().id.as_str(), "wmo");
    for entry in &catalogue {
        assert!(!entry.title.is_empty(), "{}", entry.id);
        assert!(!entry.description.is_empty(), "{}", entry.id);
        assert!(!entry.lml.is_empty(), "{}", entry.id);
        assert!(!entry.yaml.is_empty(), "{}", entry.id);
    }
    let iso = flavor("iso").expect("iso is in the catalogue");
    assert_eq!(
        iso,
        catalogue
            .iter()
            .find(|entry| entry.id == "iso")
            .unwrap()
            .clone()
    );
    assert!(load_lml(&iso.lml).is_ok());
    assert!(load_yaml(&iso.yaml).is_ok());
    assert!(flavor("no-such-flavor").is_none());
}

#[test]
fn the_embedded_catalogues_declare_the_expected_schema_tags() {
    let conventions_json: serde_json::Value = serde_json::from_str(CONVENTIONS_JSON).unwrap();
    assert_eq!(conventions_json["schema"], CONVENTIONS_SCHEMA);
    assert_eq!(CONVENTIONS_SCHEMA, "kaleidl-conventions/1");
    let flavors_json: serde_json::Value = serde_json::from_str(FLAVORS_JSON).unwrap();
    assert_eq!(flavors_json["schema"], FLAVORS_SCHEMA);
    assert_eq!(FLAVORS_SCHEMA, "kaleidl-flavors/1");
    assert_eq!(
        parse_conventions(CONVENTIONS_JSON).unwrap().len(),
        CONVENTION_IDS.len()
    );
    assert_eq!(parse_flavors(FLAVORS_JSON).unwrap().len(), 36);
}

#[test]
fn a_foreign_schema_tag_is_refused() {
    let err =
        parse_conventions(r#"{"schema":"kaleidl-conventions/2","conventions":[]}"#).unwrap_err();
    assert!(
        err.to_string()
            .contains("unsupported convention catalogue schema"),
        "{err}"
    );
    let err = parse_flavors(r#"{"schema":"kaleidl-flavors/2","flavors":[]}"#).unwrap_err();
    assert!(
        err.to_string()
            .contains("unsupported flavor catalogue schema"),
        "{err}"
    );
}
