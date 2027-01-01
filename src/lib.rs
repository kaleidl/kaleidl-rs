#![forbid(unsafe_code)]
//! kaleidl: MN 112 labeling engine (Rust port of the Ruby kaleidl reference).
//! Conformance contract: kaleidl/kaleidl-testsuite.
//!
//! Faithful port of Kaleidl::Runtime::Engine: the element's label resolves
//! through the association chain (declared context first, then ancestors
//! nearest-first; contexts that bind no labeller for the type are
//! skipped — they scope but do not label), counters are scoped by the
//! declaring carrier element and restart per hierarchical scope, %pn
//! chains through the labeller parent tree with an element-type
//! fallback, and templates render %n, %pn, %parent, %self with {key}
//! vocabulary tokens resolved through the host labels dictionary and
//! the English default vocabulary. The run's output surface mirrors
//! the gem too: `Result` (document-order labels, lookup by element
//! identity, `labels_by_element_id`), the full `Label` (hierarchical
//! path, sequence value, position, labeller id), the `Profile` named
//! lookups, and `Element` completeness (`definition`, `add_child`,
//! depth-first iteration).

pub mod catalogue;
pub mod diagnostics;
pub mod lint;
pub mod lml;

pub use catalogue::{
    convention, conventions, flavor, flavors, parse_conventions, parse_flavors, Convention, Flavor,
    CONVENTIONS_JSON, CONVENTIONS_SCHEMA, FLAVORS_JSON, FLAVORS_SCHEMA,
};
pub use diagnostics::{
    channel_handler, clear_channel_handler, diagnostic_for, diagnostic_for_finding,
    diagnostic_for_lml, diagnostics_sarif, document_lint_diagnostics, lint_diagnostics, lint_sarif,
    log, set_channel_handler, ChannelHandler, ChannelLogger, NullHandler,
};
pub use diagnostics::{channels as precono_channels, profile as precono_profile};
pub use lint::{lint, lint_document, DocumentFinding, Finding};
pub use lml::{
    load_lml, load_lml_file, load_lml_file_with_imports, load_lml_with_base, load_lml_with_imports,
    profile_from_lml_tree, profile_to_lml, write_instance, LmlError, LML_ARTIFACT,
    LML_ARTIFACT_CHECKSUM,
};

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Loads a LADL profile from a file path, dispatching on the file
/// extension: `.yaml`/`.yml` (case-insensitive) parse through the
/// `yaml_serde` backend (the `serde_yaml` dependency alias), any other
/// extension parses as the LML realization through the [`crate::lml`]
/// path. MN 112 "Label style realizations" defines both as equally
/// valid — equivalent realizations derive the same instance data.
/// Mirrors `Kaleidl.load_profile` / `Kaleidl::ProfileLoader.load_file`.
pub fn load_profile(path: &str) -> std::result::Result<Profile, Error> {
    let extension = std::path::Path::new(path)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .map(|ext| ext.to_ascii_lowercase());
    let profile = match extension.as_deref() {
        Some("yaml") | Some("yml") => load_yaml_file(path)?,
        _ => load_lml_file(path).map_err(Error::from)?,
    };
    diagnostics::log_profile_loaded(path, profile.instances.len());
    Ok(profile)
}

/// Parse a YAML-profile source string into a Profile (the gem's
/// `ProfileLoader.load_yaml`), enforcing the MN 112 "Validation"
/// rejection list: no aliases or custom tags, no repeated mapping
/// keys, the `mn112/1` schema with the exact keys, unique instance
/// names, well-formed `{ref:}` mappings, and references that resolve
/// to a declared instance or a built-in sequence.
pub fn load_yaml(source: &str) -> std::result::Result<Profile, Error> {
    reject_yaml_aliases(source)?;
    let value: serde_yaml::Value = serde_yaml::from_str(source)
        .map_err(|err| parse_failure(format!("YAML profile parse failed: {err}")))?;
    reject_yaml_tags(&value)?;
    let instances = yaml_instances(&value)?;
    validate_instance_list(&instances)?;
    Ok(Profile { instances })
}

/// The schema tag of the compiled-profile form (kaleidl/kaleidl-rs#86):
/// `profile_to_compiled` writes it, `load_profile_compiled` refuses any
/// other value.
pub const COMPILED_PROFILE_SCHEMA: &str = "kaleidl-profile-compiled/1";

/// The compiled-profile envelope: the schema tag beside the instance
/// list the loaders produce.
#[derive(Serialize, Deserialize)]
struct CompiledProfile {
    schema: String,
    instances: Vec<Instance>,
}

/// Compiles a profile into the cache form (kaleidl/kaleidl-rs#86): a
/// compact JSON envelope the loaders read without the grammar —
/// `load_profile_compiled` restores the identical [`Profile`]. The
/// instance list is the loader's own data, so a compiled profile labels
/// exactly like the source it was compiled from.
pub fn profile_to_compiled(profile: &Profile) -> std::result::Result<Vec<u8>, Error> {
    let compiled = CompiledProfile {
        schema: COMPILED_PROFILE_SCHEMA.to_string(),
        instances: profile.instances.clone(),
    };
    serde_json::to_vec(&compiled)
        .map_err(|err| parse_failure(format!("compiled profile write failed: {err}")))
}

/// Loads a compiled profile (the inverse of [`profile_to_compiled`]).
/// Rejects bytes that are not a compiled profile, an unknown schema tag
/// (a compiled file from another version), and anything the loaders
/// refuse — duplicate instance names, malformed references, unresolved
/// references — with the same validation as [`load_yaml`].
pub fn load_profile_compiled(bytes: &[u8]) -> std::result::Result<Profile, Error> {
    let compiled: CompiledProfile = serde_json::from_slice(bytes)
        .map_err(|err| parse_failure(format!("compiled profile parse failed: {err}")))?;
    if compiled.schema != COMPILED_PROFILE_SCHEMA {
        return Err(parse_failure(format!(
            "unsupported compiled profile schema {:?} (expected {:?})",
            compiled.schema, COMPILED_PROFILE_SCHEMA
        )));
    }
    validate_instance_list(&compiled.instances)?;
    Ok(Profile {
        instances: compiled.instances,
    })
}

fn parse_failure(message: impl Into<String>) -> Error {
    Error::Parse(ParseError(message.into()))
}

fn mapping_get<'a>(map: &'a serde_yaml::Mapping, key: &str) -> Option<&'a serde_yaml::Value> {
    map.iter()
        .find(|(candidate, _)| candidate.as_str() == Some(key))
        .map(|(_, value)| value)
}

fn yaml_instances(value: &serde_yaml::Value) -> std::result::Result<Vec<Instance>, Error> {
    let map = value.as_mapping().ok_or_else(|| {
        parse_failure(
            "a YAML realization is a mapping with exactly the keys `schema` and `instances`",
        )
    })?;
    let mut keys: Vec<&str> = Vec::with_capacity(map.len());
    for key in map.keys() {
        let Some(name) = key.as_str() else {
            return Err(parse_failure("mapping keys must be plain scalars"));
        };
        keys.push(name);
    }
    keys.sort_unstable();
    if keys != ["instances", "schema"] {
        return Err(parse_failure(
            "a YAML realization is a mapping with exactly the keys `schema` and `instances`",
        ));
    }
    let schema = mapping_get(map, "schema")
        .and_then(|value| value.as_str())
        .unwrap_or("");
    let expected_schema = builtins().profile_schema.as_str();
    if schema != expected_schema {
        return Err(parse_failure(format!(
            "unsupported schema {schema:?}; expected {expected_schema:?}"
        )));
    }
    let sequence = mapping_get(map, "instances")
        .and_then(|value| value.as_sequence())
        .ok_or_else(|| parse_failure("`instances` must be a sequence"))?;
    let mut instances = Vec::with_capacity(sequence.len());
    for raw in sequence {
        let item = raw.as_mapping().ok_or_else(|| {
            parse_failure(
                "each instance mapping has exactly the keys `name`, `type` and `properties`",
            )
        })?;
        let mut item_keys: Vec<&str> = Vec::with_capacity(item.len());
        for key in item.keys() {
            let Some(name) = key.as_str() else {
                return Err(parse_failure("mapping keys must be plain scalars"));
            };
            item_keys.push(name);
        }
        item_keys.sort_unstable();
        if item_keys != ["name", "properties", "type"] {
            return Err(parse_failure(
                "each instance mapping has exactly the keys `name`, `type` and `properties`",
            ));
        }
        let name = mapping_get(item, "name")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if name.is_empty() {
            return Err(parse_failure("instance name must be a non-empty string"));
        }
        let instance_type = mapping_get(item, "type")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if instance_type.is_empty() {
            return Err(parse_failure(format!(
                "instance needs name and type: {name:?}"
            )));
        }
        let properties = match mapping_get(item, "properties") {
            None | Some(serde_yaml::Value::Null) => {
                serde_json::Value::Object(serde_json::Map::new())
            }
            Some(value) if value.is_mapping() => yaml_to_json(value)?,
            Some(_) => {
                return Err(parse_failure(format!(
                    "instance {name:?} properties must be a mapping"
                )))
            }
        };
        instances.push(Instance {
            name: name.to_string(),
            instance_type: instance_type.to_string(),
            properties,
        });
    }
    Ok(instances)
}

fn yaml_to_json(value: &serde_yaml::Value) -> std::result::Result<serde_json::Value, Error> {
    use serde_json::Value as Json;
    Ok(match value {
        serde_yaml::Value::Null => Json::Null,
        serde_yaml::Value::Bool(flag) => Json::Bool(*flag),
        serde_yaml::Value::Number(number) => {
            if let Some(int) = number.as_i64() {
                Json::Number(int.into())
            } else if let Some(uint) = number.as_u64() {
                Json::Number(uint.into())
            } else if let Some(float) = number.as_f64() {
                let parsed = serde_json::Number::from_f64(float)
                    .ok_or_else(|| parse_failure("non-finite number in profile"))?;
                Json::Number(parsed)
            } else {
                return Err(parse_failure("number out of range in profile"));
            }
        }
        serde_yaml::Value::String(text) => Json::String(text.clone()),
        serde_yaml::Value::Sequence(items) => Json::Array(
            items
                .iter()
                .map(yaml_to_json)
                .collect::<std::result::Result<Vec<_>, _>>()?,
        ),
        serde_yaml::Value::Mapping(map) => {
            let mut out = serde_json::Map::new();
            for (key, item) in map {
                let Some(name) = key.as_str() else {
                    return Err(parse_failure("mapping keys must be plain scalars"));
                };
                out.insert(name.to_string(), yaml_to_json(item)?);
            }
            Json::Object(out)
        }
        serde_yaml::Value::Tagged(_) => {
            return Err(parse_failure(
                "custom tags are not allowed in a realization",
            ))
        }
    })
}

