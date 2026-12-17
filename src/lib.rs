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

pub mod lml;

pub use lml::{
    load_lml, load_lml_file, profile_from_lml_tree, LmlError, LML_ARTIFACT,
    LML_ARTIFACT_CHECKSUM,
};

use serde::Deserialize;
use std::collections::HashMap;

/// Loads a LADL profile from a file path, dispatching on the file
/// extension: `.yaml`/`.yml` (case-insensitive) parse through serde_yaml,
/// any other extension parses as the LML realization through the
/// [`crate::lml`] path. MN 112 "Label style realizations" defines both
/// as equally valid — equivalent realizations derive the same instance
/// data. Mirrors `Kaleidl.load_profile` /
/// `Kaleidl::ProfileLoader.load_file`.
pub fn load_profile(path: &str) -> std::result::Result<Profile, Error> {
    let extension = std::path::Path::new(path)
        .extension()
        .and_then(std::ffi::OsStr::to_str)
        .map(|ext| ext.to_ascii_lowercase());
    match extension.as_deref() {
        Some("yaml") | Some("yml") => load_yaml_file(path),
        _ => load_lml_file(path).map_err(Error::from),
    }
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

/// The schema value of an `mn112/1` YAML profile realization.
pub const PROFILE_SCHEMA: &str = "mn112/1";

/// The instance model types a profile realization may declare (the MN
/// 112 core models plus the host-facing ContentElement and Label).
const PROFILE_INSTANCE_TYPES: [&str; 8] = [
    "LabelStyle",
    "LabelContext",
    "Labeller",
    "LabelTemplate",
    "NumericSequence",
    "CharacterSequence",
    "ContentElement",
    "Label",
];

fn parse_failure(message: impl Into<String>) -> Error {
    Error::Parse(ParseError(message.into()))
}

fn mapping_get<'a>(
    map: &'a serde_yaml::Mapping,
    key: &str,
) -> Option<&'a serde_yaml::Value> {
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
    if schema != PROFILE_SCHEMA {
        return Err(parse_failure(format!(
            "unsupported schema {schema:?}; expected {PROFILE_SCHEMA:?}"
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
                let parsed = serde_json::Number::from_f64(float).ok_or_else(|| {
                    parse_failure("non-finite number in profile")
                })?;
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

/// MN 112 "Validation" forbids YAML aliases. serde_yaml resolves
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
                    .map(|next| {
                        next.is_ascii_alphanumeric() || *next == '_' || *next == '-'
                    })
                    .unwrap_or(false);
                let node_start = matches!(
                    prev_sig,
                    None | Some(':')
                        | Some('-')
                        | Some('[')
                        | Some('{')
                        | Some(',')
                        | Some('?')
                );
                if next_is_name && node_start {
                    return Err(parse_failure(
                        "aliases are not allowed in a realization",
                    ));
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
        if !seen.insert(instance.name.as_str())
            && !repeated.contains(&instance.name.as_str())
        {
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
        if !PROFILE_INSTANCE_TYPES.contains(&instance.instance_type.as_str()) {
            return Err(parse_failure(format!(
                "instance {:?} realizes unknown model {:?}",
                instance.name, instance.instance_type
            )));
        }
    }
    let declared: std::collections::HashSet<&str> =
        instances.iter().map(|instance| instance.name.as_str()).collect();
    for instance in instances {
        let mut refs = Vec::new();
        collect_refs(&instance.properties, &instance.name, &mut refs)?;
        for reference in refs {
            if declared.contains(reference.as_str())
                || builtin_sequence(&reference).is_some()
            {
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

#[derive(Debug, Clone, PartialEq, Deserialize)]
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

#[derive(Debug, Clone, Deserialize)]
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
            .find(|instance| {
                instance.instance_type == instance_type && instance.name == name
            })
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
        self.instances
            .iter()
            .find(|instance| {
                instance.instance_type == "Labeller"
                    && instance.prop_str("id") == Some(id)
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
        self.insert(element as *const Element as usize, element.id.clone(), label);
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
        self.label_for(element).map(|label| label.reference.as_str())
    }

    /// Labels keyed by the content element id (the gem's
    /// `labels_by_element_id`; elements without an id are omitted).
    pub fn labels_by_element_id(&self) -> &HashMap<String, Label> {
        &self.by_element_id
    }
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
/// types are the `source` of each variant.
#[derive(Debug)]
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

/// The English label vocabulary backing `{key}` tokens (the gem's
/// Runtime::Defaults::LABEL_VOCABULARY) — the isodoc i18n key set;
/// hosts supply language tables through `Engine::new`.
pub const LABEL_VOCABULARY: &[(&str, &str)] = &[
    ("clause", "Clause"),
    ("subclause", "Clause"),
    ("annex", "Annex"),
    ("appendix", "Appendix"),
    ("section", "Section"),
    ("figure", "Figure"),
    ("table", "Table"),
    ("formula", "Formula"),
    ("inequality", "Inequality"),
    ("note", "NOTE"),
    ("note_xref", "NOTE"),
    ("note_to_entry", "Note { $n } to entry"),
    ("note_to_entry_xref", "{ $parent }, Note { $n } to entry"),
    ("example", "EXAMPLE"),
    ("example_xref", "EXAMPLE"),
    ("termexample", "EXAMPLE"),
    ("list", "List"),
    ("introduction", "Introduction"),
    ("norm_annex", "normative"),
    ("inform_annex", "informative"),
];

pub fn label_vocabulary(key: &str) -> Option<&'static str> {
    LABEL_VOCABULARY
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

/// The default vocabulary as an owned id → pattern map.
fn label_vocabulary_pairs() -> HashMap<String, String> {
    LABEL_VOCABULARY
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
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
pub fn resolve_message(value: &str, bindings: &Bindings) -> std::result::Result<String, ResolutionError> {
    let locale = bindings
        .labels
        .get("_locale")
        .cloned()
        .unwrap_or_else(|| "en".into());
    let messages = catalog_messages(bindings.labels)?;
    check_catalog(value, &messages)?;
    let vars: HashMap<String, String> = [
        ("n", bindings.n.clone().unwrap_or_default()),
        ("pn", bindings.pn.clone().unwrap_or_default()),
        ("parent", bindings.parent.clone().unwrap_or_default()),
        ("self", bindings.self_.clone().unwrap_or_default()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    rhoella::format_with_options(value, &vars, &messages, &locale, false)
        .map_err(|err| ResolutionError(format!("catalog resolution failed: {err}")))
}

/// MN 112 "string interpolation": substitutes the placeholders `%n`,
/// `%pn`, `%parent`, `%self`, `%h` and the `{key}` vocabulary tokens in
/// a label template pattern with the bound values (the gem's
/// Runtime::Renderer.render). A `%n`/`%pn`/`%h` placeholder with no
/// value bound is a profile error.
pub fn render(pattern: &str, b: &Bindings) -> std::result::Result<String, ResolutionError> {
    const TOKENS: [(&str, &str); 5] = [
        ("%pn", "pn"),
        ("%parent", "parent"),
        ("%self", "self"),
        ("%h", "h"),
        ("%n", "n"),
    ];
    let mut out = String::new();
    let bytes = pattern.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' {
            if let Some((token, key)) =
                TOKENS.iter().find(|(t, _)| pattern[index..].starts_with(*t))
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
                        Some(v) => out.push_str(&resolve_message(v, b)?),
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

fn alpha_upper(n: usize) -> String {
    digits(n, 26)
        .iter()
        .map(|d| (64 + *d as u8) as char)
        .collect()
}

// The positional numeral systems are digit mappings of the decimal
// positional system (MN 112 "Positional numeral systems (extended)"):
// each carries the same compounding behavior as the decimal digits and
// differs only in the code point its zero sits at — Arabic-Indic
// U+0660, Thai U+0E50, Devanagari U+0966, Bengali U+09E6, Khmer
// U+17E0, Lao U+0ED0, Myanmar U+1040 and the extended Arabic-Indic
// digits U+06F0.
fn positional(zero: u32, number: usize) -> String {
    number
        .to_string()
        .chars()
        .map(|c| {
            let digit = c.to_digit(10).unwrap_or(0);
            char::from_u32(zero + digit).expect("a digit code point")
        })
        .collect()
}

const ROMAN: [(usize, &str); 13] = [
    (1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"),
    (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"),
    (5, "V"), (4, "IV"), (1, "I"),
];

/// The greedy descending additive algorithm — the Roman-numeral
/// algorithm, shared by every additive letter-numeral tradition: the
/// largest table value not above the remainder is emitted and
/// subtracted. A value above the table's largest entry therefore repeats
/// that entry (4000 = MMMM), which is how the traditions without a mark
/// above their top letter extend.
fn additive(number: usize, table: &[(usize, &str)]) -> String {
    let mut out = String::new();
    let mut n = number;
    for (value, letters) in table {
        while n >= *value {
            out.push_str(letters);
            n -= *value;
        }
    }
    out
}

fn roman_full(number: usize) -> String {
    additive(number, &ROMAN)
}

// The Armenian letter-numeral tradition (MN 112 "Letter-numeral
// traditions"), descending: units Ա–Թ (1–9, U+0531–U+0539), decades
// Ժ–Ղ (10–90, U+053A–U+0542), hundreds Ճ–Ջ (100–900, U+0543–U+054B) and
// thousands Ռ onwards (1000–9000, U+054C–U+0554). Additive with no
// subtractive forms — ԺԱ = 11 — as in CLDR's `%armenian-upper` rules.
const ARMENIAN: [(usize, &str); 36] = [
    (9000, "Ք"), (8000, "Փ"), (7000, "Ւ"), (6000, "Ց"), (5000, "Ր"),
    (4000, "Տ"), (3000, "Վ"), (2000, "Ս"), (1000, "Ռ"),
    (900, "Ջ"), (800, "Պ"), (700, "Չ"), (600, "Ո"), (500, "Շ"),
    (400, "Ն"), (300, "Յ"), (200, "Մ"), (100, "Ճ"),
    (90, "Ղ"), (80, "Ձ"), (70, "Հ"), (60, "Կ"), (50, "Ծ"),
    (40, "Խ"), (30, "Լ"), (20, "Ի"), (10, "Ժ"),
    (9, "Թ"), (8, "Ը"), (7, "Է"), (6, "Զ"), (5, "Ե"),
    (4, "Դ"), (3, "Գ"), (2, "Բ"), (1, "Ա"),
];

// The Georgian letter-numeral tradition, descending. Unlike Armenian the
// numeral alphabet is not the modern letter order — it runs through the
// archaic letters ჱ (8), ჲ (60), ჴ (7000) and ჵ (10000) — so the values
// are spelled out one by one (CLDR's `%georgian` rules; the Mkhedruli
// letters carry no numeric property in the UCD).
const GEORGIAN: [(usize, &str); 37] = [
    (10000, "ჵ"), (9000, "ჰ"), (8000, "ჯ"), (7000, "ჴ"), (6000, "ხ"),
    (5000, "ჭ"), (4000, "წ"), (3000, "ძ"), (2000, "ც"), (1000, "ჩ"),
    (900, "შ"), (800, "ყ"), (700, "ღ"), (600, "ქ"), (500, "ფ"),
    (400, "უ"), (300, "ტ"), (200, "ს"), (100, "რ"),
    (90, "ჟ"), (80, "პ"), (70, "ო"), (60, "ჲ"), (50, "ნ"),
    (40, "მ"), (30, "ლ"), (20, "კ"), (10, "ი"),
    (9, "თ"), (8, "ჱ"), (7, "ზ"), (6, "ვ"), (5, "ე"),
    (4, "დ"), (3, "გ"), (2, "ბ"), (1, "ა"),
];

const CYRILLIC_UPPER: [&str; 32] = [
    "А", "Б", "В", "Г", "Д", "Е", "Ж", "З", "И", "Й", "К", "Л", "М", "Н",
    "О", "П", "Р", "С", "Т", "У", "Ф", "Х", "Ц", "Ч", "Ш", "Щ", "Ъ", "Ы",
    "Ь", "Э", "Ю", "Я",
];
const CYRILLIC_LOWER: [&str; 32] = [
    "а", "б", "в", "г", "д", "е", "ж", "з", "и", "й", "к", "л", "м", "н",
    "о", "п", "р", "с", "т", "у", "ф", "х", "ц", "ч", "ш", "щ", "ъ", "ы",
    "ь", "э", "ю", "я",
];
const GREEK_UPPER: [&str; 24] = [
    "Α", "Β", "Γ", "Δ", "Ε", "Ζ", "Η", "Θ", "Ι", "Κ", "Λ", "Μ", "Ν", "Ξ",
    "Ο", "Π", "Ρ", "Σ", "Τ", "Υ", "Φ", "Χ", "Ψ", "Ω",
];
const GREEK_LOWER: [&str; 24] = [
    "α", "β", "γ", "δ", "ε", "ζ", "η", "θ", "ι", "κ", "λ", "μ", "ν", "ξ",
    "ο", "π", "ρ", "σ", "τ", "υ", "φ", "χ", "ψ", "ω",
];
const HEBREW: [&str; 22] = [
    "א", "ב", "ג", "ד", "ה", "ו", "ז", "ח", "ט", "י", "כ", "ל", "מ", "נ",
    "ס", "ע", "פ", "צ", "ק", "ר", "ש", "ת",
];
const KATAKANA_IROHA: [&str; 47] = [
    "イ", "ロ", "ハ", "ニ", "ホ", "ヘ", "ト", "チ", "リ", "ヌ", "ル", "ヲ",
    "ワ", "カ", "ヨ", "タ", "レ", "ソ", "ツ", "ネ", "ナ", "ラ", "ム", "ウ",
    "ヰ", "ノ", "オ", "ク", "ヤ", "マ", "ケ", "フ", "コ", "エ", "テ", "ア",
    "サ", "キ", "ユ", "メ", "ミ", "シ", "ヱ", "ヒ", "モ", "セ", "ス",
];
const KATAKANA: [&str; 46] = [
    "ア", "イ", "ウ", "エ", "オ", "カ", "キ", "ク", "ケ", "コ", "サ", "シ",
    "ス", "セ", "ソ", "タ", "チ", "ツ", "テ", "ト", "ナ", "ニ", "ヌ", "ネ",
    "ノ", "ハ", "ヒ", "フ", "ヘ", "ホ", "マ", "ミ", "ム", "メ", "モ", "ヤ",
    "ユ", "ヨ", "ラ", "リ", "ル", "レ", "ロ", "ワ", "ヲ", "ン",
];
const HANGUL: [&str; 14] = [
    "가", "나", "다", "라", "마", "바", "사", "아", "자", "차", "카", "타",
    "파", "하",
];
const ARABIC_ABJAD: [&str; 28] = [
    "أ", "ب", "ج", "د", "ه", "و", "ز", "ح", "ط", "ي", "ك", "ل", "م", "ن",
    "س", "ع", "ف", "ص", "ق", "ر", "ش", "ت", "ث", "خ", "ذ", "ض", "ظ", "غ",
];

/// One East-Asian compound-numeral grammar: the digit table, the three
/// magnitude markers inside a four-digit group and the markers of the
/// groups beyond it. The Chinese, Japanese and Korean systems and the
/// amendment's two Chinese ledger conventions all compound alike — they
/// differ only in this table.
struct CjkGrammar {
    units: [&'static str; 10],
    ten: &'static str,
    hundred: &'static str,
    thousand: &'static str,
    /// The 10^4 group markers, least significant first — 万, 亿. Above the
    /// last of them the grammar repeats it, as the additive traditions
    /// repeat their largest letter above their tables.
    groups: [&'static str; 2],
    /// The financial-instrument rule: the tens position always carries its
    /// unit, so 10 reads 壹拾 and 110 壹佰壹拾, where the common numerals
    /// drop a lone unit before the tens marker (十, 一百十).
    mandatory_unit_on_tens: bool,
    /// An empty position inside a compound reads 零 — 105 = 壹佰零伍 —
    /// where the common numerals leave it unmarked (一百五).
    zero_on_empty_position: bool,
}

/// The alteration-resistant "ledger" digits (壹, 贰, 叁 …), shared by the
/// two ledger conventions; the common numerals spell the same values
/// 一, 二, 三 ….
const LEDGER_UNITS: [&str; 10] = ["零", "壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"];

const CJK: [(&str, CjkGrammar); 5] = [
    (
        "chinese",
        CjkGrammar {
            units: ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"],
            ten: "十",
            hundred: "百",
            thousand: "千",
            groups: ["万", "亿"],
            mandatory_unit_on_tens: false,
            zero_on_empty_position: false,
        },
    ),
    (
        "japanese",
        CjkGrammar {
            units: ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"],
            ten: "十",
            hundred: "百",
            thousand: "千",
            groups: ["万", "億"],
            mandatory_unit_on_tens: false,
            zero_on_empty_position: false,
        },
    ),
    (
        "korean",
        CjkGrammar {
            units: ["영", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"],
            ten: "십",
            hundred: "백",
            thousand: "천",
            groups: ["만", "억"],
            mandatory_unit_on_tens: false,
            zero_on_empty_position: false,
        },
    ),
    // The alteration-resistant "ledger" numerals (壹, 贰, 叁...) over the
    // same grammar, with the ledger markers 拾, 佰, 仟 (MN 112
    // "Ledger numerals": compounds follow the Chinese numeral grammar).
    // This is the counter form: the tens position drops its lone unit, so
    // 10 reads 拾 and 11 拾壹, as CLDR's zh `%spellout-cardinal-financial`
    // rules it (`10: 拾[>>]`).
    (
        "chinese_ledger",
        CjkGrammar {
            units: LEDGER_UNITS,
            ten: "拾",
            hundred: "佰",
            thousand: "仟",
            groups: ["万", "亿"],
            mandatory_unit_on_tens: false,
            zero_on_empty_position: false,
        },
    ),
    // The financial-instrument form of the same numerals: the tens
    // position carries its unit — 10 壹拾, 11 壹拾壹, 110 壹佰壹拾 — and an
    // empty position reads 零 (105 壹佰零伍), the composition CLDR's zh
    // `%spellout-cardinal` gives the common numerals. The hundreds and
    // thousands never drop their unit, so they take no extra one (100
    // 壹佰, 1000 壹仟).
    (
        "chinese_ledger_financial",
        CjkGrammar {
            units: LEDGER_UNITS,
            ten: "拾",
            hundred: "佰",
            thousand: "仟",
            groups: ["万", "亿"],
            mandatory_unit_on_tens: true,
            zero_on_empty_position: true,
        },
    ),
];

fn cjk_grammar(fmt: &str) -> Option<&'static CjkGrammar> {
    CJK.iter()
        .find(|(name, _)| *name == fmt)
        .map(|(_, grammar)| grammar)
}

// Bijective (spreadsheet-style) decomposition of a 1-based number
// into digits of the given radix (the gem's Sequences.digits).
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

fn compound(units: &[&str; 10], count: usize, marker: &str, drop_single_unit: bool) -> String {
    let prefix = if count == 1 && drop_single_unit {
        ""
    } else {
        units[count]
    };
    format!("{}{}", prefix, marker)
}

/// The number as four-digit groups, most significant first — 12,345,678
/// reads as the groups 1234 and 5678 — the unit the CJK grammars compose.
fn cjk_groups(number: usize) -> Vec<usize> {
    let mut groups = Vec::new();
    let mut rest = number;
    while rest > 0 {
        groups.insert(0, rest % 10_000);
        rest /= 10_000;
    }
    groups
}

/// The marker of the group `index` places above the units: none for the
/// units group, then 万, 亿, and the last marker repeated beyond them.
fn cjk_group_marker(grammar: &CjkGrammar, index: usize) -> &'static str {
    if index == 0 {
        ""
    } else {
        grammar.groups[(index - 1).min(grammar.groups.len() - 1)]
    }
}

fn east_asian(fmt: &str, number: usize) -> String {
    let grammar = cjk_grammar(fmt).expect("known cjk grammar");
    let units = &grammar.units;
    let markers = [grammar.thousand, grammar.hundred, grammar.ten];
    let groups = cjk_groups(number);
    let mut out = String::new();
    // An empty position passed inside the compound: the financial ledger
    // form marks it 零 before the next digit, the common numerals do not.
    let mut empty_position = false;
    for (index, &group) in groups.iter().enumerate() {
        // An entire group left empty is skipped — 壹亿, not 壹亿万.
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
            if empty_position && grammar.zero_on_empty_position {
                out.push_str(units[0]);
            }
            empty_position = false;
            if position < 3 {
                // The hundreds and thousands always carry their unit; the
                // tens position drops a lone one in the common numerals.
                out.push_str(&compound(
                    units,
                    digit,
                    markers[position],
                    position == 2 && !grammar.mandatory_unit_on_tens,
                ));
            } else {
                out.push_str(units[digit]);
            }
        }
        out.push_str(cjk_group_marker(grammar, groups.len() - index - 1));
    }
    out
}

/// Enclosed numerals (MN 112 "Enclosed sequences"): the enclosed forms
/// cover a fixed range and the sequence falls back past it — to the
/// plain decimal for the circled (beyond 50) and parenthesized (beyond
/// 20) forms, and to the Chinese compound numerals for the circled CJK
/// forms (beyond 10).
fn enclosed(code_point: u32) -> String {
    char::from_u32(code_point)
        .expect("an enclosed numeral code point")
        .to_string()
}

/// Circled decimal numbers: ① … ⑳ (U+2460–U+2473), then the extended
/// circled forms ㉑ … ㉟ (U+3251–U+325F) and ㊱ … ㊿ (U+32B1–U+32BF),
/// then plain decimals.
fn circled(number: usize) -> String {
    match number {
        1..=20 => enclosed(0x2460 + (number as u32 - 1)),
        21..=35 => enclosed(0x3251 + (number as u32 - 21)),
        36..=50 => enclosed(0x32B1 + (number as u32 - 36)),
        _ => number.to_string(),
    }
}

/// Decimal numbers in parentheses: ⑴ … ⒇ (U+2474–U+2487), then the
/// plain decimal in ordinary parentheses — (21), (22).
fn parenthesized(number: usize) -> String {
    match number {
        1..=20 => enclosed(0x2474 + (number as u32 - 1)),
        _ => format!("({number})"),
    }
}

/// Circled CJK numerals: ㊀ … ㊉ (U+3280–U+3289), then the plain
/// Chinese compound numerals — 十一, 十二.
fn cjk_circled(number: usize) -> String {
    match number {
        1..=10 => enclosed(0x3280 + (number as u32 - 1)),
        _ => east_asian("chinese", number),
    }
}

// Ethiopic numerals, the huēta tradition (MN 112 "Letter-numeral
// traditions"): units ፩–፱ (U+1369–U+1371), tens ፲–፺ (U+1372–U+137A),
// the hundred mark ፻ (U+137B) and the ten-thousand mark ፼ (U+137C).
// Tens precede units (፲፩ = 11); a mark carries the count before it,
// the bare mark standing for one — ፻ = 100, ፪፻ = 200, ፲፻ = 1000,
// ፼ = 10000 — as in CLDR's `%ethiopic` rules.
fn ethiopic(number: usize) -> String {
    if number >= 10_000 {
        return ethiopic_mark(number, 10_000, '\u{137C}');
    }
    if number >= 100 {
        return ethiopic_mark(number, 100, '\u{137B}');
    }
    let mut out = String::new();
    let tens = number / 10;
    if tens > 0 {
        out.push(ethiopic_digit(0x1372, tens));
    }
    let ones = number % 10;
    if ones > 0 {
        out.push(ethiopic_digit(0x1369, ones));
    }
    out
}

/// The Ethiopic mark composition: the count before `mark` — spelled out
/// again, and omitted when it is one — then the remainder.
fn ethiopic_mark(number: usize, scale: usize, mark: char) -> String {
    let count = number / scale;
    let mut out = String::new();
    if count > 1 {
        out.push_str(&ethiopic(count));
    }
    out.push(mark);
    let rest = number % scale;
    if rest > 0 {
        out.push_str(&ethiopic(rest));
    }
    out
}

fn ethiopic_digit(base: u32, digit: usize) -> char {
    char::from_u32(base + digit as u32 - 1).expect("an Ethiopic numeral code point")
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
    match fmt {
        "decimal" => Ok(number.to_string()),
        "roman_upper" => Ok(roman_full(number)),
        "roman_lower" => Ok(roman_full(number).to_lowercase()),
        "alpha_upper" => Ok(alpha_upper(number)),
        "alpha_lower" => Ok(alpha_upper(number).to_lowercase()),
        "arabic_indic" => Ok(positional(0x0660, number)),
        "thai" => Ok(positional(0x0E50, number)),
        "devanagari" => Ok(positional(0x0966, number)),
        "bengali" => Ok(positional(0x09E6, number)),
        "khmer" => Ok(positional(0x17E0, number)),
        "lao" => Ok(positional(0x0ED0, number)),
        "myanmar" => Ok(positional(0x1040, number)),
        "extended_arabic" => Ok(positional(0x06F0, number)),
        "circled" => Ok(circled(number)),
        "parenthesized" => Ok(parenthesized(number)),
        "cjk_circled" => Ok(cjk_circled(number)),
        "armenian" => Ok(additive(number, &ARMENIAN)),
        "georgian" => Ok(additive(number, &GEORGIAN)),
        "ethiopic" => Ok(ethiopic(number)),
        "chinese" | "japanese" | "korean" | "chinese_ledger" | "chinese_ledger_financial" => {
            Ok(east_asian(fmt, number))
        }
        other => Err(Error::Other(format!(
            "unknown labeling format: {other:?}"
        ))),
    }
}

fn numeric_spec(fmt: &str) -> (&'static str, serde_json::Value) {
    (
        "NumericSequence",
        serde_json::json!({"initial_value": 1, "increment": 1, "format": fmt}),
    )
}

fn char_sequence_spec(characters: Vec<String>) -> (&'static str, serde_json::Value) {
    (
        "CharacterSequence",
        serde_json::json!({"characters": characters, "expansion_rule": "prepend_prefix"}),
    )
}

// The default sequences required of a LADL-compliant runtime (MN 112
// "NumericSequence"); built fresh on each lookup.
/// The builtin default sequence registry lookup (the gem's
/// Sequences::Registry.lookup): the thirty MN 112 default sequences
/// by instance name, built fresh on each lookup. Fifteen come from the
/// published spec; the enclosed, positional, letter-numeral and ledger
/// families from its sequences amendment.
pub fn builtin_sequence(name: &str) -> Option<Instance> {
    let (instance_type, properties) = match name {
        "DecimalNumericSequence" => numeric_spec("decimal"),
        "ArabicNumericSequence" => numeric_spec("arabic_indic"),
        "ArabicIndicNumericSequence" => (
            "NumericSequence",
            serde_json::json!({
                "initial_value": 1, "increment": 1,
                "format": "arabic_indic", "char_direction": "rtl"
            }),
        ),
        "RomanUpperNumericSequence" => numeric_spec("roman_upper"),
        "RomanLowerNumericSequence" => numeric_spec("roman_lower"),
        "AlphaUpperNumericSequence" => numeric_spec("alpha_upper"),
        "AlphaLowerNumericSequence" => numeric_spec("alpha_lower"),
        "ChineseNumericSequence" => numeric_spec("chinese"),
        "JapaneseNumericSequence" => numeric_spec("japanese"),
        "KoreanNumericSequence" => numeric_spec("korean"),
        // MN 112 "Enclosed sequences".
        "CircledNumericSequence" => numeric_spec("circled"),
        "ParenthesizedNumericSequence" => numeric_spec("parenthesized"),
        "CJKCircledNumericSequence" => numeric_spec("cjk_circled"),
        // MN 112 "Positional numeral systems (extended)".
        "ThaiNumericSequence" => numeric_spec("thai"),
        "DevanagariNumericSequence" => numeric_spec("devanagari"),
        "BengaliNumericSequence" => numeric_spec("bengali"),
        "KhmerNumericSequence" => numeric_spec("khmer"),
        "LaoNumericSequence" => numeric_spec("lao"),
        "MyanmarNumericSequence" => numeric_spec("myanmar"),
        // The extended Arabic-Indic digits are a right-to-left sequence.
        "ExtendedArabicNumericSequence" => (
            "NumericSequence",
            serde_json::json!({
                "initial_value": 1, "increment": 1,
                "format": "extended_arabic", "char_direction": "rtl"
            }),
        ),
        // MN 112 "Letter-numeral traditions".
        "ArmenianNumericSequence" => numeric_spec("armenian"),
        "GeorgianNumericSequence" => numeric_spec("georgian"),
        "EthiopicNumericSequence" => numeric_spec("ethiopic"),
        // MN 112 "Ledger numerals": the counter form, then the
        // financial-instrument form of the same numerals.
        "ChineseLedgerNumericSequence" => numeric_spec("chinese_ledger"),
        "ChineseLedgerFinancialNumericSequence" => numeric_spec("chinese_ledger_financial"),
        "CyrillicUpperCharacterSequence" => {
            char_sequence_spec(CYRILLIC_UPPER.iter().map(|s| s.to_string()).collect())
        }
        "CyrillicLowerCharacterSequence" => {
            char_sequence_spec(CYRILLIC_LOWER.iter().map(|s| s.to_string()).collect())
        }
        "GreekUpperCharacterSequence" => {
            char_sequence_spec(GREEK_UPPER.iter().map(|s| s.to_string()).collect())
        }
        "GreekLowerCharacterSequence" => {
            char_sequence_spec(GREEK_LOWER.iter().map(|s| s.to_string()).collect())
        }
        "HebrewNumericSequence" => {
            char_sequence_spec(HEBREW.iter().map(|s| s.to_string()).collect())
        }
        "KatakanaIrohaCharacterSequence" => {
            char_sequence_spec(KATAKANA_IROHA.iter().map(|s| s.to_string()).collect())
        }
        "KatakanaCharacterSequence" => {
            char_sequence_spec(KATAKANA.iter().map(|s| s.to_string()).collect())
        }
        "HangulCharacterSequence" => {
            char_sequence_spec(HANGUL.iter().map(|s| s.to_string()).collect())
        }
        "ArabicAbjadCharacterSequence" => (
            "CharacterSequence",
            serde_json::json!({
                "characters": ARABIC_ABJAD,
                "expansion_rule": "prepend_prefix",
                "char_direction": "rtl",
            }),
        ),
        _ => return None,
    };
    Some(Instance {
        name: name.to_string(),
        instance_type: instance_type.to_string(),
        properties,
    })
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
        Some(other) => Err(Error::Other(format!(
            "unknown expansion_rule: {other:?}"
        ))),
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
                if profile.sequence(&reference).is_none()
                    && builtin_sequence(&reference).is_none()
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
        let mut labellers_by_context: HashMap<String, HashMap<String, usize>> =
            HashMap::new();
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

struct Entry {
    element_addr: usize,
    element_id: String,
    etype: String,
    labeller_index: usize,
    labeller_name: String,
    labeller_id: Option<String>,
    carrier_object_id: usize,
    carrier_entry: Option<usize>,
    position: Option<usize>,
    raw_value: Option<String>,
    parent_hier: Option<String>,
    hierarchical: Option<String>,
    local: Option<String>,
    global: Option<String>,
}

struct Frame<'e> {
    element: &'e Element,
    declared: Option<&'e str>,
    entry: Option<usize>,
}

/// Evaluate a label-context condition against the total count of
/// like-labeled elements in the same context (MN 112
/// LabelContextCondition#evaluate): `element_count_gt`,
/// `element_count_eq` and `element_count_lt` over the threshold. An
/// unknown condition type raises — as the reference does — since a
/// silently-false condition would pick the wrong template.
pub fn condition_holds(condition: &serde_json::Value, total: usize) -> std::result::Result<bool, Error> {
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
    /// The last position taken per counter key (an all-digit explicit
    /// number moves it, so the next sibling follows on from it).
    totals: HashMap<(usize, String, String), usize>,
    /// Elements labeled per counter key, explicit numbers included:
    /// what the template conditions count.
    counts: HashMap<(usize, String, String), usize>,
    result: Result,
    pub labels: HashMap<String, Label>,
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
            totals: HashMap::new(),
            counts: HashMap::new(),
            result: Result::new(),
            labels: HashMap::new(),
        })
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
        self.totals = HashMap::new();
        self.counts = HashMap::new();
        self.result = Result::new();
        self.labels = HashMap::new();
        let mut ancestors: Vec<Frame> = Vec::new();
        self.walk(tree, &mut ancestors)?;
        self.render()?;
        Ok(self)
    }

    fn walk<'e>(
        &mut self,
        element: &'e Element,
        ancestors: &mut Vec<Frame<'e>>,
    ) -> std::result::Result<(), Error> {
        let own = self.resolve_own_label(element, ancestors);
        let mut frame = Frame {
            element,
            declared: element.context.as_deref(),
            entry: None,
        };
        if let Some((labeller_index, _context_name, carrier_element)) = own {
            frame.entry = Some(self.plan_element(
                element,
                labeller_index,
                carrier_element,
                ancestors,
            )?);
        }
        ancestors.push(frame);
        for child in &element.children {
            self.walk(child, ancestors)?;
        }
        ancestors.pop();
        Ok(())
    }

    fn resolve_own_label<'e>(
        &self,
        element: &'e Element,
        ancestors: &[Frame<'e>],
    ) -> Option<(usize, String, &'e Element)> {
        if let Some(context) = element.context.as_deref() {
            if let Some(index) =
                self.resolved.labeller_index_for_context(context, &element.etype)
            {
                return Some((index, context.to_string(), element));
            }
        }
        for frame in ancestors.iter().rev() {
            let Some(declared) = frame.declared else {
                continue;
            };
            if let Some(index) =
                self.resolved.labeller_index_for_context(declared, &element.etype)
            {
                return Some((index, declared.to_string(), frame.element));
            }
        }
        None
    }

    fn plan_element(
        &mut self,
        element: &Element,
        labeller_index: usize,
        carrier_element: &Element,
        ancestors: &[Frame],
    ) -> std::result::Result<usize, Error> {
        let carrier_object_id = carrier_element as *const Element as usize;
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
        let hierarchical_separator = parent
            .and_then(|index| {
                self.resolved
                    .labeller(self.plan[index].labeller_index)
                    .prop_str("hierarchical_separator")
                    .map(str::to_string)
            })
            .unwrap_or_else(|| ".".to_string());
        let labeller_name = self.resolved.labeller(labeller_index).name.clone();
        let labeller_id = self
            .resolved
            .labeller(labeller_index)
            .prop_str("id")
            .map(str::to_string);
        let sequence_ref = self.resolved.labeller(labeller_index).ref_("sequence");
        let (position, raw_value) = match &element.number {
            Some(number) => {
                self.take_explicit(
                    carrier_object_id,
                    &labeller_name,
                    parent_hier.as_deref(),
                    number,
                );
                (None, Some(number.clone()))
            }
            None => {
                let position = self.increment_counter(
                    carrier_object_id,
                    &labeller_name,
                    parent_hier.as_deref(),
                );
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
            carrier_object_id,
            carrier_entry: scope_entry,
            position,
            raw_value,
            parent_hier,
            hierarchical,
            local: None,
            global: None,
        };
        self.plan.push(entry);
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
        let parent_index = self.resolved.profile.index_of(&parent_name).ok_or_else(
            || {
                ResolutionError(format!(
                    "labeller {:?} references undefined parent labeller {:?}",
                    labeller.name, parent_name
                ))
            },
        )?;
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
    ) -> (usize, String, String) {
        (
            carrier_object_id,
            labeller_name.to_string(),
            parent_hier.unwrap_or("").to_string(),
        )
    }

    fn increment_counter(
        &mut self,
        carrier_object_id: usize,
        labeller_name: &str,
        parent_hier: Option<&str>,
    ) -> usize {
        let key = Self::counter_key(carrier_object_id, labeller_name, parent_hier);
        *self.counts.entry(key.clone()).or_insert(0) += 1;
        let n = self.totals.get(&key).copied().unwrap_or(0) + 1;
        self.totals.insert(key, n);
        n
    }

    /// An element with an explicit number takes no sequence position. An
    /// all-digit number ("0", "5") becomes the counter's position, so
    /// the next sibling follows on from it, as an author numbering by
    /// hand expects; any other number ("3bis", "A.1") leaves the
    /// counter where it was.
    fn take_explicit(
        &mut self,
        carrier_object_id: usize,
        labeller_name: &str,
        parent_hier: Option<&str>,
        number: &str,
    ) {
        let key = Self::counter_key(carrier_object_id, labeller_name, parent_hier);
        *self.counts.entry(key.clone()).or_insert(0) += 1;
        if !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(position) = number.parse::<usize>() {
                self.totals.insert(key, position);
            }
        }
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
                self.resolved.profile.instance(**index).condition().is_none()
            })
            .or(indices.first())
            .copied())
    }

    fn render(&mut self) -> std::result::Result<(), Error> {
        for i in 0..self.plan.len() {
            let (labeller_index, labeller_name, carrier_id, parent_hier) = {
                let entry = &self.plan[i];
                (
                    entry.labeller_index,
                    entry.labeller_name.clone(),
                    entry.carrier_object_id,
                    entry.parent_hier.clone(),
                )
            };
            let key = (
                carrier_id,
                labeller_name.clone(),
                parent_hier.clone().unwrap_or_default(),
            );
            let total = self.counts.get(&key).copied().unwrap_or(1);
            let labeller = self.resolved.labeller(labeller_index);
            let template_refs = labeller.refs("template");
            let Some(local_template) = self.select_template(&template_refs, total)?
            else {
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
                parent: carrier_global,
                self_: None,
                labels: &self.labels_input,
            };
            let local = render(&local_pattern, &bindings)?;
            let global_refs = labeller.refs("global_template");
            let global = if global_refs.is_empty() {
                local.clone()
            } else {
                let global_template = self
                    .select_template(&global_refs, total)?
                    .expect("global templates non-empty");
                let global_pattern =
                    self.resolved.profile.instance(global_template).pattern();
                let bindings = Bindings {
                    self_: Some(local.clone()),
                    ..bindings
                };
                render(&global_pattern, &bindings)?
            };
            let entry = &mut self.plan[i];
            entry.local = Some(local.clone());
            entry.global = Some(global.clone());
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
                        content_element: if entry.element_id.is_empty() {
                            None
                        } else {
                            Some(entry.element_id.clone())
                        },
                    },
                );
            }
        }
        Ok(())
    }
}
