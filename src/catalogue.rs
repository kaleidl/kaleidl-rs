//! The convention and Metanorma flavor profile catalogues
//! (kaleidl/kaleidl-rs#155): the embedded `conventions.json`
//! (`kaleidl-conventions/1`) and `flavors.json` (`kaleidl-flavors/1`)
//! vendored verbatim from kaleidl/kaleidl-testsuite `data/`, exposed to
//! library callers — the CLI's `profile list` and `init` read the same
//! accessors.
//!
//! [`conventions`] / [`convention`] return the seven convention profile
//! records in catalogue order; [`flavors`] / [`flavor`] return the 36
//! Metanorma flavor profile records in stable id order. Both loaders
//! validate the embedded schema tag ([`parse_conventions`] /
//! [`parse_flavors`] expose the validation for any catalogue source).

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

use crate::{Error, ParseError};

/// The schema tag the convention catalogue declares
/// (`src/conventions.json`).
pub const CONVENTIONS_SCHEMA: &str = "kaleidl-conventions/1";

/// The schema tag the Metanorma flavor catalogue declares
/// (`src/flavors.json`).
pub const FLAVORS_SCHEMA: &str = "kaleidl-flavors/1";

/// The convention profile catalogue source (kaleidl/kaleidl-testsuite
/// data/conventions.json, vendored verbatim).
///
/// Provenance: https://github.com/kaleidl/kaleidl-testsuite/blob/main/data/conventions.json
pub const CONVENTIONS_JSON: &str = include_str!("conventions.json");

/// The Metanorma flavor profile catalogue source
/// (kaleidl/kaleidl-testsuite data/flavors.json, vendored verbatim).
///
/// Provenance: https://github.com/kaleidl/kaleidl-testsuite/blob/main/data/flavors.json
pub const FLAVORS_JSON: &str = include_str!("flavors.json");

/// One convention profile of the catalogue: its `id`, `title` and
/// `description`, and the profile source in both realizations — `lml`
/// (the source of truth) and `yaml` (the realization deriving the same
/// instance data).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Convention {
    pub id: String,
    pub title: String,
    pub description: String,
    pub lml: String,
    pub yaml: String,
}

/// One Metanorma flavor profile of the catalogue: its `id`, `title` and
/// `description`, and the profile source in both realizations — `lml`
/// (the source of truth) and `yaml` (the realization deriving the same
/// instance data).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Flavor {
    pub id: String,
    pub title: String,
    pub description: String,
    pub lml: String,
    pub yaml: String,
}

/// The `kaleidl-conventions/1` catalogue envelope.
#[derive(Deserialize)]
struct ConventionCatalogue {
    schema: String,
    conventions: Vec<Convention>,
}

/// The `kaleidl-flavors/1` catalogue envelope.
#[derive(Deserialize)]
struct FlavorCatalogue {
    schema: String,
    flavors: Vec<Flavor>,
}

fn catalogue_error(message: String) -> Error {
    Error::Parse(ParseError(message))
}

/// Parses a convention catalogue source, refusing a schema tag other
/// than `kaleidl-conventions/1`. The records are returned in catalogue
/// order.
pub fn parse_conventions(source: &str) -> Result<Vec<Convention>, Error> {
    let catalogue: ConventionCatalogue = serde_json::from_str(source)
        .map_err(|err| catalogue_error(format!("conventions.json: {err}")))?;
    if catalogue.schema != CONVENTIONS_SCHEMA {
        return Err(catalogue_error(format!(
            "unsupported convention catalogue schema {:?} (expected {:?})",
            catalogue.schema, CONVENTIONS_SCHEMA
        )));
    }
    Ok(catalogue.conventions)
}

/// Parses a Metanorma flavor catalogue source, refusing a schema tag
/// other than `kaleidl-flavors/1`. The records are returned in stable
/// id order.
pub fn parse_flavors(source: &str) -> Result<Vec<Flavor>, Error> {
    let catalogue: FlavorCatalogue = serde_json::from_str(source)
        .map_err(|err| catalogue_error(format!("flavors.json: {err}")))?;
    if catalogue.schema != FLAVORS_SCHEMA {
        return Err(catalogue_error(format!(
            "unsupported flavor catalogue schema {:?} (expected {:?})",
            catalogue.schema, FLAVORS_SCHEMA
        )));
    }
    let mut flavors = catalogue.flavors;
    flavors.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(flavors)
}