fn reject_yaml_tags(value: &serde_yaml::Value) -> std::result::Result<(), Error> {
    match value {
        serde_yaml::Value::Tagged(_) => Err(parse_failure(
            "custom tags are not allowed in a realization",
        )),
        serde_yaml::Value::Sequence(items) => {
            for item in items {
                reject_yaml_tags(item)?;
            }
            Ok(())
        }
        serde_yaml::Value::Mapping(map) => {
            for (key, item) in map {
                reject_yaml_tags(key)?;
                reject_yaml_tags(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

/// MN 112 "Validation" forbids YAML aliases. The YAML backend resolves
/// aliases while parsing, so the raw source is checked first: an alias
/// (`*name`) is a node token at a node-start position, outside quoted
/// scalars, comments and block scalars.
fn reject_yaml_aliases(source: &str) -> std::result::Result<(), Error> {
    let mut in_single = false;
    let mut in_double = false;
    let mut block_parent_indent: Option<usize> = None;
    for line in source.split('\n') {
        let trimmed = line.trim_start_matches(' ');
        let indent = line.len() - trimmed.len();
        if let Some(parent) = block_parent_indent {
            if trimmed.trim_end_matches('\r').is_empty() || indent > parent {
                continue;
            }
            block_parent_indent = None;
        }
        let mut prev_sig: Option<char> = None;
        let mut prev_was_space = true;
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if in_single {
                if c == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                    } else {
                        in_single = false;
                    }
                }
                prev_sig = Some('x');
                prev_was_space = c.is_whitespace();
                continue;
            }
            if in_double {
                if c == '\\' {
                    chars.next();
                } else if c == '"' {
                    in_double = false;
                }
                prev_sig = Some('x');
                prev_was_space = c.is_whitespace();
                continue;
            }
            if c == '#' && prev_was_space {
                break;
            }
            if c == '\'' {
                in_single = true;
                prev_sig = Some('x');
                prev_was_space = false;
                continue;
            }
            if c == '"' {
                in_double = true;
                prev_sig = Some('x');
                prev_was_space = false;
                continue;
            }
            if c == '*' {
                let next_is_name = chars
                    .peek()
                    .map(|next| next.is_ascii_alphanumeric() || *next == '_' || *next == '-')
                    .unwrap_or(false);
                let node_start = matches!(
                    prev_sig,
                    None | Some(':') | Some('-') | Some('[') | Some('{') | Some(',') | Some('?')
                );
                if next_is_name && node_start {
                    return Err(parse_failure("aliases are not allowed in a realization"));
                }
            }
            if (c == '|' || c == '>') && prev_sig == Some(':') {
                block_parent_indent = Some(indent);
                break;
            }
            if c.is_whitespace() {
                prev_was_space = true;
            } else {
                prev_sig = Some(c);
                prev_was_space = false;
            }
        }
    }
    Ok(())
}

/// MN 112 "Validation" over the instance list of a realization:
/// unique names, known model types, well-formed `{ref:}` mappings,
/// and references resolving to a declared instance or a built-in
/// sequence.
pub(crate) fn validate_instance_list(instances: &[Instance]) -> std::result::Result<(), Error> {
    let mut seen: std::collections::HashSet<&str> =
        std::collections::HashSet::with_capacity(instances.len());
    let mut repeated: Vec<&str> = Vec::new();
    for instance in instances {
        if !seen.insert(instance.name.as_str()) && !repeated.contains(&instance.name.as_str()) {
            repeated.push(&instance.name);
        }
    }
    if !repeated.is_empty() {
        return Err(parse_failure(format!(
            "duplicate instance name in profile: {}",
            repeated.join(", ")
        )));
    }
    for instance in instances {
        if !builtins()
            .profile_instance_types
            .iter()
            .any(|known| known == &instance.instance_type)
        {
            return Err(parse_failure(format!(
                "instance {:?} realizes unknown model {:?}",
                instance.name, instance.instance_type
            )));
        }
    }
    let declared: std::collections::HashSet<&str> = instances
        .iter()
        .map(|instance| instance.name.as_str())
        .collect();
    for instance in instances {
        let mut refs = Vec::new();
        collect_refs(&instance.properties, &instance.name, &mut refs)?;
        for reference in refs {
            if declared.contains(reference.as_str()) || builtin_sequence(&reference).is_some() {
                continue;
            }
            return Err(Error::Resolution(ResolutionError(format!(
                "instance {:?} references undefined instance {:?}",
                instance.name, reference
            ))));
        }
    }
    Ok(())
}

fn collect_refs(
    value: &serde_json::Value,
    instance_name: &str,
    refs: &mut Vec<String>,
) -> std::result::Result<(), Error> {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(reference) = map.get("ref") {
                if map.len() != 1 {
                    return Err(parse_failure(format!(
                        "instance {instance_name:?} has a ref mapping with keys other than `ref`"
                    )));
                }
                match reference {
                    serde_json::Value::String(name) if !name.is_empty() => {
                        refs.push(name.clone());
                    }
                    _ => {
                        return Err(parse_failure(format!(
                            "instance {instance_name:?} has a ref mapping whose value is not a string"
                        )));
                    }
                }
            } else {
                for item in map.values() {
                    collect_refs(item, instance_name, refs)?;
                }
            }
        }
        serde_json::Value::Array(items) => {
            for item in items {
                collect_refs(item, instance_name, refs)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn load_yaml_file(path: &str) -> std::result::Result<Profile, Error> {
    let source = std::fs::read_to_string(path)
        .map_err(|err| ParseError(format!("cannot read {path}: {err}")))?;
    load_yaml(&source)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    pub name: String,
    #[serde(rename = "type")]
    pub instance_type: String,
    #[serde(default)]
    pub properties: serde_json::Value,
}

impl Instance {
    /// The value of a single-reference property: the referenced
    /// instance name for a bare `{ref:}` mapping or plain string,
    /// empty when the property is absent.
    pub fn ref_(&self, key: &str) -> String {
        match self.properties.get(key) {
            Some(serde_json::Value::Object(map)) => map
                .get("ref")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string(),
            Some(serde_json::Value::String(s)) => s.clone(),
            _ => String::new(),
        }
    }

    /// The referenced instance names of a (possibly single-valued)
    /// reference-list property.
    pub fn refs(&self, key: &str) -> Vec<String> {
        let value = match self.properties.get(key) {
            Some(v) => v,
            None => return Vec::new(),
        };
        let items: Vec<&serde_json::Value> = match value {
            serde_json::Value::Array(items) => items.iter().collect(),
            other => vec![other],
        };
        items
            .iter()
            .map(|v| match v {
                serde_json::Value::Object(map) => map
                    .get("ref")
                    .and_then(|r| r.as_str())
                    .unwrap_or("")
                    .to_string(),
                serde_json::Value::String(s) => s.clone(),
                _ => String::new(),
            })
            .collect()
    }

    /// The string value of a property, or None when absent.
    pub fn prop_str(&self, key: &str) -> Option<&str> {
        self.properties.get(key).and_then(|v| v.as_str())
    }

    pub fn pattern(&self) -> String {
        self.prop_str("pattern").unwrap_or("").to_string()
    }

    /// The label-context condition mapping of a template instance.
    pub fn condition(&self) -> Option<&serde_json::Value> {
        self.properties.get("condition")
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    /// The instance list in declaration order; later declarations of
    /// the same name override earlier ones (the first position wins).
    pub instances: Vec<Instance>,
}

impl Profile {
    fn index_of(&self, name: &str) -> Option<usize> {
        self.instances.iter().position(|i| i.name == name)
    }

    fn instance(&self, index: usize) -> &Instance {
        &self.instances[index]
    }

    /// The first instance of `instance_type` named `name`, or None —
    /// the typed named lookups all resolve through here.
    fn find_typed(&self, instance_type: &str, name: &str) -> Option<&Instance> {
        self.instances
            .iter()
            .find(|instance| instance.instance_type == instance_type && instance.name == name)
    }

    /// The first sequence instance named `name` — a NumericSequence or
    /// a CharacterSequence — or None.
    fn find_sequence(&self, name: &str) -> Option<&Instance> {
        self.instances.iter().find(|instance| {
            instance.name == name
                && (instance.instance_type == "NumericSequence"
                    || instance.instance_type == "CharacterSequence")
        })
    }

    fn typed_names(&self, instance_type: &str) -> Vec<&str> {
        self.instances
            .iter()
            .filter(|instance| instance.instance_type == instance_type)
            .map(|instance| instance.name.as_str())
            .collect()
    }

    /// The Labeller instance `name` (the gem's `Profile#labeller`), or
    /// None.
    pub fn labeller(&self, name: &str) -> Option<&Instance> {
        self.find_typed("Labeller", name)
    }

    /// The Labeller instance whose `id` property is `id` (the gem's
    /// `Profile#labeller_by_id`), or None.
    pub fn labeller_by_id(&self, id: &str) -> Option<&Instance> {
        self.instances.iter().find(|instance| {
            instance.instance_type == "Labeller" && instance.prop_str("id") == Some(id)
        })
    }

    /// The LabelContext instance `name` (the gem's `Profile#context`),
    /// or None.
    pub fn context(&self, name: &str) -> Option<&Instance> {
        self.find_typed("LabelContext", name)
    }

    /// The LabelTemplate instance `name` (the gem's
    /// `Profile#template`), or None.
    pub fn template(&self, name: &str) -> Option<&Instance> {
        self.find_typed("LabelTemplate", name)
    }

    /// The sequence instance `name` (the gem's `Profile#sequence`) —
    /// a NumericSequence or CharacterSequence declared by the profile
    /// — or None. Builtin registry sequences are not profile
    /// instances; resolve them through [`builtin_sequence`].
    pub fn sequence(&self, name: &str) -> Option<&Instance> {
        self.find_sequence(name)
    }

    /// The LabelStyle instance the profile declares (the gem's
    /// `Profile#style`), or None.
    pub fn style(&self) -> Option<&Instance> {
        self.instances
            .iter()
            .find(|instance| instance.instance_type == "LabelStyle")
    }

    /// The ContentElement instance `name` (the gem's `Profile#element`),
    /// or None.
    pub fn element(&self, name: &str) -> Option<&Instance> {
        self.find_typed("ContentElement", name)
    }

    /// The Label instance `name` (the gem's `Profile#label`), or None.
    pub fn label(&self, name: &str) -> Option<&Instance> {
        self.find_typed("Label", name)
    }

    /// The Labeller instance names in declaration order (the gem's
    /// `Profile#labeller_names`).
    pub fn labeller_names(&self) -> Vec<&str> {
        self.typed_names("Labeller")
    }

    /// The LabelContext instance names in declaration order (the
    /// gem's `Profile#context_names`).
    pub fn context_names(&self) -> Vec<&str> {
        self.typed_names("LabelContext")
    }

    /// The LabelTemplate instance names in declaration order (the
    /// gem's `Profile#template_names`).
    pub fn template_names(&self) -> Vec<&str> {
        self.typed_names("LabelTemplate")
    }

    /// The sequence instance names in declaration order (the gem's
    /// `Profile#sequence_names`), covering NumericSequence and
    /// CharacterSequence instances.
    pub fn sequence_names(&self) -> Vec<&str> {
        self.instances
            .iter()
            .filter(|instance| {
                instance.instance_type == "NumericSequence"
                    || instance.instance_type == "CharacterSequence"
            })
            .map(|instance| instance.name.as_str())
            .collect()
    }
}

/// MN 112 "ContentElement" — a content element of the host's content
/// tree (the gem's `Kaleidl::ContentElement`). `context` is the
/// DECLARED `label_context` association that scopes the element's
/// descendants; the engine never infers it.
#[derive(Debug, Clone)]
pub struct Element {
    pub etype: String,
    pub id: String,
    pub context: Option<String>,
    /// The element's prose definition (the gem's `definition`
    /// attribute), when the host supplies one.
    pub definition: Option<String>,
    /// An explicit number the host sets on the element (an author's
    /// `number="3bis"` or `number="0"`). When present the engine uses
    /// it verbatim as the element's sequence value instead of the next
    /// value of its sequence and chains it into the descendants'
    /// hierarchical labels. An all-digit number also moves the
    /// counter, so the next sibling follows on from it ("0" then 1,
    /// "10" then 11); any other ("3bis") leaves the counter alone. No
    /// other counter changes.
    pub number: Option<String>,
    /// The id of another element of the content tree this element
    /// refers to (kaleidl/kaleidl-rs#103). A template renders the
    /// target's label through the `%target` placeholders resolved once
    /// the full walk has labeled every element, so forward references
    /// and references across a collection's parts work identically.
    pub target: Option<String>,
    pub children: Vec<Element>,
}

impl Element {
    /// Appends `child` to this element's children (the gem's
    /// `add_child`; the gem returns the child, the Rust form returns
    /// `&mut Self` so a build can chain).
    pub fn add_child(&mut self, child: Element) -> &mut Self {
        self.children.push(child);
        self
    }

    /// The gem's `label_context` name for the declared association
    /// (`Element::context`).
    pub fn label_context(&self) -> Option<&str> {
        self.context.as_deref()
    }

    /// Depth-first enumeration of the subtree rooted at this element
    /// (the gem's `each`): the element itself first, then each child's
    /// subtree in order.
    pub fn iter(&self) -> DepthFirst<'_> {
        DepthFirst { stack: vec![self] }
    }
}

/// Pre-order depth-first iterator over an [`Element`] subtree — the
/// iterator form of the gem's `ContentElement#each`.
pub struct DepthFirst<'a> {
    stack: Vec<&'a Element>,
}

impl<'a> Iterator for DepthFirst<'a> {
    type Item = &'a Element;

    fn next(&mut self) -> Option<Self::Item> {
        let element = self.stack.pop()?;
        for child in element.children.iter().rev() {
            self.stack.push(child);
        }
        Some(element)
    }
}

/// The schema tag of the JSON-LD label manifest
/// (kaleidl/kaleidl-rs#161): [`Result::manifest_jsonld`] writes it.
pub const MANIFEST_JSONLD_SCHEMA: &str = "kaleidl-label-manifest-jsonld/1";

/// The `@vocab` namespace of the JSON-LD label manifest: the Kaleidl
/// vocabulary the manifest's members project into.
pub const MANIFEST_JSONLD_VOCAB: &str = "https://www.kaleidl.org/ns#";

/// The output of a labeling run (the gem's `Runtime::Result`): the
/// [`Label`] assigned to each content element, in document order,
/// with lookup by element identity.
#[derive(Debug, Clone, Default)]
pub struct Result {
    entries: Vec<Label>,
    /// Element address (the gem keys its map `compare_by_identity`)
    /// to entry index.
    by_element: HashMap<usize, usize>,
    /// Labels keyed by the content element id; elements without an id
    /// are omitted.
    by_element_id: HashMap<String, Label>,
    /// Anchors keyed by the content element id (kaleidl/kaleidl-rs#136):
    /// elements without a non-empty id and elements the run gave no
    /// anchor are omitted; a repeated id takes the last anchor it
    /// renders (a label without an anchor leaves an earlier anchor
    /// standing).
    anchors_by_element_id: HashMap<String, String>,
}

impl Result {
    pub fn new() -> Self {
        Self::default()
    }

    /// Records `label` for `element` (the gem's `add`). The gem keys
    /// the element identity from the label's runtime backref; this
    /// port's Label carries no backref, so the element travels with
    /// the call. Identity is the element's address.
    pub fn add(&mut self, element: &Element, label: Label) {
        self.insert(
            element as *const Element as usize,
            element.id.clone(),
            label,
        );
    }

    /// Engine-side insertion keyed by the element address captured
    /// during the walk — render no longer holds the element
    /// reference.
    fn add_for(&mut self, element_addr: usize, element_id: &str, label: Label) {
        self.insert(element_addr, element_id.to_string(), label);
    }

    fn insert(&mut self, element_addr: usize, element_id: String, label: Label) {
        let index = self.entries.len();
        self.entries.push(label.clone());
        self.by_element.insert(element_addr, index);
        if !element_id.is_empty() {
            if let Some(anchor) = label.anchor.clone() {
                self.anchors_by_element_id
                    .insert(element_id.clone(), anchor);
            }
            self.by_element_id.insert(element_id, label);
        }
    }

    /// Iterates the labels in document order (the gem's `each`, the
    /// `Enumerable` surface).
    pub fn iter(&self) -> std::slice::Iter<'_, Label> {
        self.entries.iter()
    }

    /// The number of labels (the gem's `size` / `length`).
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// True when the run assigned no labels (the gem's `empty?`).
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The label for the given content element, or None (the gem's
    /// `label_for`). Identity is the element's address, so a cloned
    /// equal element does not resolve.
    pub fn label_for(&self, element: &Element) -> Option<&Label> {
        self.by_element
            .get(&(element as *const Element as usize))
            .map(|&index| &self.entries[index])
    }

    /// The rendered local label for the given content element, or
    /// None (the gem's `local_for`).
    pub fn local_for(&self, element: &Element) -> Option<&str> {
        self.label_for(element).map(|label| label.value.as_str())
    }

    /// The rendered global label for the given content element, or
    /// None (the gem's `global_for`).
    pub fn global_for(&self, element: &Element) -> Option<&str> {
        self.label_for(element)
            .map(|label| label.reference.as_str())
    }

    /// Labels keyed by the content element id (the gem's
    /// `labels_by_element_id`; elements without an id are omitted).
    pub fn labels_by_element_id(&self) -> &HashMap<String, Label> {
        &self.by_element_id
    }

    /// Anchors keyed by the content element id (kaleidl/kaleidl-rs#136),
    /// keyed like [`Result::labels_by_element_id`]: elements without a
    /// non-empty id and elements with no anchor are omitted; a repeated
    /// id keeps its first position and takes the last anchor.
    pub fn anchors_by_element_id(&self) -> &HashMap<String, String> {
        &self.anchors_by_element_id
    }

    /// The label manifest (kaleidl/kaleidl-rs#85): every labeled
    /// element's full [`Label::manifest`] record keyed by element id,
    /// in document order — the provenance behind each label, not only
    /// its two rendered forms. Elements without an id are omitted; a
    /// repeated id keeps its first position and takes the last label.
    pub fn manifest(&self) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        for label in &self.entries {
            let Some(id) = label.content_element.as_deref().filter(|id| !id.is_empty()) else {
                continue;
            };
            out.insert(id.to_string(), label.manifest());
        }
        serde_json::Value::Object(out)
    }

    /// The label manifest as pretty-printed JSON with a trailing
    /// newline (the `manifest` bin's output).
    pub fn manifest_json(&self) -> String {
        let mut text =
            serde_json::to_string_pretty(&self.manifest()).unwrap_or_else(|err| err.to_string());
        text.push('\n');
        text
    }

    /// The label manifest as JSON-LD (kaleidl/kaleidl-rs#161): the
    /// `kaleidl-label-manifest-jsonld/1` projection of [`Result::manifest`].
    /// One `ElementLabel` per manifest entry — the manifest's records,
    /// order and rules (elements without an id are omitted; a repeated
    /// id keeps its first position and takes the last label) — in the
    /// format's fixed key order. An empty manifest still carries the
    /// envelope with an empty `labels` array. `anchor` doubles as a
    /// stable fragment identifier for standards-as-data addressing.
    pub fn manifest_jsonld(&self) -> serde_json::Value {
        let manifest = self.manifest();
        let labels: Vec<serde_json::Value> = manifest
            .as_object()
            .into_iter()
            .flat_map(|entries| entries.iter())
            .map(|(id, record)| jsonld_entry(id, record))
            .collect();
        serde_json::json!({
            "@context": {
                "@vocab": MANIFEST_JSONLD_VOCAB,
                "labels": { "@container": "@list" }
            },
            "@type": "LabelManifest",
            "schema": MANIFEST_JSONLD_SCHEMA,
            "labels": labels,
        })
    }

    /// The JSON-LD label manifest as pretty-printed JSON (2-space
    /// indent) with a trailing newline: the exact output of the CLI's
    /// `--format jsonld` (kaleidl/kaleidl-rs#161).
    pub fn manifest_jsonld_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(&self.manifest_jsonld())
            .unwrap_or_else(|err| err.to_string());
        text.push('\n');
        text
    }
}

/// One JSON-LD `ElementLabel` record (kaleidl/kaleidl-rs#161): the
/// element id under `element` and the manifest record's members, in
/// the format's fixed key order.
fn jsonld_entry(id: &str, record: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "@type": "ElementLabel",
        "element": id,
        "assignment": record["assignment"],
        "reference": record["reference"],
        "hierarchical": record["hierarchical"],
        "sequence_value": record["sequence_value"],
        "position": record["position"],
        "labeller_id": record["labeller_id"],
        "anchor": record["anchor"],
    })
}

