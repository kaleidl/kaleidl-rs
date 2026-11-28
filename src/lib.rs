//! ladl-rs: MN 112 labeling engine (Rust port of the Ruby ladl reference).
//! Conformance contract: metanorma/ladl-testsuite.
//!
//! Faithful port of Ladl::Runtime::Engine: the element's label resolves
//! through the association chain (declared context first, then ancestors
//! nearest-first; contexts that bind no labeller for the type are
//! skipped — they scope but do not label), counters are scoped by the
//! declaring carrier element and restart per hierarchical scope, %pn
//! chains through the labeller parent tree with an element-type
//! fallback, and templates render %n, %pn, %parent, %self with {key}
//! vocabulary tokens resolved through the host labels dictionary and
//! the English default vocabulary.

use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct Instance {
    pub name: String,
    #[serde(rename = "type")]
    pub instance_type: String,
    #[serde(default)]
    pub properties: serde_json::Value,
}

impl Instance {
    fn ref_(&self, key: &str) -> String {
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

    fn refs(&self, key: &str) -> Vec<String> {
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

    fn prop_str(&self, key: &str) -> Option<&str> {
        self.properties.get(key).and_then(|v| v.as_str())
    }

    fn pattern(&self) -> String {
        self.prop_str("pattern").unwrap_or("").to_string()
    }

    fn condition(&self) -> Option<&serde_json::Value> {
        self.properties.get("condition")
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    instances: Vec<Instance>,
}

impl Profile {
    fn index_of(&self, name: &str) -> Option<usize> {
        self.instances.iter().position(|i| i.name == name)
    }

    fn instance(&self, index: usize) -> &Instance {
        &self.instances[index]
    }
}

#[derive(Debug, Clone)]
pub struct Element {
    pub etype: String,
    pub id: String,
    pub context: Option<String>,
    pub children: Vec<Element>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub value: String,
    pub reference: String,
}

#[derive(Debug)]
pub struct ResolutionError(pub String);

impl std::fmt::Display for ResolutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl std::error::Error for ResolutionError {}

/// The English label vocabulary backing `{key}` tokens — the isodoc
/// i18n key set; hosts supply language tables through `Engine::new`.
const LABEL_VOCABULARY: &[(&str, &str)] = &[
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
    ("example", "EXAMPLE"),
    ("example_xref", "EXAMPLE"),
    ("termexample", "EXAMPLE"),
    ("list", "List"),
    ("introduction", "Introduction"),
    ("norm_annex", "normative"),
    ("inform_annex", "informative"),
];

fn label_vocabulary(key: &str) -> Option<&'static str> {
    LABEL_VOCABULARY
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| *v)
}

fn is_vocab_key(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

struct Bindings<'l> {
    n: Option<String>,
    pn: Option<String>,
    parent: Option<String>,
    self_: Option<String>,
    labels: &'l HashMap<String, String>,
}

fn render(pattern: &str, b: &Bindings) -> Result<String, ResolutionError> {
    const TOKENS: [(&str, &str); 4] =
        [("%pn", "pn"), ("%parent", "parent"), ("%self", "self"), ("%n", "n")];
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
                        Some(v) => out.push_str(v),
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
    let mut out = String::new();
    let mut n = n;
    while n > 0 {
        let (quotient, rem) = ((n - 1) / 26, (n - 1) % 26);
        out.insert(0, (b'A' + rem as u8) as char);
        n = quotient;
    }
    out
}

fn roman_upper(n: usize) -> String {
    const TABLE: [(usize, &str); 5] = [(10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut out = String::new();
    let mut n = n;
    for (value, glyph) in TABLE {
        while n >= value {
            out.push_str(glyph);
            n -= value;
        }
    }
    out
}

fn render_sequence(sequence_ref: &str, n: usize) -> String {
    if sequence_ref.starts_with("AlphaUpper") {
        alpha_upper(n)
    } else if sequence_ref.starts_with("AlphaLower") {
        alpha_upper(n).to_lowercase()
    } else if sequence_ref.starts_with("RomanUpper") {
        roman_upper(n)
    } else if sequence_ref.starts_with("RomanLower") {
        roman_upper(n).to_lowercase()
    } else {
        n.to_string()
    }
}

struct Resolver {
    profile: Profile,
    labellers_by_context: HashMap<String, HashMap<String, usize>>,
}

impl Resolver {
    fn new(profile: Profile) -> Result<Self, ResolutionError> {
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

    fn labeller_index_for_context(&self, context: &str, etype: &str) -> Option<usize> {
        self.labellers_by_context.get(context)?.get(etype).copied()
    }

    fn labeller(&self, index: usize) -> &Instance {
        &self.profile.instances[index]
    }

    fn ancestor_chain(&self, labeller_name: &str) -> Vec<String> {
        let mut chain = vec![labeller_name.to_string()];
        let mut seen = std::collections::HashSet::from([labeller_name.to_string()]);
        let mut current = labeller_name.to_string();
        loop {
            let Some(index) = self.profile.index_of(&current) else {
                break;
            };
            let parent = self.profile.instances[index].ref_("parent");
            if parent.is_empty() || !seen.insert(parent.clone()) {
                break;
            }
            chain.push(parent.clone());
            current = parent;
        }
        chain
    }
}

struct Entry {
    element_id: String,
    etype: String,
    labeller_index: usize,
    labeller_name: String,
    carrier_object_id: usize,
    carrier_entry: Option<usize>,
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

fn condition_holds(condition: &serde_json::Value, total: usize) -> bool {
    let kind = condition.get("type").and_then(|v| v.as_str()).unwrap_or("");
    let threshold = condition
        .get("threshold")
        .and_then(|v| v.as_u64())
        .unwrap_or(0) as usize;
    match kind {
        "element_count_gt" => total > threshold,
        "element_count_lt" => total < threshold,
        _ => false,
    }
}

fn join_hierarchical(
    parent_hier: &Option<String>,
    raw: &Option<String>,
) -> Option<String> {
    match (parent_hier, raw) {
        (Some(hier), None) => Some(hier.clone()),
        (None, raw) => raw.clone(),
        (Some(hier), Some(raw)) => Some(format!("{}.{}", hier, raw)),
    }
}

pub struct Engine {
    resolved: Resolver,
    labels_input: HashMap<String, String>,
    plan: Vec<Entry>,
    totals: HashMap<(usize, String, String), usize>,
    pub labels: HashMap<String, Label>,
}

impl Engine {
    pub fn new(
        profile: Profile,
        labels: HashMap<String, String>,
    ) -> Result<Self, ResolutionError> {
        Ok(Engine {
            resolved: Resolver::new(profile)?,
            labels_input: labels,
            plan: Vec::new(),
            totals: HashMap::new(),
            labels: HashMap::new(),
        })
    }

    pub fn label(&mut self, tree: &Element) -> Result<&mut Self, ResolutionError> {
        self.plan = Vec::new();
        self.totals = HashMap::new();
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
    ) -> Result<(), ResolutionError> {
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
    ) -> Result<usize, ResolutionError> {
        let carrier_object_id = carrier_element as *const Element as usize;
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
        let parent_hier = parent
            .map(|index| self.plan[index].hierarchical.clone())
            .flatten();
        let labeller_name = self.resolved.labeller(labeller_index).name.clone();
        let sequence_ref = self.resolved.labeller(labeller_index).ref_("sequence");
        let position = self.increment_counter(
            carrier_object_id,
            &labeller_name,
            parent_hier.as_deref(),
        );
        let raw_value = self.sequence_raw(&sequence_ref, position);
        let hierarchical = join_hierarchical(&parent_hier, &raw_value);
        let entry = Entry {
            element_id: element.id.clone(),
            etype: element.etype.clone(),
            labeller_index,
            labeller_name,
            carrier_object_id,
            carrier_entry: scope_entry,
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
    ) -> Result<Option<usize>, ResolutionError> {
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

    fn increment_counter(
        &mut self,
        carrier_object_id: usize,
        labeller_name: &str,
        parent_hier: Option<&str>,
    ) -> usize {
        let key = (
            carrier_object_id,
            labeller_name.to_string(),
            parent_hier.unwrap_or("").to_string(),
        );
        let n = self.totals.get(&key).copied().unwrap_or(0) + 1;
        self.totals.insert(key, n);
        n
    }

    fn sequence_raw(&self, sequence_ref: &str, position: usize) -> Option<String> {
        if sequence_ref.is_empty() {
            return None;
        }
        Some(render_sequence(sequence_ref, position))
    }

    fn select_template(&self, template_refs: &[String], total: usize) -> Option<usize> {
        let indices: Vec<usize> = template_refs
            .iter()
            .filter_map(|name| self.resolved.profile.index_of(name))
            .collect();
        for index in &indices {
            if let Some(condition) = self.resolved.profile.instance(*index).condition() {
                if condition_holds(condition, total) {
                    return Some(*index);
                }
            }
        }
        indices
            .iter()
            .find(|index| {
                self.resolved.profile.instance(**index).condition().is_none()
            })
            .or(indices.first())
            .copied()
    }

    fn render(&mut self) -> Result<(), ResolutionError> {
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
            let total = self.totals.get(&key).copied().unwrap_or(1);
            let labeller = self.resolved.labeller(labeller_index);
            let template_refs = labeller.refs("template");
            let Some(local_template) = self.select_template(&template_refs, total)
            else {
                return Err(ResolutionError(format!(
                    "labeller {:?} has no label template",
                    labeller_name
                )));
            };
            let carrier_global = self.plan[i]
                .carrier_entry
                .and_then(|index| self.plan[index].global.clone());
            let local_pattern = self.resolved.profile.instance(local_template).pattern();
            let bindings = Bindings {
                n: self.plan[i].raw_value.clone(),
                pn: parent_hier.clone(),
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
                    .select_template(&global_refs, total)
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
            if !entry.element_id.is_empty() {
                self.labels.insert(
                    entry.element_id.clone(),
                    Label {
                        value: local,
                        reference: global,
                    },
                );
            }
        }
        Ok(())
    }
}
