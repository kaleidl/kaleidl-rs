//! ladl-rs: MN 112 labeling engine (Rust port of the Ruby ladl reference).
//! Conformance contract: metanorma/ladl-testsuite.
//!
//! Thin evaluator over the declared context associations: candidate
//! labellers for an element are ranked by the nearest enclosing frame
//! whose context lies in the labeller's context chain, %pn is the path
//! of the labeller's declared parent labeller's frame, and templates
//! render %n, %pn, %parent, %self. Mirrors the green Python port
//! (metanorma/ladl-py) line for line.

use serde::Deserialize;
use std::collections::{HashMap, HashSet};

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
}

#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    instances: Vec<Instance>,
}

impl Profile {
    fn instance(&self, name: &str) -> Option<&Instance> {
        self.instances.iter().find(|i| i.name == name)
    }

    fn labellers(&self) -> impl Iterator<Item = &Instance> {
        self.instances
            .iter()
            .filter(|i| i.instance_type == "Labeller")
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

struct Frame<'a, 'e> {
    element: &'e Element,
    context_ref: String,
    labeller: Option<&'a Instance>,
    path: String,
    global: String,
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

fn context_chain(context_ref: &str, profile: &Profile) -> Vec<String> {
    let mut chain = vec![context_ref.to_string()];
    let mut seen = HashSet::new();
    let mut current = context_ref.to_string();
    while !current.is_empty() && !seen.contains(&current) {
        seen.insert(current.clone());
        let Some(instance) = profile.instance(&current) else {
            break;
        };
        current = instance.ref_("parent");
        chain.push(current.clone());
    }
    chain.retain(|c| !c.is_empty());
    chain
}

fn rank(labeller: &Instance, ancestors: &[Frame], profile: &Profile) -> (i64, i64) {
    let len = ancestors.len() as i64;
    let chain = context_chain(&labeller.ref_("context"), profile);
    for (index, frame) in ancestors.iter().rev().enumerate() {
        if chain.contains(&frame.context_ref) {
            return (
                -len + index as i64,
                if index == 0 { 0 } else { 1 },
            );
        }
    }
    (-len - 1, 2)
}

fn sibling_total(ancestors: &[Frame], labeller: &Instance) -> usize {
    let Some(parent) = ancestors.last() else {
        return 1;
    };
    let element_type = labeller.prop_str("type").unwrap_or("");
    let count = parent
        .element
        .children
        .iter()
        .filter(|c| c.etype == element_type)
        .count();
    if count == 0 { 1 } else { count }
}

fn select_template<'a>(
    template_refs: &[String],
    profile: &'a Profile,
    total: usize,
) -> Option<&'a Instance> {
    for template_ref in template_refs {
        let Some(instance) = profile.instance(template_ref) else {
            continue;
        };
        if let Some(condition) = instance.properties.get("condition") {
            let kind = condition.get("type").and_then(|v| v.as_str()).unwrap_or("");
            let threshold = condition
                .get("threshold")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            if kind == "element_count_gt" && !(total > threshold) {
                continue;
            }
            if kind == "element_count_lt" && !(total < threshold) {
                continue;
            }
        }
        return Some(instance);
    }
    None
}

/// Renders %pn/%parent/%self/%n bindings; {key} vocabulary tokens pass
/// through (the reference engine binds no labels table).
fn render(pattern: Option<&str>, bindings: &HashMap<&str, String>, fallback: &str) -> String {
    let Some(pattern) = pattern else {
        return fallback.to_string();
    };
    const TOKENS: [(&str, &str); 4] =
        [("%pn", "pn"), ("%parent", "parent"), ("%self", "self"), ("%n", "n")];
    let mut out = String::new();
    let mut index = 0;
    while index < pattern.len() {
        if pattern.as_bytes()[index] == b'%' {
            if let Some((token, key)) =
                TOKENS.iter().find(|(t, _)| pattern[index..].starts_with(*t))
            {
                out.push_str(bindings.get(*key).map(String::as_str).unwrap_or(""));
                index += token.len();
                continue;
            }
        }
        let ch = pattern[index..].chars().next().expect("valid utf-8");
        out.push(ch);
        index += ch.len_utf8();
    }
    out
}

pub struct Engine<'a> {
    profile: &'a Profile,
    counters: HashMap<(String, String), usize>,
    pub labels: HashMap<String, Label>,
}