impl Label {
    /// The explainable-labels record of this label: `assignment` (the
    /// gem's `value`), `reference`, `hierarchical`, `sequence_value`,
    /// `position` and `labeller_id` — the optional members are null
    /// when absent (kaleidl/kaleidl-rs#85).
    pub fn manifest(&self) -> serde_json::Value {
        serde_json::json!({
            "assignment": self.value,
            "reference": self.reference,
            "hierarchical": self.hierarchical,
            "sequence_value": self.sequence_value,
            "position": self.position,
            "labeller_id": self.labeller_id,
            "anchor": self.anchor,
        })
    }
}

/// The anchors of `entries` keyed by element id: a repeated id takes
/// the last anchor it renders (a label without an anchor leaves an
/// earlier anchor standing).
fn anchors_from_entries(entries: &[Label]) -> HashMap<String, String> {
    let mut anchors = HashMap::new();
    for label in entries {
        let Some(id) = label.content_element.as_deref().filter(|id| !id.is_empty()) else {
            continue;
        };
        if let Some(anchor) = &label.anchor {
            anchors.insert(id.to_string(), anchor.clone());
        }
    }
    anchors
}

/// MN 112 "Label" — a machine-readable label assigned to a content
/// element (the gem's `Kaleidl::Label`): the rendered assignment
/// (`value`) and reference (`reference`) strings plus the intermediate
/// values used to build them. The gem's runtime `element` backref is a
/// conscious delta: this port's Label is plain data, identity travels
/// through [`crate::Result`] instead.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    /// The rendered assignment (local) label — the gem's `value`.
    pub value: String,
    /// The rendered global (reference) label — the gem's
    /// `global_value`.
    pub reference: String,
    /// The ancestor-chain path joined with each ancestor labeller's
    /// `hierarchical_separator` (default ".") — the hierarchical label
    /// the element's `%pn` descendants chain through and `%h` renders;
    /// None when the labeller carries no sequence.
    pub hierarchical: Option<String>,
    /// The raw sequence value at the element's position (the gem's
    /// `sequence_value`); None when the labeller carries no sequence.
    pub sequence_value: Option<String>,
    /// The 1-based position of the element among its like-labeled
    /// siblings under the declaring carrier.
    pub position: Option<usize>,
    /// The `id` property of the labeller that assigned the label (the
    /// gem's `labeller_id`); None when the labeller declares no id.
    pub labeller_id: Option<String>,
    /// The id of the labeled content element (the gem's
    /// `content_element`).
    pub content_element: Option<String>,
    /// The element's anchor (kaleidl/kaleidl-rs#136), when its labeller
    /// declares an `anchor` pattern that renders non-empty; None
    /// otherwise. Unique per document (collisions take `-2`, `-3`, ...).
    pub anchor: Option<String>,
}

/// One element's failure in an error-tolerant [`Engine::label_report`]
/// run (kaleidl/kaleidl-rs#136).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LabelError {
    /// The failing element's id, or None when the element has no id (or
    /// the failure is the run's planning, which names no element).
    pub element: Option<String>,
    /// The `KALEIDL_*` diagnostic code of the failure:
    /// `KALEIDL_RESOLUTION_ERROR`, `KALEIDL_SEQUENCE_EXHAUSTED`,
    /// `KALEIDL_PARSE_ERROR` or `KALEIDL_ERROR`.
    pub code: String,
    pub message: String,
}

impl LabelError {
    /// The failure as `{element, code, message}` JSON (`element` null
    /// when None).
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

/// The outcome of an error-tolerant labeling run
/// (kaleidl/kaleidl-rs#136): the labels that succeeded and the errors
/// of the elements that failed, in document order.
#[derive(Debug, Clone, Default)]
pub struct LabelReport {
    pub result: Result,
    pub errors: Vec<LabelError>,
}

/// A profile document cannot be parsed (the gem's ParseError).
#[derive(Debug)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ParseError {}

/// A profile references an instance that does not exist (the gem's
/// ResolutionError).
#[derive(Debug)]
pub struct ResolutionError(pub String);

impl std::fmt::Display for ResolutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ResolutionError {}

/// A sequence is asked for a position it cannot produce — e.g. a
/// CharacterSequence with expansion rule "none" past its end (the gem's
/// SequenceExhaustedError).
#[derive(Debug)]
pub struct SequenceExhaustedError(pub String);

impl std::fmt::Display for SequenceExhaustedError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for SequenceExhaustedError {}

/// The common LADL failure base (the gem's Kaleidl::Error): every
/// engine and loader failure is one of its typed variants; the inner
/// types are the `source` of each variant. Non-exhaustive so a new
/// failure kind is not a breaking change for the runtimes that match
/// on it (their matches carry a wildcard arm).
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    Parse(ParseError),
    Resolution(ResolutionError),
    SequenceExhausted(SequenceExhaustedError),
    /// A failure raised on the gem's base class itself — an unknown
    /// condition type, labeling format or expansion rule.
    Other(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Parse(err) => write!(f, "{err}"),
            Error::Resolution(err) => write!(f, "{err}"),
            Error::SequenceExhausted(err) => write!(f, "{err}"),
            Error::Other(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Parse(err) => Some(err),
            Error::Resolution(err) => Some(err),
            Error::SequenceExhausted(err) => Some(err),
            Error::Other(_) => None,
        }
    }
}

impl From<ParseError> for Error {
    fn from(err: ParseError) -> Self {
        Error::Parse(err)
    }
}

impl From<ResolutionError> for Error {
    fn from(err: ResolutionError) -> Self {
        Error::Resolution(err)
    }
}

impl From<SequenceExhaustedError> for Error {
    fn from(err: SequenceExhaustedError) -> Self {
        Error::SequenceExhausted(err)
    }
}

impl From<LmlError> for Error {
    fn from(err: LmlError) -> Self {
        if err.is_resolution() {
            Error::Resolution(ResolutionError(err.message().to_string()))
        } else {
            Error::Parse(ParseError(err.message().to_string()))
        }
    }
}

/// The runtime-independent built-in definitions (builtins.json, the
/// mn112-builtins/1 SSOT shared by every runtime): the default
/// sequences, the labeling formats they render, and the default English
/// label vocabulary.
struct Builtins {
    profile_schema: String,
    profile_instance_types: Vec<String>,
    formats: serde_json::Map<String, serde_json::Value>,
    sequences: serde_json::Map<String, serde_json::Value>,
    label_vocabulary: HashMap<String, String>,
}

fn builtins() -> &'static Builtins {
    static BUILTINS: std::sync::OnceLock<Builtins> = std::sync::OnceLock::new();
    BUILTINS.get_or_init(|| {
        let value: serde_json::Value = serde_json::from_str(include_str!("builtins.json"))
            .expect("builtins.json must be valid JSON");
        let formats = value
            .get("formats")
            .and_then(serde_json::Value::as_object)
            .cloned()
            .expect("builtins.json formats");
        let sequences = value
            .get("sequences")
            .and_then(serde_json::Value::as_object)
            .cloned()
            .expect("builtins.json sequences");
        let label_vocabulary = value
            .get("label_vocabulary")
            .and_then(serde_json::Value::as_object)
            .map(|map| {
                map.iter()
                    .filter_map(|(key, pattern)| {
                        pattern.as_str().map(|text| (key.clone(), text.to_string()))
                    })
                    .collect()
            })
            .expect("builtins.json label_vocabulary");
        let profile_schema = value
            .get("profile_schema")
            .and_then(serde_json::Value::as_str)
            .expect("builtins.json profile_schema")
            .to_string();
        let profile_instance_types = value
            .get("profile_instance_types")
            .and_then(serde_json::Value::as_array)
            .map(|items| {
                items
                    .iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .expect("builtins.json profile_instance_types");
        Builtins {
            profile_schema,
            profile_instance_types,
            formats,
            sequences,
            label_vocabulary,
        }
    })
}

/// The English label vocabulary backing `{key}` tokens (the gem's
/// Runtime::Defaults::LABEL_VOCABULARY) — loaded from builtins.json;
/// hosts supply language tables through `Engine::new`.
pub fn label_vocabulary(key: &str) -> Option<&'static str> {
    builtins().label_vocabulary.get(key).map(String::as_str)
}

/// The default vocabulary as an owned id → pattern map.
fn label_vocabulary_pairs() -> HashMap<String, String> {
    builtins().label_vocabulary.clone()
}

