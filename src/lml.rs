//! LML (LutaML) profile loading — the textual MN 112 realization —
//! through the sealed parsanol `ladl` grammar artifact.
//!
//! Provenance: parsanol/grammars grammars/ladl.parg (the `ladl` flavor,
//! the MN 112 LADL labeling-profile realization), artifact
//! sha256:96883b51d784aafc914a7cc1cfe0e5635382946a8ad27c972eb4370e5cb1d479,
//! compiled with parsanol 1.8.18.2. The registry's corpus freezes the
//! kaleidl golden fixtures. Re-vendor the artifact from parsanol/grammars
//! when its seal changes — never hand-edit it here. The seal is a
//! raw-byte digest, so the artifact travels as a vendored file and
//! `PargArtifact::from_json` re-verifies it on load.
//!
//! The tree mapper mirrors kaleidl-ts/src/lml.ts: value kinds are
//! string (raw, with quotes — unquote), integer, symbol (bare →
//! `{ref: Name}`), `ref:(Name)` (→ `{ref: Name}`), arrays, inline
//! blocks (→ nested objects) and prose (trim the braces).

use std::sync::OnceLock;

use parsanol::PargArtifact;
use serde_json::{json, Map, Value};

use crate::{Error, Instance, Profile};

/// The sealed parsanol `ladl` grammar artifact, byte-exact as baked by
/// parsanol/grammars.
pub const LML_ARTIFACT: &str = include_str!("lml-artifact.json");

/// The artifact seal — the checksum the envelope carries; verified on
/// every load by the parsanol runtime.
pub const LML_ARTIFACT_CHECKSUM: &str =
    "sha256:96883b51d784aafc914a7cc1cfe0e5635382946a8ad27c972eb4370e5cb1d479";

/// LML loading failure: artifact verification, parse rejection, or a
/// tree that does not carry the instance shape the mapper expects.
#[derive(Debug)]
pub struct LmlError {
    message: String,
    resolution: bool,
}

impl LmlError {
    pub(crate) fn parse(message: impl Into<String>) -> Self {
        LmlError {
            message: message.into(),
            resolution: false,
        }
    }

    pub(crate) fn resolution(message: impl Into<String>) -> Self {
        LmlError {
            message: message.into(),
            resolution: true,
        }
    }

    pub(crate) fn is_resolution(&self) -> bool {
        self.resolution
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for LmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for LmlError {}

impl From<parsanol::PargError> for LmlError {
    fn from(err: parsanol::PargError) -> Self {
        LmlError::parse(err.to_string())
    }
}

/// The checksum-verified artifact, loaded once per process.
fn lml_artifact() -> &'static PargArtifact {
    static ARTIFACT: OnceLock<PargArtifact> = OnceLock::new();
    ARTIFACT.get_or_init(|| {
        PargArtifact::from_json(LML_ARTIFACT)
            .expect("the vendored lml artifact must verify against its seal")
    })
}

/// Strip one level of quoting and the escape backslashes: the raw span
/// text `"a \"b\""` yields `a "b"`.
fn unquote(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(raw);
    let mut out = String::with_capacity(inner.len());
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    out
}

fn span_value<'a>(node: &'a Value, key: &str) -> Result<&'a str, LmlError> {
    node.get(key)
        .and_then(|span| span.get("value"))
        .and_then(Value::as_str)
        .ok_or_else(|| LmlError::parse(format!("LML parse tree: missing span {key:?}")))
}

/// The items of a repetition site (`block`, `array`, the instance
/// spine). The parslet shape law flattens a single iteration to the
/// bare node, an empty repetition to null — normalize to a list.
fn items(node: Option<&Value>) -> Vec<&Value> {
    match node {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(_)) => vec![node.expect("object arm")],
        _ => Vec::new(),
    }
}