impl<'a> Engine<'a> {
    pub fn new(profile: &'a Profile) -> Self {
        Engine {
            profile,
            counters: HashMap::new(),
            labels: HashMap::new(),
        }
    }

    pub fn label(&mut self, tree: &Element) -> &mut Self {
        let mut ancestors: Vec<Frame> = Vec::new();
        self.walk(tree, &mut ancestors);
        self
    }

    fn walk<'e>(&mut self, element: &'e Element, ancestors: &mut Vec<Frame<'a, 'e>>) {
        let inherited = ancestors
            .last()
            .map(|f| f.context_ref.clone())
            .unwrap_or_default();
        let context_ref = element
            .context
            .clone()
            .filter(|c| !c.is_empty())
            .unwrap_or(inherited);
        let candidates: Vec<&'a Instance> = self
            .profile
            .labellers()
            .filter(|l| l.prop_str("type") == Some(element.etype.as_str()))
            .collect();
        let labeller = if candidates.is_empty() {
            None
        } else {
            let profile = self.profile;
            Some(
                *candidates
                    .iter()
                    .min_by_key(|c| rank(c, ancestors, profile))
                    .expect("candidates non-empty"),
            )
        };
        let mut frame = Frame {
            element,
            context_ref,
            labeller,
            path: String::new(),
            global: String::new(),
        };
        if let Some(l) = labeller {
            let total = sibling_total(ancestors, l);
            let (raw, reference) = self.instantiate(&mut frame, l, ancestors, total);
            self.labels
                .insert(element.id.clone(), Label { value: raw, reference });
        }
        ancestors.push(frame);
        for child in &element.children {
            self.walk(child, ancestors);
        }
        ancestors.pop();
    }

    fn instantiate(
        &mut self,
        frame: &mut Frame<'a, '_>,
        labeller: &Instance,
        ancestors: &[Frame<'a, '_>],
        total: usize,
    ) -> (String, String) {
        // Counters key on the labeller name document-wide: the reference
        // port keys identically (its context-frame anchor never engages).
        let counter_key = ("root".to_string(), labeller.name.clone());
        let n = self.counters.entry(counter_key).or_insert(0);
        *n += 1;
        let value = render_sequence(&labeller.ref_("sequence"), *n);

        let parent_ref = labeller.ref_("parent");
        let mut parent_frame: Option<&Frame> = None;
        if !parent_ref.is_empty() {
            parent_frame = ancestors
                .iter()
                .rev()
                .find(|f| f.labeller.is_some_and(|l| l.name == parent_ref));
        }
        if parent_frame.is_none() {
            parent_frame = ancestors.iter().rev().find(|f| f.labeller.is_some());
        }
        let parent_path = parent_frame
            .map(|f| f.path.as_str())
            .unwrap_or("")
            .to_string();
        let parent_global = parent_frame
            .map(|f| f.global.as_str())
            .unwrap_or("")
            .to_string();

        let path = if parent_path.is_empty() {
            value.clone()
        } else {
            format!("{}.{}", parent_path, value)
        };
        frame.path = path.clone();

        let local_pattern = select_template(&labeller.refs("template"), self.profile, total)
            .and_then(|i| i.prop_str("pattern").map(|s| s.to_string()));
        let global_pattern = select_template(&labeller.refs("global_template"), self.profile, total)
            .and_then(|i| i.prop_str("pattern").map(|s| s.to_string()));

        let bindings: HashMap<&str, String> = HashMap::from([
            ("n", value.clone()),
            ("pn", parent_path),
            ("parent", parent_global),
            ("self", path),
        ]);
        let raw = render(local_pattern.as_deref(), &bindings, &value);
        let reference = render(global_pattern.as_deref(), &bindings, &raw);
        frame.global = reference.clone();
        (raw, reference)
    }
}