fn is_vocab_key(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The render bindings (the gem's Renderer bindings hash): the
/// sequence value, the parent labeller value, the hierarchical path, the
/// carrier element's rendered global label, the element's own local
/// label, and the host labels dictionary.
pub struct Bindings<'l> {
    pub n: Option<String>,
    pub pn: Option<String>,
    pub h: Option<String>,
    pub parent: Option<String>,
    pub self_: Option<String>,
    pub labels: &'l HashMap<String, String>,
}

/// The merged label catalog: the host labels over the English default
/// vocabulary, keyed by message id. The reserved underscore namespace
/// (`_locale` and friends) is metadata, never a message.
fn merged_catalog(labels: &HashMap<String, String>) -> HashMap<String, String> {
    let mut merged: HashMap<String, String> = label_vocabulary_pairs();
    for (key, value) in labels {
        if is_catalog_id(key) {
            merged.insert(key.clone(), value.clone());
        }
    }
    merged
}

/// A catalog id the engines can reference: the `{key}` token alphabet,
/// with no leading underscore.
fn is_catalog_id(key: &str) -> bool {
    let mut chars = key.chars();
    match chars.next() {
        Some(first) if first.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// The catalog as parsed rhoella messages: every merged entry becomes
/// one FTL message (`id = pattern`), the pattern's newlines indented as
/// FTL continuation lines. Deterministic order (sorted ids) so parse
/// behavior cannot depend on hash layout.
fn catalog_messages(
    labels: &HashMap<String, String>,
) -> std::result::Result<HashMap<String, rhoella::Message>, ResolutionError> {
    let merged = merged_catalog(labels);
    let mut ids: Vec<&String> = merged.keys().collect();
    ids.sort();
    let mut source = String::new();
    for id in ids {
        let pattern = merged[id.as_str()].replace('\n', "\n    ");
        source.push_str(id);
        source.push_str(" = ");
        source.push_str(&pattern);
        source.push('\n');
    }
    let parsed = rhoella::parse(&source)
        .map_err(|err| ResolutionError(format!("catalog parse failed: {err}")))?;
    Ok(parsed
        .into_iter()
        .map(|message| (message.id.clone(), message))
        .collect())
}

/// The catalog contract's profile errors, checked before resolution:
/// an unknown message reference, and a reference cycle. rhoella renders
/// both softly (its Fluent-source fallbacks); MN 112 raises them. The
/// reference sets are rhoella's own (`Message#references`) — the
/// engine parses, the contract rules.
fn check_catalog(
    value: &str,
    messages: &HashMap<String, rhoella::Message>,
) -> std::result::Result<(), ResolutionError> {
    let source = format!("entry = {}", value.replace('\n', "\n    "));
    let parsed = rhoella::parse(&source)
        .map_err(|err| ResolutionError(format!("catalog parse failed: {err}")))?;
    let entry = parsed
        .first()
        .map(|message| message.references.clone())
        .unwrap_or_default();
    let mut stack: Vec<String> = Vec::new();
    visit_refs(&entry, messages, &mut stack)
}

fn visit_refs(
    references: &[String],
    messages: &HashMap<String, rhoella::Message>,
    stack: &mut Vec<String>,
) -> std::result::Result<(), ResolutionError> {
    for reference in references {
        if stack.len() >= 5 {
            return Err(ResolutionError("catalog message nesting too deep".into()));
        }
        let Some(message) = messages.get(reference) else {
            return Err(ResolutionError(format!(
                "catalog message references unknown message {reference:?}"
            )));
        };
        if stack.iter().any(|seen| seen == reference) {
            return Err(ResolutionError(format!(
                "cyclic catalog message reference: {reference}"
            )));
        }
        stack.push(reference.clone());
        let result = visit_refs(&message.references, messages, stack);
        stack.pop();
        result?;
    }
    Ok(())
}
/// Resolve a catalog message (a Fluent pattern: `{ $var }` placeables
/// bound from the bindings, `{ message }` references resolved within
/// the catalog — the default vocabulary plus the host labels, with the
/// reserved `_locale` entry selecting the CLDR plural-category locale).
/// Resolution is the rhoella engine's (metanorma/fluent-min): exact
/// selector matches first, then the CLDR cardinal category of an
/// integer value, then the `*` variant; a missing variable renders its
/// own sigil literal.
pub fn resolve_message(
    value: &str,
    bindings: &Bindings,
) -> std::result::Result<String, ResolutionError> {
    let messages = catalog_messages(bindings.labels)?;
    resolve_message_with(value, bindings, &messages)
}

/// [`resolve_message`] over an already-parsed catalog.
fn resolve_message_with(
    value: &str,
    bindings: &Bindings,
    messages: &HashMap<String, rhoella::Message>,
) -> std::result::Result<String, ResolutionError> {
    let locale = bindings
        .labels
        .get("_locale")
        .cloned()
        .unwrap_or_else(|| "en".into());
    check_catalog(value, messages)?;
    let vars: HashMap<String, String> = [
        ("n", bindings.n.clone().unwrap_or_default()),
        ("pn", bindings.pn.clone().unwrap_or_default()),
        ("parent", bindings.parent.clone().unwrap_or_default()),
        ("self", bindings.self_.clone().unwrap_or_default()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    rhoella::format_with_options(value, &vars, messages, &locale, false)
        .map_err(|err| ResolutionError(format!("catalog resolution failed: {err}")))
}

/// MN 112 "string interpolation": substitutes the placeholders `%n`,
/// `%pn`, `%parent`, `%self`, `%h` and the `{key}` vocabulary tokens in
/// a label template pattern with the bound values (the gem's
/// Runtime::Renderer.render). A `%n`/`%pn`/`%h` placeholder with no
/// value bound is a profile error.
pub fn render(pattern: &str, b: &Bindings) -> std::result::Result<String, ResolutionError> {
    let messages = catalog_messages(b.labels)?;
    render_with_catalog(pattern, b, &messages, None)
}

/// The target placeholder tokens (kaleidl/kaleidl-rs#103): a template
/// reads the label of the element its `target` names. The forms mirror
/// the existing placeholders — `%target` is the target's reference form
/// (as `%parent` is the carrier's global label), `%target_assignment`
/// its assignment form (as `%self` is the element's own assignment),
/// `%target_h` its hierarchical path and `%target_parent` the global
/// label of the target's carrier (the "of Part 2" of a cross-part
/// citation). A rendered token is a marker until the engine's
/// [`Engine::resolve_targets`] substitutes the target's rendered forms
/// once the whole tree is labeled — so forward references resolve.
const TARGET_MARKER_OPEN: char = '\u{1}';
const TARGET_MARKER_SEP: char = '\u{2}';
const TARGET_MARKER_CLOSE: char = '\u{3}';

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum TargetForm {
    Reference,
    Assignment,
    Hierarchical,
    Parent,
}

impl TargetForm {
    fn name(self) -> &'static str {
        match self {
            TargetForm::Reference => "reference",
            TargetForm::Assignment => "assignment",
            TargetForm::Hierarchical => "hierarchical",
            TargetForm::Parent => "parent",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        match name {
            "reference" => Some(TargetForm::Reference),
            "assignment" => Some(TargetForm::Assignment),
            "hierarchical" => Some(TargetForm::Hierarchical),
            "parent" => Some(TargetForm::Parent),
            _ => None,
        }
    }
}

fn has_target_marker(text: &str) -> bool {
    text.as_bytes().contains(&(TARGET_MARKER_OPEN as u8))
}

/// [`render`] over an already-parsed catalog — the engine's render
/// path, which shares one parse across every entry. `target` is the
/// element's `target` id: a `%target…` token renders a marker the
/// engine resolves after the walk.
fn render_with_catalog(
    pattern: &str,
    b: &Bindings,
    messages: &HashMap<String, rhoella::Message>,
    target: Option<&str>,
) -> std::result::Result<String, ResolutionError> {
    const TOKENS: [(&str, &str); 5] = [
        ("%pn", "pn"),
        ("%parent", "parent"),
        ("%self", "self"),
        ("%h", "h"),
        ("%n", "n"),
    ];
    const TARGET_TOKENS: [(&str, TargetForm); 4] = [
        ("%target_assignment", TargetForm::Assignment),
        ("%target_parent", TargetForm::Parent),
        ("%target_h", TargetForm::Hierarchical),
        ("%target", TargetForm::Reference),
    ];
    let mut out = String::new();
    let bytes = pattern.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if let Some((token, key)) = TOKENS
                .iter()
                .find(|(t, _)| pattern[index..].starts_with(*t))
            {
                let value = match *key {
                    "n" => &b.n,
                    "pn" => &b.pn,
                    "h" => &b.h,
                    "parent" => &b.parent,
                    _ => &b.self_,
                };
                match value {
                    Some(v) => out.push_str(v),
                    None => {
                        if *key != "parent" && *key != "self" {
                            return Err(ResolutionError(format!(
                                "template {:?} uses {} but the labeller has no \
                                 parent labeller bound for this element",
                                pattern, token
                            )));
                        }
                    }
                }
                index += token.len();
                continue;
            }
            if let Some((token, form)) = TARGET_TOKENS
                .iter()
                .find(|(t, _)| pattern[index..].starts_with(*t))
            {
                match target {
                    Some(id) => {
                        out.push(TARGET_MARKER_OPEN);
                        out.push_str(form.name());
                        out.push(TARGET_MARKER_SEP);
                        out.push_str(id);
                        out.push(TARGET_MARKER_CLOSE);
                    }
                    None => {
                        return Err(ResolutionError(format!(
                            "template {:?} uses {} but the element has no target",
                            pattern, token
                        )));
                    }
                }
                index += token.len();
                continue;
            }
        }
        if bytes[index] == b'{' {
            if let Some(close) = pattern[index..].find('}') {
                let inner = &pattern[index + 1..index + close];
                if is_vocab_key(inner) {
                    let label = b
                        .labels
                        .get(inner)
                        .map(String::as_str)
                        .or_else(|| label_vocabulary(inner));
                    match label {
                        Some(v) => out.push_str(&resolve_message_with(v, b, messages)?),
                        None => {
                            return Err(ResolutionError(format!(
                                "template {:?} uses {{{}}} but the key is in \
                                 neither the labels dictionary nor the default \
                                 vocabulary",
                                pattern, inner
                            )));
                        }
                    }
                    index += close + 1;
                    continue;
                }
            }
        }
        let ch = pattern[index..].chars().next().expect("valid utf-8");
        out.push(ch);
        index += ch.len_utf8();
    }
    Ok(out)
}

fn positional(zero: u32, number: usize) -> String {
    number
        .to_string()
        .chars()
        .map(|c| {
            let digit = c.to_digit(10).unwrap_or(0);
            // A zero code point whose digits fall outside Unicode (a
            // non-builtin sequence spec) degrades to the ASCII digit
            // instead of panicking.
            zero.checked_add(digit)
                .and_then(char::from_u32)
                .unwrap_or(c)
        })
        .collect()
}

fn additive_json(number: usize, table: &serde_json::Value) -> String {
    let mut out = String::new();
    let mut n = number;
    if let Some(entries) = table.as_array() {
        for entry in entries {
            if let Some(pair) = entry.as_array() {
                let value = pair
                    .first()
                    .and_then(serde_json::Value::as_u64)
                    .unwrap_or(0) as usize;
                if let Some(letters) = pair.get(1).and_then(serde_json::Value::as_str) {
                    while value > 0 && n >= value {
                        out.push_str(letters);
                        n -= value;
                    }
                }
            }
        }
    }
    out
}

/// Bijective (spreadsheet-style) decomposition of a 1-based number
/// into digits of the given radix (the gem's Sequences.digits).
pub fn digits(number: usize, radix: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut n = number;
    while n > 0 {
        n -= 1;
        out.insert(0, (n % radix) + 1);
        n /= radix;
    }
    out
}

fn string_list(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn enclosed_number(
    fmt: &str,
    spec: &serde_json::Value,
    number: usize,
) -> std::result::Result<String, Error> {
    if let Some(ranges) = spec.get("ranges").and_then(serde_json::Value::as_array) {
        for range in ranges {
            let Some(values) = range.as_array() else {
                continue;
            };
            let from = values.first().and_then(serde_json::Value::as_u64);
            let to = values.get(1).and_then(serde_json::Value::as_u64);
            let base = values.get(2).and_then(serde_json::Value::as_u64);
            if let (Some(from), Some(to), Some(base)) = (from, to, base) {
                if number as u64 >= from && number as u64 <= to {
                    let code_point = base as u32 + (number as u64 - from) as u32;
                    return char::from_u32(code_point)
                        .map(|c| c.to_string())
                        .ok_or_else(|| Error::Other(format!("unknown labeling format: {fmt:?}")));
                }
            }
        }
    }
    let fallback = spec
        .get("fallback_format")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("decimal");
    let mut rendered = format_configured(fallback, number)?;
    if let Some(template) = spec
        .get("fallback_template")
        .and_then(serde_json::Value::as_str)
    {
        rendered = template.replace("{value}", &rendered);
    }
    Ok(rendered)
}

fn compound(units: &[String], count: usize, marker: &str, drop_single_unit: bool) -> String {
    let prefix = if count == 1 && drop_single_unit {
        ""
    } else {
        units.get(count).map(String::as_str).unwrap_or("")
    };
    format!("{prefix}{marker}")
}

fn cjk_groups(number: usize) -> Vec<usize> {
    let mut groups = Vec::new();
    let mut rest = number;
    while rest > 0 {
        groups.insert(0, rest % 10_000);
        rest /= 10_000;
    }
    groups
}

fn east_asian(spec: &serde_json::Value, number: usize) -> String {
    let units = string_list(spec.get("units"));
    let markers = [
        spec.get("thousand")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(""),
        spec.get("hundred")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(""),
        spec.get("ten")
            .and_then(serde_json::Value::as_str)
            .unwrap_or(""),
    ];
    let group_markers = string_list(spec.get("groups"));
    let mandatory = spec
        .get("mandatory_unit_on_tens")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let zero_on_empty = spec
        .get("zero_on_empty_position")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let groups = cjk_groups(number);
    let mut out = String::new();
    let mut empty_position = false;
    for (index, &group) in groups.iter().enumerate() {
        if group == 0 {
            continue;
        }
        let group_digits = [group / 1000, group / 100 % 10, group / 10 % 10, group % 10];
        for (position, &digit) in group_digits.iter().enumerate() {
            if digit == 0 {
                if !out.is_empty() {
                    empty_position = true;
                }
                continue;
            }
            if empty_position && zero_on_empty {
                out.push_str(units.first().map(String::as_str).unwrap_or(""));
            }
            empty_position = false;
            if position < 3 {
                out.push_str(&compound(
                    &units,
                    digit,
                    markers[position],
                    position == 2 && !mandatory,
                ));
            } else {
                out.push_str(units.get(digit).map(String::as_str).unwrap_or(""));
            }
        }
        let group_index = groups.len() - index - 1;
        if group_index > 0 && !group_markers.is_empty() {
            let marker_index = (group_index - 1).min(group_markers.len() - 1);
            out.push_str(&group_markers[marker_index]);
        }
    }
    out
}

fn ethiopic(
    number: usize,
    units: &[String],
    tens: &[String],
    hundred: &str,
    ten_thousand: &str,
) -> String {
    if number >= 10_000 {
        return ethiopic_mark(
            number,
            10_000,
            ten_thousand,
            units,
            tens,
            hundred,
            ten_thousand,
        );
    }
    if number >= 100 {
        return ethiopic_mark(number, 100, hundred, units, tens, hundred, ten_thousand);
    }
    let mut out = String::new();
    let t = number / 10;
    if t > 0 {
        out.push_str(tens.get(t - 1).map(String::as_str).unwrap_or(""));
    }
    let o = number % 10;
    if o > 0 {
        out.push_str(units.get(o - 1).map(String::as_str).unwrap_or(""));
    }
    out
}

fn ethiopic_mark(
    number: usize,
    scale: usize,
    mark: &str,
    units: &[String],
    tens: &[String],
    hundred: &str,
    ten_thousand: &str,
) -> String {
    let count = number / scale;
    let mut out = String::new();
    if count > 1 {
        out.push_str(&ethiopic(count, units, tens, hundred, ten_thousand));
    }
    out.push_str(mark);
    let rest = number % scale;
    if rest > 0 {
        out.push_str(&ethiopic(rest, units, tens, hundred, ten_thousand));
    }
    out
}

fn format_configured(fmt: &str, number: usize) -> std::result::Result<String, Error> {
    let spec = builtins()
        .formats
        .get(fmt)
        .ok_or_else(|| Error::Other(format!("unknown labeling format: {fmt:?}")))?;
    let kind = spec
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    match kind {
        "decimal" => Ok(number.to_string()),
        "additive" => {
            let mut out = additive_json(
                number,
                spec.get("table").unwrap_or(&serde_json::Value::Null),
            );
            if spec
                .get("lowercase")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false)
            {
                out = out.to_lowercase();
            }
            Ok(out)
        }
        "bijective_alpha" => {
            let radix = spec
                .get("radix")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(26) as usize;
            let first = spec
                .get("first")
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(65) as u32;
            let out: String = digits(number, radix)
                .iter()
                .filter_map(|d| char::from_u32(first + *d as u32 - 1))
                .collect();
            Ok(out)
        }
        "positional" => {
            let zero = match spec.get("zero").and_then(serde_json::Value::as_u64) {
                Some(value) => u32::try_from(value).map_err(|_| {
                    Error::Other(format!("sequence zero {value} is not a Unicode code point"))
                })?,
                None => 0,
            };
            Ok(positional(zero, number))
        }
        "enclosed" => enclosed_number(fmt, spec, number),
        "cjk" => Ok(east_asian(spec, number)),
        "ethiopic" => {
            let units = string_list(spec.get("units"));
            let tens = string_list(spec.get("tens"));
            let hundred = spec
                .get("hundred_mark")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let ten_thousand = spec
                .get("ten_thousand_mark")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            Ok(ethiopic(number, &units, &tens, hundred, ten_thousand))
        }
        _ => Err(Error::Other(format!("unknown labeling format: {fmt:?}"))),
    }
}

/// Labeling formats: renders a 1-based numeric value in a particular
/// alphanumeric system (MN 112 "labeling format"; the gem's
/// Sequences::Formatters.format). Raises on an unknown format or a
/// non-positive value.
pub fn format_number(fmt: &str, number: usize) -> std::result::Result<String, Error> {
    if number < 1 {
        return Err(Error::Other(format!(
            "sequence value must be positive, got {number}"
        )));
    }
    format_configured(fmt, number)
}

/// The builtin default sequence registry lookup (the gem's
/// Sequences::Registry.lookup): the MN 112 default sequences by instance
/// name, read from the shared builtins.json definitions.
pub fn builtin_sequence(name: &str) -> Option<Instance> {
    let entry = builtins().sequences.get(name)?;
    let instance_type = entry.get("type")?.as_str()?.to_string();
    let properties = entry.get("properties")?.clone();
    Some(Instance {
        name: name.to_string(),
        instance_type,
        properties,
    })
}

/// The built-in default sequence registry's instance names, in the
/// declaration order of builtins.json (MN 112's default sequences) —
/// the sequence list the engine exposes (kaleidl/kaleidl-rs#138).
pub fn builtin_sequence_names() -> Vec<String> {
    builtins().sequences.keys().cloned().collect()
}

/// The base-sequence reference resolver passed to [`sequence_value`]:
/// an instance name mapped to its sequence model.
pub type SequenceLookup<'a> = &'a dyn Fn(&str) -> Option<Instance>;

/// Evaluate a sequence model at a 1-based position (MN 112
/// Sequence#value_for_position; the gem's `Sequences.value_for`).
/// `lookup` resolves NumericSequence base_sequence references; pass
/// None to resolve base sequences against the builtin registry only.
pub fn sequence_value(
    sequence: &Instance,
    position: usize,
    lookup: Option<SequenceLookup<'_>>,
) -> std::result::Result<String, Error> {
    if sequence.instance_type == "NumericSequence" {
        numeric_value(sequence, position, lookup)
    } else {
        character_value(sequence, position)
    }
}

fn numeric_value(
    sequence: &Instance,
    position: usize,
    lookup: Option<SequenceLookup<'_>>,
) -> std::result::Result<String, Error> {
    let initial = sequence
        .properties
        .get("initial_value")
        .and_then(|v| v.as_i64())
        .unwrap_or(1);
    let increment = sequence
        .properties
        .get("increment")
        .and_then(|v| v.as_i64())
        .unwrap_or(1);
    let raw = initial + (position as i64 - 1) * increment;
    let base_name = sequence.ref_("base_sequence");
    if !base_name.is_empty() {
        let base = match lookup {
            Some(lookup) => lookup(&base_name),
            None => builtin_sequence(&base_name),
        }
        .ok_or_else(|| {
            ResolutionError(format!(
                "sequence references undefined base sequence {base_name:?}"
            ))
        })?;
        return sequence_value(&base, raw.max(1) as usize, lookup);
    }
    let fmt = sequence.prop_str("format").unwrap_or("decimal").to_string();
    let cycle_length = sequence
        .properties
        .get("cycle_length")
        .and_then(|v| v.as_u64())
        .filter(|length| *length > 0);
    if let Some(length) = cycle_length {
        let mut out = String::new();
        for digit in digits(raw.max(1) as usize, length as usize) {
            out.push_str(&format_number(&fmt, digit)?);
        }
        return Ok(out);
    }
    format_number(&fmt, raw.max(1) as usize)
}

fn character_value(sequence: &Instance, position: usize) -> std::result::Result<String, Error> {
    let chars: Vec<String> = sequence
        .properties
        .get("characters")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .map(|item| item.as_str().unwrap_or("").to_string())
                .collect()
        })
        .unwrap_or_default();
    if chars.is_empty() {
        return Err(SequenceExhaustedError("sequence has no characters".to_string()).into());
    }
    let pos = position - 1;
    if pos < chars.len() {
        return Ok(chars[pos].clone());
    }
    let size = chars.len();
    let cycle = pos / size;
    let rule = sequence.prop_str("expansion_rule");
    match rule {
        Some("repeat_label") => Ok(chars[pos % size].clone()),
        Some("prepend_prefix") => {
            let prefixes = prefixes_for(sequence, &chars);
            Ok(format!(
                "{}{}",
                prefixes[(cycle - 1) % prefixes.len()],
                chars[pos % size]
            ))
        }
        Some("double_character") => Ok(chars[pos % size].repeat(cycle + 1)),
        Some("append_suffix") => {
            let suffixes = prefixes_for(sequence, &chars);
            Ok(format!(
                "{}{}",
                chars[pos % size],
                suffixes[(cycle - 1) % suffixes.len()]
            ))
        }
        Some("none") | None => Err(SequenceExhaustedError(format!(
            "sequence exhausted at position {} (expansion_rule none)",
            pos + 1
        ))
        .into()),
        Some(other) => Err(Error::Other(format!("unknown expansion_rule: {other:?}"))),
    }
}

fn prefixes_for(sequence: &Instance, chars: &[String]) -> Vec<String> {
    let raw = sequence.properties.get("expansion_prefix");
    let mut prefixes: Vec<String> = match raw {
        Some(serde_json::Value::Array(items)) => items
            .iter()
            .map(|item| item.as_str().unwrap_or("").to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        Some(serde_json::Value::String(s)) if !s.is_empty() => {
            vec![s.clone()]
        }
        _ => Vec::new(),
    };
    if prefixes.is_empty() {
        prefixes = chars.to_vec();
    }
    prefixes
}

/// Wires a loaded Profile into the indexes the engine needs —
/// labellers by context instance and element type, and the
/// labeller-tree ancestor chain used for `%pn` resolution. Mirrors the
/// gem's Runtime::Resolver (indexes hold profile positions; use
/// [`Resolver::labeller`] to dereference).
pub struct Resolver {
    profile: Profile,
    labellers_by_context: HashMap<String, HashMap<String, usize>>,
}

impl Resolver {
    pub fn new(profile: Profile) -> std::result::Result<Self, ResolutionError> {
        if let Some(style) = profile.style() {
            let mut missing: Vec<String> = Vec::new();
            for reference in style.refs("labellers") {
                let identifier = reference.strip_prefix("id:").unwrap_or(&reference);
                if profile.labeller_by_id(identifier).is_none()
                    && profile.labeller(&reference).is_none()
                {
                    missing.push(reference);
                }
            }
            for reference in style.refs("contexts") {
                if profile.context(&reference).is_none() {
                    missing.push(reference);
                }
            }
            for reference in style.refs("templates") {
                if profile.template(&reference).is_none() {
                    missing.push(reference);
                }
            }
            for reference in style.refs("sequences") {
                if profile.sequence(&reference).is_none() && builtin_sequence(&reference).is_none()
                {
                    missing.push(reference);
                }
            }
            if !missing.is_empty() {
                let style_name = style.prop_str("name").unwrap_or(&style.name);
                return Err(ResolutionError(format!(
                    "label style {:?} references undefined instances: {}",
                    style_name,
                    missing.join(", ")
                )));
            }
        }
        let mut labellers_by_context: HashMap<String, HashMap<String, usize>> = HashMap::new();
        for (index, inst) in profile.instances.iter().enumerate() {
            if inst.instance_type != "Labeller" {
                continue;
            }
            let context = inst.ref_("context");
            if context.is_empty() {
                return Err(ResolutionError(format!(
                    "labeller {:?} declares no context",
                    inst.name
                )));
            }
            if profile.context(&context).is_none() {
                return Err(ResolutionError(format!(
                    "labeller {:?} references undefined context {:?}",
                    inst.name, context
                )));
            }
            let element_type = inst.prop_str("type").unwrap_or("").to_string();
            labellers_by_context
                .entry(context)
                .or_default()
                .insert(element_type, index);
        }
        Ok(Resolver {
            profile,
            labellers_by_context,
        })
    }

    /// The `name` attribute of the LabelContext instance `instance_name`
    /// (the gem's `Resolver#context_name`), or None.
    pub fn context_name(&self, instance_name: &str) -> Option<&str> {
        self.profile.context(instance_name)?.prop_str("name")
    }

    /// Instance names of contexts whose `parent` is `instance_name`
    /// (the gem's `Resolver#contexts_with_parent`).
    pub fn contexts_with_parent(&self, instance_name: &str) -> Vec<String> {
        self.profile
            .context_names()
            .into_iter()
            .filter(|name| {
                self.profile
                    .context(name)
                    .map(|context| context.ref_("parent") == instance_name)
                    .unwrap_or(false)
            })
            .map(str::to_string)
            .collect()
    }

    /// Instance names of contexts whose `name` attribute is `etype`
    /// (the gem's `Resolver#contexts_named`).
    pub fn contexts_named(&self, etype: &str) -> Vec<String> {
        self.profile
            .context_names()
            .into_iter()
            .filter(|name| self.context_name(name) == Some(etype))
            .map(str::to_string)
            .collect()
    }

    /// The declared or builtin sequence `name` (the gem's
    /// `Resolver#lookup_sequence`).
    pub fn lookup_sequence(&self, name: &str) -> Option<Instance> {
        self.profile
            .sequence(name)
            .cloned()
            .or_else(|| builtin_sequence(name))
    }

    /// The sequence value at a 1-based position for the sequence
    /// reference `sequence_name` (the gem's `Resolver#sequence_value`);
    /// None when the reference is blank, a Resolution error when the
    /// sequence is undefined.
    pub fn sequence_value(
        &self,
        sequence_name: &str,
        position: usize,
    ) -> std::result::Result<Option<String>, Error> {
        if sequence_name.is_empty() {
            return Ok(None);
        }
        let Some(sequence) = self.lookup_sequence(sequence_name) else {
            return Err(Error::Resolution(ResolutionError(format!(
                "undefined sequence: {sequence_name:?}"
            ))));
        };
        let lookup = |name: &str| self.lookup_sequence(name);
        crate::sequence_value(&sequence, position, Some(&lookup)).map(Some)
    }

    /// Whether `labeller_name` is a strict descendant of
    /// `ancestor_name` in the labeller tree (the gem's
    /// `Resolver#descendant_labeller?`).
    pub fn descendant_labeller(&self, ancestor_name: &str, labeller_name: &str) -> bool {
        labeller_name != ancestor_name
            && self
                .ancestor_chain(labeller_name)
                .iter()
                .any(|name| name == ancestor_name)
    }

    /// The parent labeller instance name of `labeller` (the gem's
    /// `Resolver#parent_labeller_name`), or None.
    pub fn parent_labeller_name(&self, labeller: &Instance) -> Option<String> {
        let parent = labeller.ref_("parent");
        if parent.is_empty() {
            None
        } else {
            Some(parent)
        }
    }

    /// The labeller bound to `context` (a context instance name) for
    /// elements of `etype`, as its profile index.
    pub fn labeller_index_for_context(&self, context: &str, etype: &str) -> Option<usize> {
        self.labellers_by_context.get(context)?.get(etype).copied()
    }

    /// The labeller instance at the given profile index.
    pub fn labeller(&self, index: usize) -> &Instance {
        &self.profile.instances[index]
    }

    /// The self-inclusive ancestor chain of the given labeller instance
    /// name: the labeller itself followed by its parent, grandparent,
    /// ... in the labeller tree.
    pub fn ancestor_chain(&self, labeller_name: &str) -> Vec<String> {
        let mut chain = vec![labeller_name.to_string()];
        let mut seen = std::collections::HashSet::from([labeller_name.to_string()]);
        let mut current = labeller_name.to_string();
        while let Some(index) = self.profile.index_of(&current) {
            let parent = self.profile.instances[index].ref_("parent");
            if parent.is_empty() || !seen.insert(parent.clone()) {
                break;
            }
            chain.push(parent.clone());
            current = parent;
        }
        chain
    }

    /// The profile the resolver indexes.
    pub fn profile(&self) -> &Profile {
        &self.profile
    }
}

/// The rendered forms of one plan entry after target resolution:
/// local, global and anchor (kaleidl/kaleidl-rs#136).
type RenderedForms = (Option<String>, Option<String>, Option<String>);

struct Entry {
    element_addr: usize,
    element_id: String,
    etype: String,
    labeller_index: usize,
    labeller_name: String,
    labeller_id: Option<String>,
    carrier_entry: Option<usize>,
    /// The element's `target` id — the element whose label the
    /// `%target…` placeholders render (kaleidl/kaleidl-rs#103).
    target: Option<String>,
    position: Option<usize>,
    raw_value: Option<String>,
    parent_hier: Option<String>,
    hierarchical: Option<String>,
    local: Option<String>,
    global: Option<String>,
    /// The labeller-chain parent entry (`find_parent_entry`'s result),
    /// so a replay can recompute `parent_hier` without the tree.
    parent_entry: Option<usize>,
    /// The hierarchical separator the entry was joined with.
    separator: String,
    /// The entry's counter key, built once at plan time (the maps are
    /// keyed by it; a replay looks it up without rebuilding).
    counter_key: String,
    /// The rendered anchor before target resolution and uniqueness
    /// suffixing (kaleidl/kaleidl-rs#136); None when the labeller
    /// declares no `anchor` or the pattern renders empty.
    anchor_base: Option<String>,
    /// The element's final anchor — unique per document, `-2`/`-3`/...
    /// suffixed on collision; None when the element has no anchor.
    anchor: Option<String>,
}

struct Frame {
    /// The element's address (the carrier identity): the pointer for a
    /// real element, the snapshot's recorded address for an ancestor
    /// replayed by `relabel`.
    addr: usize,
    declared: Option<String>,
    entry: Option<usize>,
}

/// A mirror of the labeled tree: every node's address and the field the
/// walk reads off ancestors (the declared context), keyed by child-index
/// path — what `relabel` splices into (kaleidl/kaleidl-rs#91).
#[derive(Clone)]
struct Snapshot {
    addr: usize,
    context: Option<String>,
    children: Vec<Snapshot>,
}

impl Snapshot {
    fn new(element: &Element) -> Self {
        Snapshot {
            addr: element as *const Element as usize,
            context: element.context.clone(),
            children: element.children.iter().map(Snapshot::new).collect(),
        }
    }
}

/// A saved state of a completed labeling run (kaleidl/kaleidl-rs#91):
/// the plan keyed by element path, the tree mirror `relabel` splices
/// into, and the counter state at the end. Obtained from
/// [`Engine::checkpoint`] after `label` (or `relabel`); the engine keeps
/// the same state internally, so a relabel needs no explicit checkpoint.
#[derive(Clone)]
pub struct Checkpoint {
    paths: Vec<Vec<usize>>,
    counts: HashMap<String, usize>,
    totals: HashMap<String, usize>,
    root: Snapshot,
}

impl Checkpoint {
    /// The element path of every plan entry, in document order.
    pub fn paths(&self) -> &[Vec<usize>] {
        &self.paths
    }

    /// The counter state at the end of the run: elements per counter key.
    pub fn counts(&self) -> &HashMap<String, usize> {
        &self.counts
    }

    /// The counter state at the end of the run: last position per key.
    pub fn totals(&self) -> &HashMap<String, usize> {
        &self.totals
    }

    /// The declared context of the node at `path` in the labeled tree.
    pub fn context_at(&self, path: &[usize]) -> Option<&str> {
        let mut node = &self.root;
        for &index in path {
            node = node.children.get(index)?;
        }
        node.context.as_deref()
    }
}

/// Evaluate a label-context condition against the total count of
/// like-labeled elements in the same context (MN 112
/// LabelContextCondition#evaluate): `element_count_gt`,
/// `element_count_eq` and `element_count_lt` over the threshold. An
/// unknown condition type raises — as the reference does — since a
/// silently-false condition would pick the wrong template.
pub fn condition_holds(
    condition: &serde_json::Value,
    total: usize,
) -> std::result::Result<bool, Error> {
    let kind = condition.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let threshold = condition
        .get("threshold")
        .and_then(|v| v.as_i64())
        .unwrap_or(0);
    let total = total as i64;
    match kind {
        "element_count_gt" => Ok(total > threshold),
        "element_count_eq" => Ok(total == threshold),
        "element_count_lt" => Ok(total < threshold),
        other => Err(Error::Other(format!(
            "unknown label context condition type: {other:?}"
        ))),
    }
}

fn join_hierarchical(
    parent_hier: &Option<String>,
    raw: &Option<String>,
    separator: &str,
) -> Option<String> {
    match (parent_hier, raw) {
        (Some(hier), None) => Some(hier.clone()),
        (None, raw) => raw.clone(),
        (Some(hier), Some(raw)) => Some(format!("{hier}{separator}{raw}")),
    }
}

pub struct Engine {
    resolved: Resolver,
    labels_input: HashMap<String, String>,
    plan: Vec<Entry>,
    /// The paths of the plan entries (parallel to `plan`) — set by `label`,
    /// spliced by `relabel` (kaleidl/kaleidl-rs#91).
    paths: Vec<Vec<usize>>,
    /// The tree mirror `relabel` splices into; `None` before `label`.
    snapshot: Option<Snapshot>,
    /// The last position taken per counter key (an all-digit explicit
    /// number moves it, so the next sibling follows on from it).
    totals: HashMap<String, usize>,
    /// Elements labeled per counter key, explicit numbers included:
    /// what the template conditions count.
    counts: HashMap<String, usize>,
    result: Result,
    pub labels: HashMap<String, Label>,
    /// The host label catalog parsed once per engine (kaleidl/kaleidl-rs#96):
    /// `{key}` tokens resolved it per token per element before, which
    /// rebuilt and re-parsed the whole vocabulary each time. The labels
    /// input is fixed for the engine's life, so the parse is shared by
    /// every render, across `label` calls.
    catalog: Option<std::sync::Arc<HashMap<String, rhoella::Message>>>,
}

/// What [`Engine::new`] accepts as its profile input: a loaded
/// [`Profile`] (wrapped in a [`Resolver`] with validation) or an
/// existing [`Resolver`] — the gem's Engine.new accepts either.
pub trait IntoResolver {
    fn into_resolver(self) -> std::result::Result<Resolver, ResolutionError>;
}

impl IntoResolver for Profile {
    fn into_resolver(self) -> std::result::Result<Resolver, ResolutionError> {
        Resolver::new(self)
    }
}

impl IntoResolver for Resolver {
    fn into_resolver(self) -> std::result::Result<Resolver, ResolutionError> {
        Ok(self)
    }
}

impl Engine {
    pub fn new<R: IntoResolver>(
        profile: R,
        labels: HashMap<String, String>,
    ) -> std::result::Result<Self, Error> {
        Ok(Engine {
            resolved: profile.into_resolver()?,
            labels_input: labels,
            plan: Vec::new(),
            paths: Vec::new(),
            snapshot: None,
            totals: HashMap::new(),
            counts: HashMap::new(),
            result: Result::new(),
            labels: HashMap::new(),
            catalog: None,
        })
    }

    /// The parsed label catalog, built on first use and shared.
    fn catalog(
        &mut self,
    ) -> std::result::Result<std::sync::Arc<HashMap<String, rhoella::Message>>, Error> {
        if let Some(catalog) = &self.catalog {
            return Ok(std::sync::Arc::clone(catalog));
        }
        let catalog = std::sync::Arc::new(catalog_messages(&self.labels_input)?);
        self.catalog = Some(std::sync::Arc::clone(&catalog));
        Ok(catalog)
    }

    /// The resolver indexing the profile (the gem's `resolved` reader).
    pub fn resolved(&self) -> &Resolver {
        &self.resolved
    }

    /// The output of the labeling run (the gem's `result` reader):
    /// the labels in document order with lookup by element identity.
    /// The id-keyed [`Engine::labels`] map stays available alongside.
    pub fn result(&self) -> &Result {
        &self.result
    }

    pub fn label(&mut self, tree: &Element) -> std::result::Result<&mut Self, Error> {
        self.plan = Vec::new();
        self.paths = Vec::new();
        self.totals = HashMap::new();
        self.counts = HashMap::new();
        self.result = Result::new();
        self.labels = HashMap::new();
        self.snapshot = Some(Snapshot::new(tree));
        let mut ancestors: Vec<Frame> = Vec::new();
        let mut path: Vec<usize> = Vec::new();
        self.walk(tree, &mut ancestors, &mut path)?;
        self.render()?;
        Ok(self)
    }

    /// Labels `tree` without failing the whole run on a per-element
    /// error (kaleidl/kaleidl-rs#136). The plan is the one [`Engine::label`]
    /// walks; a failure while planning is the report's single error
    /// (naming no element, the result empty). Otherwise each element
    /// renders independently: a failing element is recorded as a
    /// [`LabelError`] and omitted from the result, and rendering
    /// continues for every other element. Errors are in document/plan
    /// order; with no errors the result equals [`Engine::label`]'s.
    pub fn label_report(&mut self, tree: &Element) -> LabelReport {
        self.plan = Vec::new();
        self.paths = Vec::new();
        self.totals = HashMap::new();
        self.counts = HashMap::new();
        self.result = Result::new();
        self.labels = HashMap::new();
        self.snapshot = Some(Snapshot::new(tree));
        let mut ancestors: Vec<Frame> = Vec::new();
        let mut path: Vec<usize> = Vec::new();
        if let Err(error) = self.walk(tree, &mut ancestors, &mut path) {
            self.plan.clear();
            self.paths.clear();
            self.counts.clear();
            self.totals.clear();
            let result = Result::new();
            self.result = result.clone();
            self.labels.clear();
            return LabelReport {
                result,
                errors: vec![LabelError {
                    element: None,
                    code: diagnostics::code_for_error(&error).to_string(),
                    message: error.to_string(),
                }],
            };
        }

        // 1. Render every plan entry independently.
        let mut failed = vec![false; self.plan.len()];
        let mut errors: Vec<(usize, LabelError)> = Vec::new();
        for (i, failed_flag) in failed.iter_mut().enumerate() {
            if let Err(error) = self.render_entry(i) {
                *failed_flag = true;
                let element = Some(self.plan[i].element_id.clone()).filter(|id| !id.is_empty());
                errors.push((i, Self::label_error(element, &error)));
                let entry = &mut self.plan[i];
                entry.local = None;
                entry.global = None;
                entry.anchor_base = None;
                entry.anchor = None;
            }
        }

        // 2. Resolve target references over the entries that rendered —
        //    a target that failed to render is omitted from the map, so
        //    an element depending on it fails the same way.
        self.resolve_targets_report(&mut failed, &mut errors);

        // 3. Anchors are unique across the elements that succeeded.
        Self::assign_anchors(&mut self.plan);
        self.rebuild_result();

        errors.sort_by_key(|(index, _)| *index);
        LabelReport {
            result: self.result.clone(),
            errors: errors.into_iter().map(|(_, error)| error).collect(),
        }
    }

    /// The [`LabelError`] for a per-element failure, naming the element
    /// by id when it has one.
    fn label_error(element: Option<String>, error: &Error) -> LabelError {
        LabelError {
            element,
            code: diagnostics::code_for_error(error).to_string(),
            message: error.to_string(),
        }
    }

    fn walk(
        &mut self,
        element: &Element,
        ancestors: &mut Vec<Frame>,
        path: &mut Vec<usize>,
    ) -> std::result::Result<(), Error> {
        let own = self.resolve_own_label(element, ancestors);
        let mut frame = Frame {
            addr: element as *const Element as usize,
            declared: element.context.clone(),
            entry: None,
        };
        if let Some((labeller_index, _context_name, carrier_addr)) = own {
            frame.entry =
                Some(self.plan_element(element, labeller_index, carrier_addr, ancestors, path)?);
        }
        ancestors.push(frame);
        for (index, child) in element.children.iter().enumerate() {
            path.push(index);
            self.walk(child, ancestors, path)?;
            path.pop();
        }
        ancestors.pop();
        Ok(())
    }

    fn resolve_own_label(
        &self,
        element: &Element,
        ancestors: &[Frame],
    ) -> Option<(usize, String, usize)> {
        if let Some(context) = element.context.as_deref() {
            if let Some(index) = self
                .resolved
                .labeller_index_for_context(context, &element.etype)
            {
                return Some((
                    index,
                    context.to_string(),
                    element as *const Element as usize,
                ));
            }
        }
        for frame in ancestors.iter().rev() {
            let Some(declared) = frame.declared.as_deref() else {
                continue;
            };
            if let Some(index) = self
                .resolved
                .labeller_index_for_context(declared, &element.etype)
            {
                return Some((index, declared.to_string(), frame.addr));
            }
        }
        None
    }

    fn plan_element(
        &mut self,
        element: &Element,
        labeller_index: usize,
        carrier_object_id: usize,
        ancestors: &[Frame],
        path: &[usize],
    ) -> std::result::Result<usize, Error> {
        let element_addr = element as *const Element as usize;
        // A self-associated element (it declares its own context) is its
        // own scope instance: `%parent` resolves to its own label.
        let scope_entry: Option<usize> = if element.context.is_some() {
            None
        } else {
            ancestors
                .iter()
                .rev()
                .find(|f| f.declared.is_some())
                .and_then(|f| f.entry)
        };
        let parent = self.find_parent_entry(labeller_index, ancestors)?;
        let parent_hier = parent.and_then(|index| self.plan[index].hierarchical.clone());
        // MN 112 Labeller#hierarchical_separator: the separator written
        // after the parent entry's labeller value in the hierarchical
        // path (default "."). A lettered-part labeller declares " ".
        // This labeller's own `parent_separator` overrides it, so an
        // asset can join "1-1" under a clause whose subclauses stay "1.1".
        let hierarchical_separator = self
            .resolved
            .labeller(labeller_index)
            .prop_str("parent_separator")
            .or_else(|| {
                parent.and_then(|index| {
                    self.resolved
                        .labeller(self.plan[index].labeller_index)
                        .prop_str("hierarchical_separator")
                })
            })
            .unwrap_or(".")
            .to_string();
        let labeller_name = self.resolved.labeller(labeller_index).name.clone();
        let labeller_id = self
            .resolved
            .labeller(labeller_index)
            .prop_str("id")
            .map(str::to_string);
        let sequence_ref = self.resolved.labeller(labeller_index).ref_("sequence");
        let counter_key =
            Self::counter_key(carrier_object_id, &labeller_name, parent_hier.as_deref());
        let (position, raw_value) = match &element.number {
            Some(number) => {
                self.take_explicit(&counter_key, number);
                (None, Some(number.clone()))
            }
            None => {
                let position = self.increment_counter(&counter_key);
                (Some(position), self.sequence_raw(&sequence_ref, position)?)
            }
        };
        let hierarchical = join_hierarchical(&parent_hier, &raw_value, &hierarchical_separator);
        let entry = Entry {
            element_addr,
            element_id: element.id.clone(),
            etype: element.etype.clone(),
            labeller_index,
            labeller_name,
            labeller_id,
            carrier_entry: scope_entry,
            target: element.target.clone(),
            position,
            raw_value,
            parent_hier,
            hierarchical,
            local: None,
            global: None,
            parent_entry: parent,
            separator: hierarchical_separator,
            counter_key,
            anchor_base: None,
            anchor: None,
        };
        self.plan.push(entry);
        self.paths.push(path.to_vec());
        let entry_index = self.plan.len() - 1;
        if element.context.is_some() {
            self.plan[entry_index].carrier_entry = Some(entry_index);
        }
        Ok(entry_index)
    }

    fn find_parent_entry(
        &self,
        labeller_index: usize,
        ancestors: &[Frame],
    ) -> std::result::Result<Option<usize>, Error> {
        let labeller = self.resolved.labeller(labeller_index);
        let parent_name = labeller.ref_("parent");
        if parent_name.is_empty() {
            return Ok(None);
        }
        let parent_index = self
            .resolved
            .profile
            .index_of(&parent_name)
            .ok_or_else(|| {
                ResolutionError(format!(
                    "labeller {:?} references undefined parent labeller {:?}",
                    labeller.name, parent_name
                ))
            })?;
        let chain = self.resolved.ancestor_chain(&labeller.name);
        for frame in ancestors.iter().rev() {
            let Some(entry_index) = frame.entry else {
                continue;
            };
            if chain.contains(&self.plan[entry_index].labeller_name) {
                return Ok(Some(entry_index));
            }
        }
        let parent_type = self
            .resolved
            .profile
            .instance(parent_index)
            .prop_str("type")
            .unwrap_or("")
            .to_string();
        for frame in ancestors.iter().rev() {
            let Some(entry_index) = frame.entry else {
                continue;
            };
            if self.plan[entry_index].etype == parent_type {
                return Ok(Some(entry_index));
            }
        }
        Ok(None)
    }

    fn counter_key(
        carrier_object_id: usize,
        labeller_name: &str,
        parent_hier: Option<&str>,
    ) -> String {
        format!(
            "{carrier_object_id}\0{labeller_name}\0{}",
            parent_hier.unwrap_or("")
        )
    }

    fn increment_counter(&mut self, key: &str) -> usize {
        increment_counter_key(&mut self.counts, &mut self.totals, key)
    }

    /// An element with an explicit number takes no sequence position. An
    /// all-digit number ("0", "5") becomes the counter's position, so
    /// the next sibling follows on from it, as an author numbering by
    /// hand expects; any other number ("3bis", "A.1") leaves the
    /// counter where it was.
    fn take_explicit(&mut self, key: &str, number: &str) {
        take_explicit_key(&mut self.counts, &mut self.totals, key, number);
    }

    fn sequence_raw(
        &self,
        sequence_ref: &str,
        position: usize,
    ) -> std::result::Result<Option<String>, Error> {
        if sequence_ref.is_empty() {
            return Ok(None);
        }
        let sequence = self.lookup_sequence(sequence_ref)?;
        Ok(Some(sequence_value(
            &sequence,
            position,
            Some(&|name| self.lookup_sequence(name).ok()),
        )?))
    }

    fn lookup_sequence(&self, name: &str) -> std::result::Result<Instance, Error> {
        if let Some(index) = self.resolved.profile.index_of(name) {
            let instance = self.resolved.profile.instance(index);
            if instance.instance_type == "NumericSequence"
                || instance.instance_type == "CharacterSequence"
            {
                return Ok(instance.clone());
            }
        }
        builtin_sequence(name)
            .ok_or_else(|| ResolutionError(format!("undefined sequence: {name:?}")))
            .map_err(Error::from)
    }

    fn select_template(
        &self,
        template_refs: &[String],
        total: usize,
    ) -> std::result::Result<Option<usize>, Error> {
        let indices: Vec<usize> = template_refs
            .iter()
            .filter_map(|name| self.resolved.profile.index_of(name))
            .collect();
        for index in &indices {
            if let Some(condition) = self.resolved.profile.instance(*index).condition() {
                if condition_holds(condition, total)? {
                    return Ok(Some(*index));
                }
            }
        }
        Ok(indices
            .iter()
            .find(|index| {
                self.resolved
                    .profile
                    .instance(**index)
                    .condition()
                    .is_none()
            })
            .or(indices.first())
            .copied())
    }

    fn render(&mut self) -> std::result::Result<(), Error> {
        for i in 0..self.plan.len() {
            self.render_entry(i)?;
        }
        self.resolve_targets()?;
        Self::assign_anchors(&mut self.plan);
        self.rebuild_result();
        Ok(())
    }

    /// Substitutes the `%target…` markers (kaleidl/kaleidl-rs#103) from
    /// the completed label map: an id lookup over the labeled elements
    /// (the same map `labels_by_element_id` exposes), so a forward
    /// reference — the target labeled later in the walk — and a
    /// reference across a collection's parts resolve the same way. A
    /// target whose own label carries a marker resolves recursively; a
    /// cycle is an error.
    fn resolve_targets(&mut self) -> std::result::Result<(), Error> {
        let has_markers = self.plan.iter().any(|entry| {
            entry.local.as_deref().is_some_and(has_target_marker)
                || entry.global.as_deref().is_some_and(has_target_marker)
                || entry.anchor_base.as_deref().is_some_and(has_target_marker)
        });
        if !has_markers {
            return Ok(());
        }
        let mut by_id: HashMap<String, usize> = HashMap::new();
        for (index, entry) in self.plan.iter().enumerate() {
            if !entry.element_id.is_empty() {
                by_id.insert(entry.element_id.clone(), index);
            }
        }
        let local: Vec<Option<String>> = self.plan.iter().map(|e| e.local.clone()).collect();
        let global: Vec<Option<String>> = self.plan.iter().map(|e| e.global.clone()).collect();
        let anchor: Vec<Option<String>> = self.plan.iter().map(|e| e.anchor_base.clone()).collect();
        let hierarchical: Vec<Option<String>> =
            self.plan.iter().map(|e| e.hierarchical.clone()).collect();
        let carrier: Vec<Option<usize>> = self.plan.iter().map(|e| e.carrier_entry).collect();
        let mut resolved: Vec<RenderedForms> = Vec::with_capacity(self.plan.len());
        {
            let mut resolver = TargetResolver {
                by_id,
                local: &local,
                global: &global,
                hierarchical: &hierarchical,
                carrier: &carrier,
                cache: HashMap::new(),
                stack: Vec::new(),
            };
            for index in 0..self.plan.len() {
                let local_text = match &local[index] {
                    Some(text) if has_target_marker(text) => Some(resolver.expand(text)?),
                    other => other.clone(),
                };
                let global_text = match &global[index] {
                    Some(text) if has_target_marker(text) => Some(resolver.expand(text)?),
                    other => other.clone(),
                };
                let anchor_text = match &anchor[index] {
                    Some(text) if has_target_marker(text) => Some(resolver.expand(text)?),
                    other => other.clone(),
                };
                resolved.push((local_text, global_text, anchor_text));
            }
        }
        for (index, (local_text, global_text, anchor_text)) in resolved.into_iter().enumerate() {
            self.plan[index].local = local_text;
            self.plan[index].global = global_text;
            self.plan[index].anchor_base = anchor_text;
        }
        Ok(())
    }

    /// The error-tolerant counterpart of [`Engine::resolve_targets`]
    /// (kaleidl/kaleidl-rs#136): expands the `%target…` markers of the
    /// entries that rendered, recording a failure per entry (in `errors`,
    /// keyed by plan index) instead of aborting the run. A failed entry
    /// is omitted from the id map, so an element whose template depends
    /// on it fails the same way — iterated to a fixed point, since a
    /// newly failed element in turn fails its dependents.
    fn resolve_targets_report(
        &mut self,
        failed: &mut [bool],
        errors: &mut Vec<(usize, LabelError)>,
    ) {
        let local: Vec<Option<String>> = self.plan.iter().map(|e| e.local.clone()).collect();
        let global: Vec<Option<String>> = self.plan.iter().map(|e| e.global.clone()).collect();
        let anchor: Vec<Option<String>> = self.plan.iter().map(|e| e.anchor_base.clone()).collect();
        let hierarchical: Vec<Option<String>> =
            self.plan.iter().map(|e| e.hierarchical.clone()).collect();
        let carrier: Vec<Option<usize>> = self.plan.iter().map(|e| e.carrier_entry).collect();
        let has_markers = (0..self.plan.len()).any(|index| {
            !failed[index]
                && [&local[index], &global[index], &anchor[index]]
                    .iter()
                    .any(|value| value.as_deref().is_some_and(has_target_marker))
        });
        if !has_markers {
            return;
        }
        let mut outcomes: Vec<Option<RenderedForms>> = vec![None; self.plan.len()];
        loop {
            let by_id: HashMap<String, usize> = self
                .plan
                .iter()
                .enumerate()
                .filter(|(index, entry)| !failed[*index] && !entry.element_id.is_empty())
                .map(|(index, entry)| (entry.element_id.clone(), index))
                .collect();
            let mut fresh_failures: Vec<(usize, Error)> = Vec::new();
            let mut successes: Vec<(usize, RenderedForms)> = Vec::new();
            {
                let mut resolver = TargetResolver {
                    by_id,
                    local: &local,
                    global: &global,
                    hierarchical: &hierarchical,
                    carrier: &carrier,
                    cache: HashMap::new(),
                    stack: Vec::new(),
                };
                for index in 0..self.plan.len() {
                    if failed[index] {
                        continue;
                    }
                    let attempt: std::result::Result<RenderedForms, Error> = (|| {
                        let local_text = match &local[index] {
                            Some(text) if has_target_marker(text) => Some(resolver.expand(text)?),
                            other => other.clone(),
                        };
                        let global_text = match &global[index] {
                            Some(text) if has_target_marker(text) => Some(resolver.expand(text)?),
                            other => other.clone(),
                        };
                        let anchor_text = match &anchor[index] {
                            Some(text) if has_target_marker(text) => Some(resolver.expand(text)?),
                            other => other.clone(),
                        };
                        Ok((local_text, global_text, anchor_text))
                    })(
                    );
                    match attempt {
                        Ok((local_text, global_text, anchor_text)) => {
                            successes.push((index, (local_text, global_text, anchor_text)));
                        }
                        Err(error) => {
                            failed[index] = true;
                            outcomes[index] = None;
                            fresh_failures.push((index, error));
                        }
                    }
                }
            }
            for (index, forms) in successes {
                outcomes[index] = Some(forms);
            }
            if fresh_failures.is_empty() {
                break;
            }
            for (index, error) in fresh_failures {
                let element = Some(self.plan[index].element_id.clone()).filter(|id| !id.is_empty());
                errors.push((index, Self::label_error(element, &error)));
            }
        }
        for index in 0..self.plan.len() {
            let entry = &mut self.plan[index];
            if failed[index] {
                entry.local = None;
                entry.global = None;
                entry.anchor_base = None;
                entry.anchor = None;
            } else if let Some((local_text, global_text, anchor_text)) = outcomes[index].take() {
                entry.local = local_text;
                entry.global = global_text;
                entry.anchor_base = anchor_text;
            }
        }
    }

    /// Assigns every entry's final anchor in plan (document) order
    /// (kaleidl/kaleidl-rs#136): the first occurrence of a rendered
    /// anchor keeps it; a collision takes `base-2`, `base-3`, ... until
    /// an unused string is found. Entries without a rendered label (a
    /// report's failed elements) take none.
    fn assign_anchors(plan: &mut [Entry]) {
        let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
        for entry in plan.iter_mut() {
            entry.anchor = None;
            if entry.local.is_none() || entry.global.is_none() {
                continue;
            }
            let Some(base) = entry.anchor_base.clone() else {
                continue;
            };
            if base.is_empty() {
                continue;
            }
            let anchor = if used.insert(base.clone()) {
                base
            } else {
                let mut suffix = 2usize;
                loop {
                    let candidate = format!("{base}-{suffix}");
                    if used.insert(candidate.clone()) {
                        break candidate;
                    }
                    suffix += 1;
                }
            };
            entry.anchor = Some(anchor);
        }
    }

    /// Renders one plan entry: selects its templates by the final count
    /// of its counter key and fills `local` / `global`; returns whether
    /// either rendered form changed.
    fn render_entry(&mut self, i: usize) -> std::result::Result<bool, Error> {
        let (labeller_index, labeller_name, parent_hier, counter_key, target) = {
            let entry = &self.plan[i];
            (
                entry.labeller_index,
                entry.labeller_name.clone(),
                entry.parent_hier.clone(),
                entry.counter_key.clone(),
                entry.target.clone(),
            )
        };
        let total = self.counts.get(counter_key.as_str()).copied().unwrap_or(1);
        let catalog = self.catalog()?;
        let labeller = self.resolved.labeller(labeller_index);
        let template_refs = labeller.refs("template");
        let anchor_pattern = labeller.prop_str("anchor").map(str::to_string);
        let Some(local_template) = self.select_template(&template_refs, total)? else {
            return Err(ResolutionError(format!(
                "labeller {:?} has no label template",
                labeller_name
            ))
            .into());
        };
        let carrier_global = self.plan[i]
            .carrier_entry
            .and_then(|index| self.plan[index].global.clone());
        let local_pattern = self.resolved.profile.instance(local_template).pattern();
        let bindings = Bindings {
            n: self.plan[i].raw_value.clone(),
            pn: parent_hier.clone(),
            h: self.plan[i].hierarchical.clone(),
            parent: carrier_global.clone(),
            self_: None,
            labels: &self.labels_input,
        };
        let local = render_with_catalog(&local_pattern, &bindings, &catalog, target.as_deref())?;
        // The anchor (kaleidl/kaleidl-rs#136): rendered after the local
        // label, with the local template's bindings and `self` bound to
        // the element's rendered local label; an empty render assigns no
        // anchor.
        let anchor_base = match anchor_pattern.as_deref() {
            Some(pattern) => {
                let bindings = Bindings {
                    n: self.plan[i].raw_value.clone(),
                    pn: parent_hier.clone(),
                    h: self.plan[i].hierarchical.clone(),
                    parent: carrier_global.clone(),
                    self_: Some(local.clone()),
                    labels: &self.labels_input,
                };
                let rendered =
                    render_with_catalog(pattern, &bindings, &catalog, target.as_deref())?;
                if rendered.is_empty() {
                    None
                } else {
                    Some(rendered)
                }
            }
            None => None,
        };
        let global_refs = labeller.refs("global_template");
        let global = if global_refs.is_empty() {
            local.clone()
        } else {
            let global_template = self
                .select_template(&global_refs, total)?
                .expect("global templates non-empty");
            let global_pattern = self.resolved.profile.instance(global_template).pattern();
            let bindings = Bindings {
                self_: Some(local.clone()),
                ..bindings
            };
            render_with_catalog(&global_pattern, &bindings, &catalog, target.as_deref())?
        };
        let entry = &mut self.plan[i];
        // Whether a rendered form moved — what a relabel's `%parent`
        // propagation asks.
        let changed = entry.local.as_deref() != Some(local.as_str())
            || entry.global.as_deref() != Some(global.as_str());
        entry.local = Some(local);
        entry.global = Some(global);
        entry.anchor_base = anchor_base;
        Ok(changed)
    }

    /// Rebuilds the outputs after a relabel, reusing the previous ones
    /// (kaleidl/kaleidl-rs#91): an entry that did not render again keeps
    /// its Label object — moved out of the old entries — so only the
    /// labels that moved are built anew, and the id-keyed maps drop the
    /// removed entries' ids and insert the moved ones.
    fn rebuild_result_reusing(
        plan: &[Entry],
        rendered: &[bool],
        old_index: impl Fn(usize) -> Option<usize>,
        removed_ids: &[String],
        old_result: Result,
        old_labels: HashMap<String, Label>,
    ) -> (Result, HashMap<String, Label>) {
        let mut entries: Vec<Label> = Vec::with_capacity(plan.len());
        let mut by_element: HashMap<usize, usize> = HashMap::with_capacity(plan.len());
        let mut by_element_id = old_result.by_element_id;
        let mut labels = old_labels;
        for id in removed_ids {
            by_element_id.remove(id.as_str());
            labels.remove(id.as_str());
        }
        let mut old_entries: Vec<Option<Label>> =
            old_result.entries.into_iter().map(Some).collect();
        // The ids the entries rendered again inserted: an unchanged entry
        // that shares one of those ids inserts after them, so the later
        // entry in document order wins as in a full rebuild.
        let mut touched: Vec<String> = Vec::new();
        for (i, entry) in plan.iter().enumerate() {
            by_element.insert(entry.element_addr, i);
            let kept = if rendered[i] {
                None
            } else {
                old_index(i)
                    .and_then(|j| old_entries.get_mut(j))
                    .and_then(Option::take)
                    // An unchanged entry whose anchor moved (a collision
                    // shifted) is built anew so the result matches a
                    // fresh label, anchors included.
                    .filter(|label| label.anchor == entry.anchor)
            };
            match kept {
                Some(label) => {
                    if !entry.element_id.is_empty()
                        && touched.iter().any(|id| id == &entry.element_id)
                    {
                        by_element_id.insert(entry.element_id.clone(), label.clone());
                        labels.insert(entry.element_id.clone(), label.clone());
                    }
                    entries.push(label);
                }
                None => {
                    let label = Label {
                        value: entry.local.clone().unwrap_or_default(),
                        reference: entry.global.clone().unwrap_or_default(),
                        hierarchical: entry.hierarchical.clone(),
                        sequence_value: entry.raw_value.clone(),
                        position: entry.position,
                        labeller_id: entry.labeller_id.clone(),
                        content_element: if entry.element_id.is_empty() {
                            None
                        } else {
                            Some(entry.element_id.clone())
                        },
                        anchor: entry.anchor.clone(),
                    };
                    if !entry.element_id.is_empty() {
                        touched.push(entry.element_id.clone());
                        by_element_id.insert(entry.element_id.clone(), label.clone());
                        labels.insert(entry.element_id.clone(), label.clone());
                    }
                    entries.push(label);
                }
            }
        }
        let anchors_by_element_id = anchors_from_entries(&entries);
        (
            Result {
                entries,
                by_element,
                by_element_id,
                anchors_by_element_id,
            },
            labels,
        )
    }

    /// Rebuilds the run's outputs — the document-order result and the
    /// id-keyed map — from the rendered plan entries.
    fn rebuild_result(&mut self) {
        self.result = Result::new();
        self.labels = HashMap::new();
        for entry in &self.plan {
            let (Some(local), Some(global)) = (entry.local.clone(), entry.global.clone()) else {
                continue;
            };
            let label = Label {
                value: local.clone(),
                reference: global.clone(),
                hierarchical: entry.hierarchical.clone(),
                sequence_value: entry.raw_value.clone(),
                position: entry.position,
                labeller_id: entry.labeller_id.clone(),
                content_element: if entry.element_id.is_empty() {
                    None
                } else {
                    Some(entry.element_id.clone())
                },
                anchor: entry.anchor.clone(),
            };
            self.result
                .add_for(entry.element_addr, &entry.element_id, label);
            if !entry.element_id.is_empty() {
                self.labels.insert(
                    entry.element_id.clone(),
                    Label {
                        value: local,
                        reference: global,
                        hierarchical: entry.hierarchical.clone(),
                        sequence_value: entry.raw_value.clone(),
                        position: entry.position,
                        labeller_id: entry.labeller_id.clone(),
                        content_element: Some(entry.element_id.clone()),
                        anchor: entry.anchor.clone(),
                    },
                );
            }
        }
    }

    /// The checkpoint of the last labeling run: the plan keyed by
    /// element path, the tree mirror and the counter state at the end
    /// (kaleidl/kaleidl-rs#91). `None` before the first `label`.
    pub fn checkpoint(&self) -> Option<Checkpoint> {
        self.snapshot.as_ref().map(|root| Checkpoint {
            paths: self.paths.clone(),
            counts: self.counts.clone(),
            totals: self.totals.clone(),
            root: root.clone(),
        })
    }

    /// Relabels one replaced subtree from the checkpoint the last
    /// `label` (or `relabel`) left (kaleidl/kaleidl-rs#91).
    ///
    /// `path` is the child-index path of the replaced element from the
    /// tree root (`[1, 0]` is the first child of the root's second
    /// child), `subtree` its new content. The rest of the tree is not
    /// walked again: the subtree is planned from the counters as they
    /// stood at its entry, the counters are replayed over the entries
    /// after it, and only the entries whose counters, hierarchical path,
    /// carrier label or key count changed are rendered again. The result
    /// is the same as a full [`Engine::label`] of the edited tree.
    pub fn relabel(
        &mut self,
        path: &[usize],
        subtree: &Element,
    ) -> std::result::Result<&mut Self, Error> {
        if self.snapshot.is_none() {
            return Err(Error::Other(
                "relabel requires a completed label()".to_string(),
            ));
        }

        // 1. The ancestor frames, from the snapshot at `path`; a path the
        //    labeled tree does not have is an error.
        let mut ancestors: Vec<Frame> = Vec::new();
        {
            let root = self.snapshot.as_ref().expect("snapshot checked above");
            let mut node = root;
            let mut prefix: Vec<usize> = Vec::new();
            for &index in path {
                let entry = self.paths.binary_search(&prefix).ok();
                ancestors.push(Frame {
                    addr: node.addr,
                    declared: node.context.clone(),
                    entry,
                });
                node = node.children.get(index).ok_or_else(|| {
                    Error::Other(format!("relabel path {path:?} is not in the labeled tree"))
                })?;
                prefix.push(index);
            }
        }

        // 2. The plan range the replaced subtree occupies: the entries
        //    whose path has `path` as a prefix (contiguous — the plan is
        //    in document order, which is the lexicographic path order).
        let inside = |p: &[usize]| p.len() >= path.len() && p[..path.len()] == *path;
        let start = self
            .paths
            .partition_point(|p| !inside(p.as_slice()) && p.as_slice() < path);
        let end = start
            + self.paths[start..]
                .iter()
                .take_while(|p| inside(p.as_slice()))
                .count();
        let old_range_len = end - start;

        // 3. The counter state at the subtree's entry (the entries before
        //    it replayed), and the final counts before the edit, to tell
        //    which entries' template conditions move.
        let mut pre_counts = HashMap::new();
        let mut pre_totals = HashMap::new();
        replay_counters(&self.plan[..start], &mut pre_counts, &mut pre_totals);
        let old_final_counts = self.counts.clone();
        // 4. Walk the new subtree from the state before the old one. The
        //    new entries append to the plan (and to `paths`); the
        //    ancestors' indices into the plan are below `start`, so they
        //    stay valid.
        self.counts = pre_counts;
        self.totals = pre_totals;
        let old_plan_len = self.plan.len();
        {
            let mut sub_path: Vec<usize> = path.to_vec();
            self.walk(subtree, &mut ancestors, &mut sub_path)?;
        }
        let added = self.plan.len() - old_plan_len;

        // 5. Splice the new entries over the old range and remap the
        //    entry indices the entries carry. The previous outputs are
        //    taken whole: an entry that did not render again keeps its
        //    Label object (step 8).
        let removed_ids: Vec<String> = self.plan[start..end]
            .iter()
            .filter(|entry| !entry.element_id.is_empty())
            .map(|entry| entry.element_id.clone())
            .collect();
        let old_result = std::mem::take(&mut self.result);
        let old_labels = std::mem::take(&mut self.labels);
        let new_entries: Vec<Entry> = self.plan.split_off(old_plan_len);
        let new_paths: Vec<Vec<usize>> = self.paths.split_off(old_plan_len);
        self.plan.splice(start..end, new_entries);
        self.paths.splice(start..end, new_paths);
        let remap = |i: usize| -> Option<usize> {
            if i < start {
                Some(i)
            } else if i < old_plan_len {
                if i < end {
                    None
                } else {
                    Some(i - old_range_len + added)
                }
            } else {
                Some(start + (i - old_plan_len))
            }
        };
        for entry in &mut self.plan {
            entry.carrier_entry = entry.carrier_entry.and_then(remap);
            entry.parent_entry = entry.parent_entry.and_then(remap);
        }

        // 6. Replay the counters over the entries after the subtree:
        //    positions, raw values and hierarchical paths that moved are
        //    recomputed; an entry whose data did not move keeps all of it
        //    (nothing is rebuilt for it).
        let mut needs_render = vec![false; self.plan.len()];
        for flag in needs_render.iter_mut().take(start + added).skip(start) {
            *flag = true;
        }
        for (i, flag) in needs_render.iter_mut().enumerate().skip(start + added) {
            let entry = &self.plan[i];
            let parent_same = match entry.parent_entry {
                None => entry.parent_hier.is_none(),
                Some(pi) => self.plan[pi].hierarchical.as_deref() == entry.parent_hier.as_deref(),
            };
            let mut moved = !parent_same;
            let mut new_position = self.plan[i].position;
            let mut new_raw: Option<String> = None;
            let mut raw_moved = false;
            if self.plan[i].position.is_some() {
                let position = increment_counter_key(
                    &mut self.counts,
                    &mut self.totals,
                    self.plan[i].counter_key.as_str(),
                );
                // The sequence value is a function of the position: an
                // unchanged position keeps the value it was rendered with.
                if Some(position) != self.plan[i].position {
                    moved = true;
                    new_position = Some(position);
                    let sequence_ref = self
                        .resolved
                        .labeller(self.plan[i].labeller_index)
                        .ref_("sequence");
                    new_raw = self.sequence_raw(&sequence_ref, position)?;
                    raw_moved = true;
                }
            } else if let Some(number) = self.plan[i].raw_value.as_deref() {
                take_explicit_key(
                    &mut self.counts,
                    &mut self.totals,
                    self.plan[i].counter_key.as_str(),
                    number,
                );
            }
            if !moved {
                continue;
            }
            // The parent path as it stands now — None included, which a
            // moved entry must take too.
            let new_parent_hier = if parent_same {
                self.plan[i].parent_hier.clone()
            } else {
                self.plan[i]
                    .parent_entry
                    .and_then(|pi| self.plan[pi].hierarchical.clone())
            };
            let entry = &mut self.plan[i];
            entry.parent_hier = new_parent_hier;
            entry.position = new_position;
            if raw_moved {
                entry.raw_value = new_raw;
            }
            entry.hierarchical =
                join_hierarchical(&entry.parent_hier, &entry.raw_value, &entry.separator);
            *flag = true;
        }

        // 7. Any entry whose counter key's final count changed (the
        //    template conditions select by the final count) renders again
        //    too — the entries before the subtree included.
        for (i, flag) in needs_render.iter_mut().enumerate() {
            if *flag {
                continue;
            }
            let key = self.plan[i].counter_key.as_str();
            if old_final_counts.get(key) != self.counts.get(key) {
                *flag = true;
            }
        }

        // 8. Render the affected entries; an entry whose carrier's label
        //    changed renders again as well (its `%parent` moved).
        let mut changed_carriers: Vec<usize> = Vec::new();
        loop {
            for (i, flag) in needs_render.iter().enumerate() {
                if *flag && self.render_entry(i)? {
                    changed_carriers.push(i);
                }
            }
            let mut propagated = false;
            for &j in &changed_carriers {
                for (i, flag) in needs_render.iter_mut().enumerate() {
                    if !*flag && self.plan[i].carrier_entry == Some(j) {
                        *flag = true;
                        propagated = true;
                    }
                }
            }
            changed_carriers.clear();
            if !propagated {
                break;
            }
        }
        // A target reference (`%target…`, kaleidl/kaleidl-rs#103) resolves
        // against the whole label map: a target elsewhere in the tree
        // may have moved in the replay. With any target in the plan,
        // render the whole plan again and rebuild, so every reference
        // is re-resolved; the incremental reuse is skipped.
        if self.plan.iter().any(|entry| entry.target.is_some()) {
            self.render()?;
            let replacement = Snapshot::new(subtree);
            if let Some(root) = self.snapshot.as_mut() {
                splice_snapshot(root, path, replacement)?;
            }
            return Ok(self);
        }
        // Anchors depend on document order (collision suffixing), so the
        // whole plan is assigned anew; an unchanged entry whose anchor
        // moved is rebuilt when the result is assembled below.
        Self::assign_anchors(&mut self.plan);
        let old_index = |i: usize| -> Option<usize> {
            if i < start {
                Some(i)
            } else if i < start + added {
                None
            } else {
                Some(i - added + old_range_len)
            }
        };
        let (result, labels) = Self::rebuild_result_reusing(
            &self.plan,
            &needs_render,
            old_index,
            &removed_ids,
            old_result,
            old_labels,
        );
        self.result = result;
        self.labels = labels;

        // 9. Splice the subtree into the snapshot for the next relabel.
        let replacement = Snapshot::new(subtree);
        if let Some(root) = self.snapshot.as_mut() {
            splice_snapshot(root, path, replacement)?;
        }
        Ok(self)
    }
}

/// Expands the `%target…` markers of one labeling run against the
/// plan's label map (kaleidl/kaleidl-rs#103): a marker names a target
/// element id and a label form; the form resolves recursively so a
/// target that is itself a reference resolves too. `stack` holds the
/// (entry, form) pair being expanded for cycle detection, `cache` the
/// forms already expanded.
struct TargetResolver<'a> {
    by_id: HashMap<String, usize>,
    local: &'a [Option<String>],
    global: &'a [Option<String>],
    hierarchical: &'a [Option<String>],
    carrier: &'a [Option<usize>],
    cache: HashMap<(usize, TargetForm), String>,
    stack: Vec<(usize, TargetForm)>,
}

impl TargetResolver<'_> {
    fn expand(&mut self, text: &str) -> std::result::Result<String, Error> {
        if !has_target_marker(text) {
            return Ok(text.to_string());
        }
        let mut out = String::with_capacity(text.len());
        let mut rest = text;
        while let Some(at) = rest.find(TARGET_MARKER_OPEN) {
            out.push_str(&rest[..at]);
            let after = &rest[at + TARGET_MARKER_OPEN.len_utf8()..];
            let sep = after.find(TARGET_MARKER_SEP).ok_or_else(|| {
                Error::Other("malformed target marker in a rendered label".to_string())
            })?;
            let form = TargetForm::from_name(&after[..sep]).ok_or_else(|| {
                Error::Other("malformed target marker in a rendered label".to_string())
            })?;
            let after_sep = &after[sep + TARGET_MARKER_SEP.len_utf8()..];
            let close = after_sep.find(TARGET_MARKER_CLOSE).ok_or_else(|| {
                Error::Other("malformed target marker in a rendered label".to_string())
            })?;
            let id = &after_sep[..close];
            out.push_str(&self.value(id, form)?);
            rest = &after_sep[close + TARGET_MARKER_CLOSE.len_utf8()..];
        }
        out.push_str(rest);
        Ok(out)
    }

    fn value(&mut self, id: &str, form: TargetForm) -> std::result::Result<String, Error> {
        let Some(&index) = self.by_id.get(id) else {
            return Err(ResolutionError(format!(
                "target reference names no labeled element: {id:?}"
            ))
            .into());
        };
        let key = (index, form);
        if let Some(value) = self.cache.get(&key) {
            return Ok(value.clone());
        }
        if self.stack.contains(&key) {
            return Err(
                ResolutionError(format!("cyclic target reference through element {id:?}")).into(),
            );
        }
        let raw: String = match form {
            TargetForm::Reference => self.global[index].clone().unwrap_or_default(),
            TargetForm::Assignment => self.local[index].clone().unwrap_or_default(),
            TargetForm::Hierarchical => match self.hierarchical[index].clone() {
                Some(hierarchical) => hierarchical,
                None => {
                    return Err(ResolutionError(format!(
                        "template uses %target_h but the target element {id:?} has no \
                         hierarchical label"
                    ))
                    .into());
                }
            },
            TargetForm::Parent => match self.carrier[index] {
                Some(carrier) => self.global[carrier].clone().unwrap_or_default(),
                None => String::new(),
            },
        };
        self.stack.push(key);
        let expanded = self.expand(&raw);
        self.stack.pop();
        let expanded = expanded?;
        self.cache.insert(key, expanded.clone());
        Ok(expanded)
    }
}