/// Map a parsanol `lml` value node to the property value the engine
/// consumes (the YAML property conventions).
fn map_value(node: &Value) -> Result<Value, LmlError> {
    if node.get("string").is_some() {
        return Ok(Value::String(unquote(span_value(node, "string")?)));
    }
    if node.get("integer").is_some() {
        let raw = span_value(node, "integer")?;
        let parsed: i64 = raw
            .parse()
            .map_err(|_| LmlError::parse(format!("LML integer {raw:?} is out of range")))?;
        return Ok(json!(parsed));
    }
    if node.get("symbol").is_some() {
        // A bare identifier is a reference: `{ref: Name}`.
        return Ok(json!({ "ref": span_value(node, "symbol")? }));
    }
    if let Some(reference) = node.get("ref") {
        return Ok(json!({
            "ref": span_value(reference, "symbol")?,
        }));
    }
    if let Some(prose) = node.get("prose") {
        // Free text inside braces. The `ladl` artifact captures the body as
        // `definition_text` inside the `prose` node; the older `lml` seal
        // carried the braced span in `prose` itself — accept both.
        let raw = if prose.get("value").is_some() {
            span_value(node, "prose")?
        } else {
            prose
                .get("definition_text")
                .and_then(|text| text.get("value"))
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let trimmed = raw.trim_start_matches(['{', ' ', '\n', '\r', '\t']);
        let trimmed = trimmed.trim_end_matches(|ch: char| ch == '}' || ch.is_whitespace());
        return Ok(Value::String(trimmed.to_string()));
    }
    if node.get("array").is_some() {
        let mut out = Vec::new();
        for item in items(node.get("array")) {
            if item.get("comment_line").is_some() {
                continue;
            }
            out.push(map_value(item)?);
        }
        return Ok(Value::Array(out));
    }
    if node.get("block").is_some() {
        // Inline block: a nested attribute object.
        let mut out = Map::new();
        for entry in items(node.get("block")) {
            let Some(attr) = entry.get("attr") else {
                continue;
            };
            let key = span_value(attr, "key")?;
            out.insert(key.to_string(), map_value(attr)?);
        }
        return Ok(Value::Object(out));
    }
    Err(LmlError::parse("unreachable LML value kind"))
}

/// A bare span node holding only whitespace — the parse tree of a
/// document of blank lines, which carries no instance.
fn is_blank_span(node: &Value) -> bool {
    node.get("offset").is_some()
        && node
            .get("value")
            .and_then(Value::as_str)
            .is_some_and(|value| value.trim().is_empty())
}

/// Map a parsanol `lml` parse tree to the Profile the engine consumes.
pub fn profile_from_lml_tree(tree: &Value) -> Result<Profile, LmlError> {
    let mut instances: Vec<Instance> = Vec::new();
    for node in items(Some(tree)) {
        let Some(inst) = node.get("instance") else {
            // Comments are captured by the `ladl` artifact wherever `sp`
            // appears; skip them at the instance spine. A document of
            // blank lines parses to a bare whitespace span — nothing to
            // map either, and the empty profile, as the reference reads
            // it (kaleidl/kaleidl-testsuite#96's LML fuzz target).
            if node.get("comment_line").is_some() || is_blank_span(node) {
                continue;
            }
            return Err(LmlError::parse("LML parse tree: expected an instance node"));
        };
        // The quoted-name header form (Type "Name") captures the name
        // with its quotes; normalize to the bare identifier.
        let raw_name = inst
            .get("name")
            .and_then(|span| span.get("value"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let name = if raw_name.starts_with('"') {
            unquote(raw_name)
        } else {
            raw_name.to_string()
        };
        let mut isa_type: Option<String> = None;
        let mut properties = Map::new();
        for entry in items(inst.get("block")) {
            if let Some(isa) = entry.get("isa") {
                isa_type = Some(span_value(isa, "type")?.to_string());
                continue;
            }
            let Some(attr) = entry.get("attr") else {
                continue;
            };
            let key = span_value(attr, "key")?;
            properties.insert(key.to_string(), map_value(attr)?);
        }
        let instance_type = match span_value(inst, "type") {
            Ok(instance_type) => instance_type.to_string(),
            Err(_) => isa_type.unwrap_or_default(),
        };
        if name.is_empty() || instance_type.is_empty() {
            return Err(LmlError::parse(
                "LML parse tree: instance needs name and type",
            ));
        }
        instances.push(Instance {
            name,
            instance_type,
            properties: Value::Object(properties),
        });
    }
    validate_lml_instances(&instances)?;
    Ok(Profile { instances })
}

/// MN 112 "Validation" over the LML realization's instances: unique
/// names, known model types, well-formed references, and references
/// that resolve to a declared instance or a built-in sequence.
fn validate_lml_instances(instances: &[Instance]) -> Result<(), LmlError> {
    crate::validate_instance_list(instances).map_err(|err| match err {
        crate::Error::Resolution(error) => LmlError::resolution(error.0.to_string()),
        other => LmlError::parse(other.to_string()),
    })
}

/// Normalize profile-source line endings once at the input: CRLF
/// (Windows) and lone CR (classic Mac) both become LF, so a CRLF
/// profile parses identically to its LF twin and no `\r` survives
/// into any mapped value. The sealed artifact bytes are untouched —
/// normalization applies to profile text, not the grammar.
fn normalize_line_endings(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Parse LML source (the textual MN 112 realization) into a Profile.
pub fn load_lml(source: &str) -> Result<Profile, LmlError> {
    let tree = lml_artifact().parse_shape("main", &normalize_line_endings(source))?;
    profile_from_lml_tree(&tree)
}

/// Parse an LML profile file into a Profile.
pub fn load_lml_file(path: &str) -> Result<Profile, LmlError> {
    let source = std::fs::read_to_string(path)
        .map_err(|err| LmlError::parse(format!("cannot read {path}: {err}")))?;
    load_lml(&source)
}

/// Quote a string value: escape backslashes, quotes and the control
/// whitespace the LML lexer understands.
fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// A `{ref: Name}` mapping — the reference convention the mapper and
/// the YAML loader produce — or None.
fn ref_name(map: &Map<String, Value>) -> Option<&str> {
    if map.len() == 1 {
        if let Some(Value::String(name)) = map.get("ref") {
            return Some(name);
        }
    }
    None
}

/// Render one property value as LML.
fn format_lml_value(value: &Value) -> Result<String, Error> {
    Ok(match value {
        Value::String(text) => quote(text),
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                integer.to_string()
            } else if let Some(integer) = number.as_u64() {
                integer.to_string()
            } else {
                return Err(Error::Other(format!(
                    "cannot serialize non-integer number {number}"
                )));
            }
        }
        Value::Array(items) => {
            let mut rendered = Vec::with_capacity(items.len());
            for item in items {
                rendered.push(format_lml_value(item)?);
            }
            format!("[{}]", rendered.join(", "))
        }
        Value::Object(map) => {
            if let Some(name) = ref_name(map) {
                return Ok(format!("ref:({name})"));
            }
            let mut rendered = Vec::with_capacity(map.len());
            for (key, nested) in map {
                rendered.push(format!("{key} = {}", format_lml_value(nested)?));
            }
            format!("{{ {} }}", rendered.join(" "))
        }
        Value::Null => return Err(Error::Other("cannot serialize null attribute".to_string())),
        Value::Bool(_) => {
            return Err(Error::Other(
                "cannot serialize boolean attribute".to_string(),
            ))
        }
    })
}

/// Serialize one profile instance to the canonical LML form: an
/// `instance Name < Type { ... }` header, `ref:(Name)` references,
/// quoted strings, bare integers, bracketed arrays and braced inline
/// blocks; a multiline `definition` becomes a prose block. Mirrors
/// kaleidl-ts `writeInstance` and pure-Ruby `Kaleidl::Lml::Writer`.
pub fn write_instance(instance: &Instance) -> Result<String, Error> {
    let mut lines = vec![format!(
        "instance {} < {} {{",
        instance.name, instance.instance_type
    )];
    match &instance.properties {
        Value::Object(properties) => {
            for (key, value) in properties {
                if key == "definition" {
                    if let Some(text) = value.as_str() {
                        if text.contains('\n') {
                            lines.push(format!("  definition {{\n{text}\n  }}"));
                            continue;
                        }
                    }
                }
                lines.push(format!("  {key} = {}", format_lml_value(value)?));
            }
        }
        Value::Null => {}
        _ => {
            return Err(Error::Other(format!(
                "instance {} properties must be an object",
                instance.name
            )))
        }
    }
    lines.push("}".to_string());
    Ok(lines.join("\n"))
}

/// Serialize a loaded profile to the canonical LML document (the
/// inverse of [`load_lml`]). Mirrors kaleidl-ts `profileToLml` and the
/// pure-Ruby `Kaleidl::Profile#to_lml`.
pub fn profile_to_lml(profile: &Profile) -> Result<String, Error> {
    let mut rendered = Vec::with_capacity(profile.instances.len());
    for instance in &profile.instances {
        rendered.push(write_instance(instance)?);
    }
    Ok(format!("{}\n", rendered.join("\n\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vendored_artifact_verifies_against_its_seal() {
        let artifact = PargArtifact::from_json(LML_ARTIFACT).expect("artifact must verify");
        assert_eq!(artifact.grammar_name(), Some("Ladl"));
        assert_eq!(artifact.shape(), Some("parsanol-tree/v2"));
        assert_eq!(artifact.checksum(), Some(LML_ARTIFACT_CHECKSUM));
        assert_eq!(artifact.entry_names(), vec!["main"]);
    }

    #[test]
    fn a_minimal_profile_maps_to_the_engine_model() {
        let source = r#"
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
        "#;
        let profile = load_lml(source).expect("the minimal profile must load");
        assert_eq!(profile.instances.len(), 3);
        let labeller = profile
            .instances
            .iter()
            .find(|i| i.name == "ClauseLabeller")
            .expect("labeller present");
        assert_eq!(labeller.instance_type, "Labeller");
        assert_eq!(labeller.ref_("sequence"), "DecimalNumericSequence");
        assert_eq!(labeller.ref_("context"), "Doc");
        assert_eq!(labeller.prop_str("type"), Some("clause"));
        assert_eq!(labeller.ref_("definition"), "one line");
        assert_eq!(labeller.properties.get("count"), Some(&json!(3)));
    }

    #[test]
    fn single_element_repetition_sites_normalize() {
        // A one-attribute block and a one-item explicit list both
        // flatten to the bare node in the shaped tree.
        let source = r#"LabelTemplate "T" {
          pattern = "%n"
        }
        Labeller "L" {
          template = [ref:(T)]
        }"#;
        let profile = load_lml(source).expect("the flattening profile must load");
        let template = profile
            .instances
            .iter()
            .find(|i| i.name == "T")
            .expect("template present");
        assert_eq!(template.prop_str("pattern"), Some("%n"));
        let labeller = profile
            .instances
            .iter()
            .find(|i| i.name == "L")
            .expect("labeller present");
        assert_eq!(labeller.refs("template"), vec!["T"]);
    }

    #[test]
    fn prose_blocks_trim_the_braces() {
        let source = r#"LabelStyle "S" {
          definition {
            first line
            * bullet
          }
        }"#;
        let profile = load_lml(source).expect("the prose profile must load");
        let style = &profile.instances[0];
        assert_eq!(
            style.properties.get("definition"),
            Some(&json!("first line\n            * bullet"))
        );
    }

    #[test]
    fn an_empty_document_yields_an_empty_profile() {
        let profile = load_lml("").expect("an empty document must load");
        assert!(profile.instances.is_empty());
    }

    #[test]
    fn isa_body_statements_map_to_the_same_instance_type_as_the_header_form() {
        let quoted = load_lml("instance \"Doc\" {\n  isa LabelContext;\n  name = \"document\"\n}")
            .expect("quoted isa form must load");
        assert_eq!(quoted.instances[0].instance_type, "LabelContext");
        assert_eq!(quoted.instances[0].name, "Doc");
        let bare = load_lml("instance Doc {\n  isa LabelContext\n  name = \"document\"\n}")
            .expect("bare isa form must load");
        assert_eq!(bare.instances[0].instance_type, "LabelContext");
        assert_eq!(bare.instances[0].name, "Doc");
        assert!(load_lml("instance \"Doc\" {\n  name = \"document\"\n}").is_err());
    }

    #[test]
    fn negative_integers_map_through_the_lml_loader() {
        let profile = load_lml(
            "instance S < NumericSequence {\n  definition = \"descending\"\n  increment = -1\n}",
        )
        .expect("the negative-increment profile must load");
        let seq = &profile.instances[0];
        assert_eq!(seq.properties.get("increment"), Some(&json!(-1)));
        let threshold = load_lml(
            "instance A < Labeller {\n  condition = {\n    type = \"element_count_gt\"\n    threshold = -2\n  }\n}",
        )
        .expect("the negative-threshold profile must load");
        assert_eq!(
            threshold.instances[0]
                .properties
                .get("condition")
                .and_then(|condition| condition.get("threshold")),
            Some(&json!(-2))
        );
    }

    #[test]
    fn the_definition_shorthand_is_limited_to_definition() {
        assert!(load_lml("instance A < LabelTemplate {\n  name \"x\"\n}").is_err());
        let profile = load_lml("instance A < LabelTemplate {\n  definition = \"ordinary\"\n}")
            .expect("definition = value must load");
        assert_eq!(
            profile.instances[0].properties.get("definition"),
            Some(&json!("ordinary"))
        );
    }

    #[test]
    fn integer_array_items_map_through_the_lml_loader() {
        let profile = load_lml("instance A < LabelStyle {\n  values = [1, -2]\n}")
            .expect("the integer-array profile must load");
        assert_eq!(
            profile.instances[0].properties.get("values"),
            Some(&json!([1, -2]))
        );
    }

    #[test]
    fn spaced_reference_tokens_map_through_the_lml_loader() {
        let profile = load_lml("instance A < Labeller {\n  x = ref : (DecimalNumericSequence)\n}")
            .expect("the spaced reference profile must load");
        assert_eq!(profile.instances[0].ref_("x"), "DecimalNumericSequence");
    }

    #[test]
    fn the_empty_profile_round_trips() {
        // The canonical LML of the empty profile is a single newline; a
        // document of blank lines reads back as the empty profile, as
        // the reference reads it (the LML fuzz target found the mapper
        // refusing the bare whitespace span).
        let empty = load_lml("").expect("the empty LML parses");
        assert!(empty.instances.is_empty());
        let rendered = profile_to_lml(&empty).expect("serializes");
        assert_eq!(rendered, "\n");
        assert!(load_lml(&rendered)
            .expect("reads back")
            .instances
            .is_empty());
        assert!(load_lml("  \n\n")
            .expect("blank lines parse")
            .instances
            .is_empty());
    }

    #[test]
    fn unquote_strips_escapes() {
        assert_eq!(unquote(r#""a \"b\"""#), "a \"b\"");
        assert_eq!(unquote("plain"), "plain");
    }
}