/// The embedded convention catalogue, parsed and validated once per
/// process.
fn embedded_conventions() -> &'static [Convention] {
    static CONVENTIONS: OnceLock<Vec<Convention>> = OnceLock::new();
    CONVENTIONS.get_or_init(|| {
        parse_conventions(CONVENTIONS_JSON)
            .expect("the embedded convention catalogue must declare kaleidl-conventions/1")
    })
}

/// The embedded Metanorma flavor catalogue, parsed and validated once
/// per process, in stable id order.
fn embedded_flavors() -> &'static [Flavor] {
    static FLAVORS: OnceLock<Vec<Flavor>> = OnceLock::new();
    FLAVORS.get_or_init(|| {
        parse_flavors(FLAVORS_JSON)
            .expect("the embedded flavor catalogue must declare kaleidl-flavors/1")
    })
}

/// The convention profile catalogue in catalogue order (`ietf-rfc`,
/// `ieee-sa`, `legal`, `patents`, `academic`, `book`, `markdown-docs`).
pub fn conventions() -> Vec<Convention> {
    embedded_conventions().to_vec()
}

/// The convention profile with the given `id`, or None when the
/// catalogue carries no such id.
pub fn convention(id: &str) -> Option<Convention> {
    embedded_conventions()
        .iter()
        .find(|convention| convention.id == id)
        .cloned()
}

/// The Metanorma flavor profile catalogue in stable id order.
pub fn flavors() -> Vec<Flavor> {
    embedded_flavors().to_vec()
}

/// The Metanorma flavor profile with the given `id`, or None when the
/// catalogue carries no such id.
pub fn flavor(id: &str) -> Option<Flavor> {
    embedded_flavors()
        .iter()
        .find(|flavor| flavor.id == id)
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_embedded_catalogues_declare_their_schema_tags() {
        let conventions: serde_json::Value = serde_json::from_str(CONVENTIONS_JSON).unwrap();
        assert_eq!(conventions["schema"], CONVENTIONS_SCHEMA);
        let flavors: serde_json::Value = serde_json::from_str(FLAVORS_JSON).unwrap();
        assert_eq!(flavors["schema"], FLAVORS_SCHEMA);
    }

    #[test]
    fn a_foreign_schema_tag_is_refused() {
        let error = parse_conventions(r#"{"schema":"kaleidl-conventions/2","conventions":[]}"#)
            .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unsupported convention catalogue schema"),
            "{error}"
        );
        let error = parse_flavors(r#"{"schema":"kaleidl-flavors/9","flavors":[]}"#).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("unsupported flavor catalogue schema"),
            "{error}"
        );
    }

    #[test]
    fn malformed_catalogue_json_is_a_parse_error() {
        assert!(matches!(parse_conventions("{"), Err(Error::Parse(_))));
        assert!(matches!(parse_flavors("[]"), Err(Error::Parse(_))));
    }

    #[test]
    fn lookups_follow_catalogue_and_stable_id_order() {
        let conventions = conventions();
        let ids: Vec<&str> = conventions.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "ietf-rfc",
                "ieee-sa",
                "legal",
                "patents",
                "academic",
                "book",
                "markdown-docs"
            ]
        );
        assert_eq!(convention("legal").unwrap().id, "legal");
        assert!(convention("no-such-convention").is_none());

        let flavors = flavors();
        assert_eq!(flavors.len(), 36);
        assert!(flavors.windows(2).all(|pair| pair[0].id <= pair[1].id));
        assert_eq!(flavors.first().unwrap().id.as_str(), "bipm");
        assert_eq!(flavors.last().unwrap().id.as_str(), "wmo");
        assert_eq!(flavor("iso").unwrap().id, "iso");
        assert!(flavor("no-such-flavor").is_none());
    }
}