/// Replays the counter steps of `entries` — what the walk did to
/// `counts` and `totals` — so a relabel can rebuild the state at any
/// point of the plan.
fn replay_counters(
    entries: &[Entry],
    counts: &mut HashMap<String, usize>,
    totals: &mut HashMap<String, usize>,
) {
    for entry in entries {
        let key = entry.counter_key.as_str();
        match counts.get_mut(key) {
            Some(n) => *n += 1,
            None => {
                counts.insert(key.to_string(), 1);
            }
        }
        if entry.position.is_some() {
            match totals.get_mut(key) {
                Some(n) => *n += 1,
                None => {
                    totals.insert(key.to_string(), 1);
                }
            }
        } else if let Some(raw) = entry.raw_value.as_deref() {
            if !raw.is_empty() && raw.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(position) = raw.parse::<usize>() {
                    totals.insert(key.to_string(), position);
                }
            }
        }
    }
}

/// One more element under `key`: its count moves, and it takes the next
/// position.
fn increment_counter_key(
    counts: &mut HashMap<String, usize>,
    totals: &mut HashMap<String, usize>,
    key: &str,
) -> usize {
    match counts.get_mut(key) {
        Some(n) => *n += 1,
        None => {
            counts.insert(key.to_string(), 1);
        }
    }
    match totals.get_mut(key) {
        Some(n) => {
            *n += 1;
            *n
        }
        None => {
            totals.insert(key.to_string(), 1);
            1
        }
    }
}

