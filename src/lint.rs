//! Profile lint (kaleidl/kaleidl-rs#101): the findings a reviewer wants
//! before a profile ships, computed from the profile alone — no document
//! needed. The loaders already refuse what MN 112 "Validation" rejects
//! (dangling references, duplicate names, unknown model types); the lint
//! covers what loads and still smells: instances no path from the style
//! reaches, contexts no labeller labels in, ambiguous labeller ids,
//! labellers without a template, and profile sequences that shadow a
//! built-in.

use crate::{builtin_sequence, Instance, Profile};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One lint finding.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Finding {
    /// The check's stable code: `unreachable_instance`,
    /// `context_without_labeller`, `labeller_without_template`,
    /// `duplicate_labeller_id`, `sequence_shadows_builtin`.
    pub code: String,
    /// `error` — labeling an element the finding is about fails;
    /// `warning` — a house-style smell.
    pub severity: String,
    /// The instance the finding names, when it is about one.
    pub instance: Option<String>,
    pub message: String,
}

fn finding(code: &str, severity: &str, instance: Option<&str>, message: String) -> Finding {
    Finding {
        code: code.to_string(),
        severity: severity.to_string(),
        instance: instance.map(str::to_string),
        message,
    }
}

/// The properties whose values name other instances (as `{ref:}` objects
/// or plain strings) — the references reachability walks. A style's
/// `labellers` list may name a labeller by its `id` property instead
/// (`id:clause_labeller`), the form the resolver accepts too.
const REFERENCE_KEYS: [&str; 12] = [
    "labellers",
    "contexts",
    "templates",
    "sequences",
    "elements",
    "labels",
    "parent",
    "context",
    "sequence",
    "template",
    "global_template",
    "label",
];

/// Every `{ "ref": "Name" }` in a property tree, at any depth.
fn collect_refs(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if map.len() == 1 {
                if let Some(Value::String(name)) = map.get("ref") {
                    out.push(name.clone());
                    return;
                }
            }
            for nested in map.values() {
                collect_refs(nested, out);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| collect_refs(item, out)),
        _ => {}
    }
}

/// Every reference an instance carries: the `{ref:}` objects anywhere in
/// its properties, plus the plain strings under the reference keys.
fn references(instance: &Instance) -> Vec<String> {
    let mut out = Vec::new();
    collect_refs(&instance.properties, &mut out);
    for key in REFERENCE_KEYS {
        let Some(value) = instance.properties.get(key) else {
            continue;
        };
        let items: Vec<&Value> = match value {
            Value::Array(items) => items.iter().collect(),
            other => vec![other],
        };
        for item in items {
            if let Value::String(name) = item {
                out.push(name.clone());
            }
        }
    }
    out
}

/// The indices of the instances reachable from the LabelStyle through
/// references. `None` when the profile declares no style — nothing is
/// reachable then, and nothing is reported as dead either.
fn reached(profile: &Profile) -> Option<Vec<bool>> {
    let mut reached = vec![false; profile.instances.len()];
    let mut queue: Vec<usize> = profile
        .instances
        .iter()
        .enumerate()
        .filter(|(_, instance)| instance.instance_type == "LabelStyle")
        .map(|(index, _)| index)
        .collect();
    if queue.is_empty() {
        return None;
    }
    while let Some(index) = queue.pop() {
        if reached[index] {
            continue;
        }
        reached[index] = true;
        for reference in references(profile.instance(index)) {
            let target = reference
                .strip_prefix("id:")
                .and_then(|identifier| {
                    profile.instances.iter().position(|instance| {
                        instance.instance_type == "Labeller"
                            && instance.prop_str("id") == Some(identifier)
                    })
                })
                .or_else(|| profile.index_of(&reference));
            if let Some(target) = target {
                queue.push(target);
            }
        }
    }
    Some(reached)
}

/// Lints a loaded profile: the findings ordered most severe first, then
/// by the instance they name and the check code.
pub fn lint(profile: &Profile) -> Vec<Finding> {
    let mut findings = Vec::new();

    if let Some(reached) = reached(profile) {
        for (index, instance) in profile.instances.iter().enumerate() {
            if !reached[index] {
                findings.push(finding(
                    "unreachable_instance",
                    "warning",
                    Some(&instance.name),
                    format!(
                        "{} {:?} is not reachable from the style — no context, labeller or \
                         template references it",
                        instance.instance_type, instance.name
                    ),
                ));
            }
        }
    }

    let labeled_contexts: Vec<String> = profile
        .instances
        .iter()
        .filter(|instance| instance.instance_type == "Labeller")
        .map(|labeller| labeller.ref_("context"))
        .collect();
    for instance in profile.instances.iter() {
        match instance.instance_type.as_str() {
            "LabelContext" => {
                if !labeled_contexts
                    .iter()
                    .any(|context| context == &instance.name)
                {
                    findings.push(finding(
                        "context_without_labeller",
                        "warning",
                        Some(&instance.name),
                        format!(
                            "label context {:?} has no labeller bound to it — an element \
                             declaring it takes the nearest ancestor's label",
                            instance.name
                        ),
                    ));
                }
            }
            "Labeller" => {
                if instance.refs("template").is_empty() {
                    findings.push(finding(
                        "labeller_without_template",
                        "error",
                        Some(&instance.name),
                        format!(
                            "labeller {:?} has no label template — labeling an element \
                             it labels fails",
                            instance.name
                        ),
                    ));
                }
            }
            "NumericSequence" | "CharacterSequence"
                if builtin_sequence(&instance.name).is_some() =>
            {
                findings.push(finding(
                    "sequence_shadows_builtin",
                    "warning",
                    Some(&instance.name),
                    format!(
                        "sequence {:?} shadows the built-in sequence of the same name",
                        instance.name
                    ),
                ));
            }
            _ => {}
        }
    }

    let labellers: Vec<&Instance> = profile
        .instances
        .iter()
        .filter(|instance| instance.instance_type == "Labeller")
        .collect();
    let mut seen: Vec<(&str, &Instance)> = Vec::new();
    for labeller in &labellers {
        let Some(id) = labeller.prop_str("id") else {
            continue;
        };
        if let Some((_, first)) = seen.iter().find(|(seen_id, _)| *seen_id == id) {
            findings.push(finding(
                "duplicate_labeller_id",
                "warning",
                Some(&labeller.name),
                format!(
                    "labeller id {id:?} is also declared by {:?} — a label's labeller_id \
                     does not say which labeller assigned it",
                    first.name
                ),
            ));
        } else {
            seen.push((id, labeller));
        }
    }

    findings.sort_by(|a, b| {
        let rank = |severity: &str| if severity == "error" { 0 } else { 1 };
        rank(&a.severity)
            .cmp(&rank(&b.severity))
            .then_with(|| a.instance.cmp(&b.instance))
            .then_with(|| a.code.cmp(&b.code))
    });
    findings
}

impl Profile {
    /// The lint findings of this profile ([`lint`]).
    pub fn lint(&self) -> Vec<Finding> {
        lint(self)
    }
}
