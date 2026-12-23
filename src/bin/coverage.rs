//! Profile-instance coverage: which declared instances are exercised
//! by the vector documents — the Rust port of the testsuite's
//! `tools/coverage.rb`. Walks the documents the way the engine does
//! (declared context first, then ancestors nearest-first, with the
//! inherited declared-context chain) and reports the declared
//! labellers and profile-declared sequences never exercised.
//!
//! Usage: coverage <profile.yaml> <documents-dir>

use std::collections::HashMap;
use std::path::PathBuf;

fn fail(message: &str) -> ! {
    eprintln!("{message}");
    std::process::exit(1);
}

#[derive(Default)]
struct Used {
    labellers: HashMap<String, usize>,
    templates: HashMap<String, usize>,
    sequences: HashMap<String, usize>,
    /// Counted like the Ruby tool (its `used_contexts`) but never
    /// printed.
    #[allow(dead_code)]
    contexts: HashMap<String, usize>,
}

fn bump(map: &mut HashMap<String, usize>, key: &str) {
    *map.entry(key.to_string()).or_insert(0) += 1;
}

/// The engine's labeller resolution for one element: its own declared
/// context first, then the ancestor chain nearest-first (contexts that
/// bind no labeller for the type are skipped — they scope but do not
/// label).
fn walk(
    resolver: &kaleidl::Resolver,
    profile: &kaleidl::Profile,
    element: &serde_json::Value,
    ancestors: &mut Vec<Option<String>>,
    used: &mut Used,
) {
    let context = element["context"].as_str().map(str::to_string);
    let etype = element["type"].as_str().unwrap_or("");
    let mut labeller_index = context
        .as_deref()
        .and_then(|c| resolver.labeller_index_for_context(c, etype));
    if labeller_index.is_none() {
        for declared in ancestors.iter().rev() {
            let Some(declared) = declared else { continue };
            if let Some(index) = resolver.labeller_index_for_context(declared, etype) {
                labeller_index = Some(index);
                break;
            }
        }
    }
    if let Some(index) = labeller_index {
        let labeller = resolver.labeller(index);
        bump(&mut used.labellers, &labeller.name);
        for name in labeller.refs("template") {
            if let Some(template) = profile.template(&name) {
                bump(&mut used.templates, &template.pattern());
            }
        }
        for name in labeller.refs("global_template") {
            if let Some(template) = profile.template(&name) {
                bump(&mut used.templates, &template.pattern());
            }
        }
        let sequence = labeller.ref_("sequence");
        if !sequence.is_empty() {
            bump(&mut used.sequences, &sequence);
        }
        let labeller_context = labeller.ref_("context");
        if !labeller_context.is_empty() {
            bump(&mut used.contexts, &labeller_context);
        }
    }
    // The inherited declared-context chain: an element declaring no
    // context carries its parent's chain value (the Ruby tool's
    // `ancestors.push(context || ancestors.last)`).
    let inherited = context.or_else(|| ancestors.last().and_then(|value| value.clone()));
    ancestors.push(inherited);
    if let Some(children) = element["children"].as_array() {
        for child in children {
            walk(resolver, profile, child, ancestors, used);
        }
    }
    ancestors.pop();
}

fn report(names: &[&str], used: &HashMap<String, usize>, title: &str) {
    println!("{title}");
    for name in names {
        let count = used.get(*name).copied().unwrap_or(0);
        let status = if count == 0 {
            "UNUSED".to_string()
        } else {
            format!("used x{count}")
        };
        println!("  {:<40} {}", name, status);
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() != 2 {
        fail("Usage: coverage <profile.yaml> <documents-dir>");
    }
    let profile_path = &args[0];
    let documents_dir = &args[1];
    let profile = kaleidl::load_profile(profile_path)
        .unwrap_or_else(|err| fail(&format!("profile load failed: {err}")));

    let mut documents: Vec<PathBuf> = std::fs::read_dir(documents_dir)
        .unwrap_or_else(|err| fail(&format!("cannot read {documents_dir}: {err}")))
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some("json"))
        .collect();
    documents.sort();
    let run_documents: Vec<&PathBuf> = documents
        .iter()
        .filter(|path| path.file_name().and_then(|name| name.to_str()) != Some("labels-fr.json"))
        .collect();

    let resolver =
        kaleidl::Resolver::new(profile.clone()).unwrap_or_else(|err| fail(&format!("{err}")));
    let mut used = Used::default();
    for document_path in &run_documents {
        let source = std::fs::read_to_string(document_path)
            .unwrap_or_else(|err| fail(&format!("cannot read {}: {err}", document_path.display())));
        let document: serde_json::Value = serde_json::from_str(&source).unwrap_or_else(|err| {
            fail(&format!(
                "document parse failed ({}): {err}",
                document_path.display()
            ))
        });
        let Some(root) = document.get("root") else {
            continue;
        };
        let mut ancestors = Vec::new();
        walk(&resolver, &profile, root, &mut ancestors, &mut used);
    }

    let profile_name = profile_path.rsplit('/').next().unwrap_or(profile_path);
    println!("== {} (documents: {})", profile_name, run_documents.len());
    let mut names = profile.labeller_names();
    names.sort_unstable();
    report(&names, &used.labellers, "-- labellers");
    let mut names = profile.sequence_names();
    names.sort_unstable();
    report(&names, &used.sequences, "-- builtin sequences referenced");
}