/// One more explicit-numbered element under `key`: its count moves, and
/// an all-digit number becomes the counter's position.
fn take_explicit_key(
    counts: &mut HashMap<String, usize>,
    totals: &mut HashMap<String, usize>,
    key: &str,
    number: &str,
) {
    match counts.get_mut(key) {
        Some(n) => *n += 1,
        None => {
            counts.insert(key.to_string(), 1);
        }
    }
    if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
        if let Ok(position) = number.parse::<usize>() {
            totals.insert(key.to_string(), position);
        }
    }
}

/// Replaces the snapshot node at `path`; a path the snapshot does not
/// have is an error.
fn splice_snapshot(
    node: &mut Snapshot,
    path: &[usize],
    replacement: Snapshot,
) -> std::result::Result<(), Error> {
    match path.split_first() {
        None => {
            *node = replacement;
            Ok(())
        }
        Some((&index, rest)) => {
            let child = node.children.get_mut(index).ok_or_else(|| {
                Error::Other(format!("relabel path {path:?} is not in the labeled tree"))
            })?;
            splice_snapshot(child, rest, replacement)
        }
    }
}

/// A stateful labeling session (kaleidl/kaleidl-rs#91): an [`Engine`]
/// plus the tree it labeled, kept alive so [`Session::relabel`] can
/// splice a replacement subtree in and hand back the labels of the
/// edited tree.
///
/// The plan and the snapshot key elements by address, so the trees a
/// session labels must outlive every later relabel: [`Session::label`]
/// boxes the tree and each [`Session::relabel`] boxes its replacement.
/// The bindings drive this type so a caller (an editor, a playground)
/// never has to keep the Rust tree alive itself.
pub struct Session {
    engine: Engine,
    root: Box<Element>,
    // Each replacement stays boxed: the plan keys its elements by
    // address, so they must not move.
    #[allow(clippy::vec_box)]
    edits: Vec<Box<Element>>,
}

impl Session {
    /// Labels `tree` with `profile` (and the optional host label
    /// catalog) and keeps the tree alive for later relabels.
    pub fn label(
        profile: Profile,
        labels: HashMap<String, String>,
        tree: Element,
    ) -> std::result::Result<Self, Error> {
        let root = Box::new(tree);
        let mut engine = Engine::new(profile, labels)?;
        engine.label(&root)?;
        Ok(Session {
            engine,
            root,
            edits: Vec::new(),
        })
    }

    /// Relabels the subtree at `path` (child-index path from the root)
    /// with `subtree` — [`Engine::relabel`] — keeping the replacement
    /// alive for the rest of the session.
    pub fn relabel(&mut self, path: &[usize], subtree: Element) -> std::result::Result<(), Error> {
        let boxed = Box::new(subtree);
        self.engine.relabel(path, &boxed)?;
        self.edits.push(boxed);
        Ok(())
    }

    /// The engine of the last labeling run.
    pub fn engine(&self) -> &Engine {
        &self.engine
    }

    /// The result of the last labeling run (or relabel).
    pub fn result(&self) -> &Result {
        self.engine.result()
    }

    /// The tree as it was given to [`Session::label`] (relabels
    /// replace subtrees in the engine's snapshot, not here).
    pub fn tree(&self) -> &Element {
        &self.root
    }
}
