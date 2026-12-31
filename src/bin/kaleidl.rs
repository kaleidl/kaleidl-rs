//! The unified `kaleidl` command line for the Rust core
//! (kaleidl/kaleidl-rs#130): the user-facing subcommands mirroring
//! kaleidl-ruby's `kaleidl` CLI, dispatched over the core's public APIs.
//!
//! Usage: kaleidl <command> [options] [args]
//!
//! `label` labels a document tree; `verify` checks the labels a
//! document carries against the profile; `compile` writes the cached
//! profile form; `to-lml` prints a profile's canonical LML; `validate`
//! loads profiles; `lint` reports profile findings; `manifest` prints
//! every label's provenance (or its JSON-LD manifest with `--format
//! jsonld`); `relabel` runs the incremental-relabel
//! check; `diff` compares the labels and anchors two profiles give the
//! same document; `lint-document` lints the content tree without a
//! profile; `label-report` labels error-tolerantly — the elements that
//! rendered plus every per-element error; `profile list` lists the
//! convention or Metanorma flavor profile catalogue and `init` writes a
//! convention or flavor profile's source; `version` prints the core
//! version.
//!
//! No new dependencies: arguments parse with `std::env` like the other
//! bins. A profile path ending in `.yaml` or `.yml` parses as YAML,
//! anything else as LML; `--compiled` reads the compiled form instead.
//! A document is JSON in the testsuite vectors' shape: a `root` element
//! (or the bare element) carrying id, type, context, definition, number
//! and children.

use std::collections::{HashMap, HashSet};

use kaleidl::{Element, Engine, Finding, Label, Profile, Result as LabelResult, Session};
use serde_json::{Map, Value};

/// The version of the core crate — both the CLI and the engine, so
/// `version` reports it for each, like the Ruby gem's
/// `kaleidl <gem> (engine <engine>)` line.
const VERSION: &str = env!("CARGO_PKG_VERSION");

const USAGE: &str = concat!(
    "usage: kaleidl <command> [options] [args]\n",
    "\n",
    "commands:\n",
    "  label [--catalog FILE] [--format json|text|manifest|jsonld] [--compiled] PROFILE DOCUMENT\n",
    "      label the document tree with the profile; prints the labels\n",
    "      keyed by element id (assignment and reference); manifest adds\n",
    "      each label's provenance: hierarchical path, sequence_value,\n",
    "      position, labeller_id and anchor; jsonld prints the JSON-LD\n",
    "      label manifest (kaleidl-label-manifest-jsonld/1); --compiled\n",
    "      reads a compiled profile\n",
    "  verify [--labels FILE] [--catalog FILE] [--format text|json] [--compiled] PROFILE DOCUMENT\n",
    "      re-label the document and check the labels the document\n",
    "      carries — each element's \"label\" (or \"kaleidl-assignment\" /\n",
    "      \"kaleidl-reference\") field, or a {id: label} map given with\n",
    "      --labels — against the profile; every element whose label\n",
    "      differs is reported with its expected label and provenance,\n",
    "      and the command exits 1 on any drift\n",
    "  compile PROFILE [OUT]\n",
    "      compile the profile to the cache form (JSON) — loads without\n",
    "      the grammar; printed to stdout, or written to OUT\n",
    "  to-lml PROFILE\n",
    "      print the canonical LML realization of a profile\n",
    "  validate PROFILE...\n",
    "      load each profile; the first failure exits 1\n",
    "  lint [--format text|json] PROFILE...\n",
    "      the profile lint: instances no path from the style reaches,\n",
    "      contexts no labeller labels in, labellers without a template,\n",
    "      duplicate labeller ids, sequences shadowing a built-in; one\n",
    "      finding per line (path, severity, code, instance, message)\n",
    "      with --format text, a {path: [findings]} JSON object with\n",
    "      --format json; exits 1 on any \"error\" finding\n",
    "  manifest [--catalog FILE] [--compiled] [--format json|jsonld] PROFILE DOCUMENT\n",
    "      print every label's provenance (hierarchical path,\n",
    "      sequence_value, position, labeller_id and anchor) keyed by\n",
    "      element id, in document order; --format json (the default)\n",
    "      prints that map, --format jsonld the JSON-LD label manifest\n",
    "      (kaleidl-label-manifest-jsonld/1)\n",
    "  relabel [--catalog FILE] [--compiled] [--manifest] PROFILE DOCUMENT\n",
    "      label the document, apply the fuzzer's deterministic edit to\n",
    "      its root, relabel through Session::relabel and hold the result\n",
    "      to a full label of the edited tree; prints the edited\n",
    "      document's labels map, or the manifest with --manifest\n",
    "  diff [--format text|json] OLD_PROFILE NEW_PROFILE DOCUMENT\n",
    "      label the document under both profiles and report every element\n",
    "      id whose assignment, reference, hierarchical label or anchor\n",
    "      differs; --format json prints {\"changes\": [...]} with element,\n",
    "      field, old and new; text prints element<TAB>field<TAB>old<TAB>new\n",
    "  lint-document [--format text|json|sarif] DOCUMENT\n",
    "      lint the content tree without a profile: missing or duplicate\n",
    "      element ids, self and dangling targets; text prints one finding\n",
    "      per line (code, severity, element, message)\n",
    "  label-report [--catalog FILE] [--compiled] [--format json|text] PROFILE DOCUMENT\n",
    "      error-tolerant labeling: never aborts on a failing element;\n",
    "      prints the labels and anchors of the elements that rendered and\n",
    "      the per-element errors, in document order; --format json (the\n",
    "      default) prints the {labels, anchors, errors} report as pretty\n",
    "      JSON, --format text one tab-separated line per labeled element\n",
    "      (label, id, assignment, reference, anchor) then one per error\n",
    "      (error, element, code, message); exits 0 even when the report\n",
    "      carries errors\n",
    "  profile list [--conventions|--flavors] [--json]\n",
    "      list a profile catalogue: the convention profiles by default\n",
    "      (--conventions), or the Metanorma flavor profiles (--flavors);\n",
    "      one line per profile (id, title, description); --json prints a\n",
    "      JSON array of {id, title, description} entries in catalogue order\n",
    "  init <convention> [--format lml|yaml] [--out FILE]\n",
    "  init --flavor <id> [--format lml|yaml] [--out FILE]\n",
    "      write a convention or flavor profile's source (default LML) to\n",
    "      FILE, or to stdout; --format yaml writes the YAML realization\n",
    "  version\n",
    "      the core version\n",
    "\n",
    "A profile path ending in .yaml or .yml parses as YAML, anything else\n",
    "as LML. A document is JSON in the testsuite vectors' shape: a \"root\"\n",
    "element (or the bare element) carrying id, type, context,\n",
    "definition, number and children.\n",
);

const LABEL_USAGE: &str =
    "usage: kaleidl label [--catalog FILE] [--format json|text|manifest|jsonld] [--compiled] PROFILE DOCUMENT";
const VERIFY_USAGE: &str = "usage: kaleidl verify [--labels FILE] [--catalog FILE] [--format text|json] [--compiled] PROFILE DOCUMENT";
const COMPILE_USAGE: &str = "usage: kaleidl compile PROFILE [OUT]";
const TO_LML_USAGE: &str = "usage: kaleidl to-lml PROFILE";
const VALIDATE_USAGE: &str = "usage: kaleidl validate PROFILE...";
const LINT_USAGE: &str = "usage: kaleidl lint [--format text|json] PROFILE...";
const MANIFEST_USAGE: &str =
    "usage: kaleidl manifest [--catalog FILE] [--compiled] [--format json|jsonld] PROFILE DOCUMENT";
const RELABEL_USAGE: &str =
    "usage: kaleidl relabel [--catalog FILE] [--compiled] [--manifest] PROFILE DOCUMENT";
const DIFF_USAGE: &str =
    "usage: kaleidl diff [--format text|json] OLD_PROFILE NEW_PROFILE DOCUMENT";
const LINT_DOCUMENT_USAGE: &str =
    "usage: kaleidl lint-document [--format text|json|sarif] DOCUMENT";
const LABEL_REPORT_USAGE: &str = "usage: kaleidl label-report [--catalog FILE] [--compiled] [--format json|text] PROFILE DOCUMENT";
const PROFILE_USAGE: &str = "usage: kaleidl profile list [--conventions|--flavors] [--json]";
const INIT_USAGE: &str = "usage: kaleidl init <convention> [--format lml|yaml] [--out FILE]\n       kaleidl init --flavor <id> [--format lml|yaml] [--out FILE]";

/// A CLI-level failure: its message prints as `kaleidl: <message>` and
/// the process exits with `status` (2 for a usage error, 1 for a
/// failed run, matching the Ruby CLI).
struct Failure {
    message: String,
    status: i32,
}

impl Failure {
    fn new(message: impl Into<String>, status: i32) -> Self {
        Self {
            message: message.into(),
            status,
        }
    }
}

/// A failed run: exit 1.
fn fail(message: impl Into<String>) -> Failure {
    Failure::new(message, 1)
}

/// A usage error: exit 2.
fn usage(usage_line: &str) -> Failure {
    Failure::new(usage_line, 2)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(status) => std::process::exit(status),
        Err(failure) => {
            eprintln!("kaleidl: {}", failure.message);
            std::process::exit(failure.status);
        }
    }
}

fn run(args: &[String]) -> std::result::Result<i32, Failure> {
    let Some(command) = args.first() else {
        return Err(Failure::new("no command given (see `kaleidl help`)", 2));
    };
    let rest = &args[1..];
    match command.as_str() {
        "label" => cmd_label(rest),
        "verify" => cmd_verify(rest),
        "compile" => cmd_compile(rest),
        "to-lml" => cmd_to_lml(rest),
        "validate" => cmd_validate(rest),
        "lint" => cmd_lint(rest),
        "manifest" => cmd_manifest(rest),
        "relabel" => cmd_relabel(rest),
        "diff" => cmd_diff(rest),
        "lint-document" => cmd_lint_document(rest),
        "label-report" => cmd_label_report(rest),
        "profile" => cmd_profile(rest),
        "init" => cmd_init(rest),
        "version" | "--version" | "-v" => cmd_version(),
        "help" | "--help" | "-h" => {
            print!("{USAGE}");
            Ok(0)
        }
        other => Err(Failure::new(
            format!("unknown command {other:?} (see `kaleidl help`)"),
            2,
        )),
    }
}

fn cmd_version() -> std::result::Result<i32, Failure> {
    println!("kaleidl {VERSION} (engine {VERSION})");
    Ok(0)
}

// ---------------------------------------------------------------------------
// Argument parsing (no dependencies: a small option reader like the
// other bins).

fn is_help(arg: &str) -> bool {
    arg == "--help" || arg == "-h"
}

/// The value of `flag`: either the inline `--flag=value` or the next
/// argument.
fn option_value(
    args: &[String],
    index: &mut usize,
    flag: &str,
) -> std::result::Result<String, Failure> {
    if let Some((_, value)) = args[*index].split_once('=') {
        return Ok(value.to_string());
    }
    *index += 1;
    match args.get(*index) {
        Some(value) => Ok(value.clone()),
        None => Err(fail(format!("missing argument: {flag}"))),
    }
}

/// The flags a profile-and-document subcommand accepts; `parse`
/// refuses any option outside the command's own list.
#[derive(Default)]
struct InputArgs {
    catalog: Option<String>,
    labels: Option<String>,
    format: Option<String>,
    compiled: bool,
    manifest: bool,
    help: bool,
    positional: Vec<String>,
}

impl InputArgs {
    fn parse(args: &[String], allowed: &[&str]) -> std::result::Result<Self, Failure> {
        let mut parsed = InputArgs::default();
        let mut index = 0;
        while index < args.len() {
            let arg = args[index].as_str();
            let option = arg.split_once('=').map_or(arg, |(option, _)| option);
            if is_help(arg) {
                parsed.help = true;
            } else if !allowed.contains(&option) {
                if arg.starts_with('-') && arg != "-" {
                    return Err(fail(format!("invalid option: {arg}")));
                }
                parsed.positional.push(arg.to_string());
            } else if arg == "--compiled" {
                parsed.compiled = true;
            } else if arg == "--manifest" {
                parsed.manifest = true;
            } else if option == "--catalog" {
                parsed.catalog = Some(option_value(args, &mut index, "--catalog")?);
            } else if option == "--labels" {
                parsed.labels = Some(option_value(args, &mut index, "--labels")?);
            } else if option == "--format" {
                parsed.format = Some(option_value(args, &mut index, "--format")?);
            } else {
                return Err(fail(format!("invalid option: {arg}")));
            }
            index += 1;
        }
        Ok(parsed)
    }

    /// The requested `--format`, validated against the command's
    /// choices, or `default` when the option is absent.
    fn format_or(&self, allowed: &[&str], default: &str) -> std::result::Result<String, Failure> {
        match &self.format {
            None => Ok(default.to_string()),
            Some(value) if allowed.contains(&value.as_str()) => Ok(value.clone()),
            Some(value) => Err(fail(format!("invalid argument: --format {value}"))),
        }
    }

    /// The PROFILE and DOCUMENT positionals; missing either is the
    /// command's usage error.
    fn pair<'a>(&'a self, usage_line: &str) -> std::result::Result<(&'a str, &'a str), Failure> {
        match (self.positional.first(), self.positional.get(1)) {
            (Some(profile), Some(document)) => Ok((profile.as_str(), document.as_str())),
            _ => Err(usage(usage_line)),
        }
    }
}

// ---------------------------------------------------------------------------
// Inputs: profiles, documents, catalogs.

/// The profile behind a path: the compiled form with `compiled`, the
/// YAML or LML realization otherwise.
fn load_profile_arg(path: &str, compiled: bool) -> std::result::Result<Profile, Failure> {
    if compiled {
        let bytes =
            std::fs::read(path).map_err(|err| fail(format!("cannot read {path}: {err}")))?;
        kaleidl::load_profile_compiled(&bytes).map_err(|err| fail(err.to_string()))
    } else {
        kaleidl::load_profile(path).map_err(|err| fail(err.to_string()))
    }
}

/// Reads and parses a JSON file.
fn read_json(path: &str) -> std::result::Result<Value, Failure> {
    let source =
        std::fs::read_to_string(path).map_err(|err| fail(format!("cannot read {path}: {err}")))?;
    serde_json::from_str(&source).map_err(|err| fail(format!("{path}: {err}")))
}

/// The host label catalog (`--catalog`): a JSON object of message id ->
/// Fluent pattern; empty when absent.
fn read_catalog(path: Option<&str>) -> std::result::Result<HashMap<String, String>, Failure> {
    let Some(path) = path else {
        return Ok(HashMap::new());
    };
    let source =
        std::fs::read_to_string(path).map_err(|err| fail(format!("cannot read {path}: {err}")))?;
    serde_json::from_str(&source).map_err(|err| fail(format!("{path}: {err}")))
}

/// The document root: the `root` member when the document is an object
/// carrying one, the document itself otherwise.
fn document_root(document: &Value) -> &Value {
    if let Value::Object(object) = document {
        if let Some(root) = object.get("root") {
            return root;
        }
    }
    document
}

fn string_field(object: &Map<String, Value>, key: &str) -> String {
    object
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

fn optional_string(object: &Map<String, Value>, key: &str) -> Option<String> {
    object.get(key).and_then(Value::as_str).map(str::to_string)
}

/// Maps a document node to the engine's content element; every element
/// is a JSON object carrying a `type`.
fn parse_element(value: &Value) -> std::result::Result<Element, Failure> {
    let object = value
        .as_object()
        .filter(|object| object.get("type").is_some_and(|value| !value.is_null()))
        .ok_or_else(|| fail("a document element is a JSON object with a type"))?;
    let children = match object.get("children").and_then(Value::as_array) {
        Some(children) => children
            .iter()
            .map(parse_element)
            .collect::<std::result::Result<Vec<Element>, Failure>>()?,
        None => Vec::new(),
    };
    Ok(Element {
        etype: string_field(object, "type"),
        id: string_field(object, "id"),
        context: optional_string(object, "context"),
        definition: optional_string(object, "definition"),
        number: optional_string(object, "number"),
        target: optional_string(object, "target"),
        children,
    })
}

/// Loads the profile, reads the document, and labels its root element;
/// returns the labeled tree and the engine.
fn label_document(
    profile_path: &str,
    document_path: &str,
    compiled: bool,
    catalog_path: Option<&str>,
) -> std::result::Result<(Element, Engine), Failure> {
    let profile = load_profile_arg(profile_path, compiled)?;
    let document = read_json(document_path)?;
    let root = document_root(&document);
    let catalog = read_catalog(catalog_path)?;
    let tree = parse_element(root)?;
    let mut engine = Engine::new(profile, catalog).map_err(|err| fail(err.to_string()))?;
    engine.label(&tree).map_err(|err| fail(err.to_string()))?;
    Ok((tree, engine))
}

// ---------------------------------------------------------------------------
// Output surfaces.

/// The labels keyed by element id in document order — the order the
/// Ruby CLI's insertion-ordered map walks: an id keeps its first
/// position and takes the last label.
fn ordered_labels(tree: &Element, result: &LabelResult) -> Vec<(String, Label)> {
    let by_id = result.labels_by_element_id();
    let mut seen: HashSet<&str> = HashSet::new();
    let mut out = Vec::new();
    for element in tree.iter() {
        if element.id.is_empty() || !seen.insert(element.id.as_str()) {
            continue;
        }
        if let Some(label) = by_id.get(&element.id) {
            out.push((element.id.clone(), label.clone()));
        }
    }
    out
}

/// The two rendered forms of a label, the shape of the expected maps.
fn forms(label: &Label) -> Value {
    serde_json::json!({
        "assignment": &label.value,
        "reference": &label.reference,
    })
}

/// The full provenance record of every label, keyed by element id in
/// document order (the manifest shape).
fn manifest_map(labels: &[(String, Label)]) -> Map<String, Value> {
    let mut out = Map::new();
    for (id, label) in labels {
        out.insert(id.clone(), label.manifest());
    }
    out
}

// ---------------------------------------------------------------------------
// label / manifest

fn cmd_label(args: &[String]) -> std::result::Result<i32, Failure> {
    let parsed = InputArgs::parse(args, &["--catalog", "--format", "--compiled"])?;
    if parsed.help {
        println!("{LABEL_USAGE}");
        return Ok(0);
    }
    let format = parsed.format_or(&["json", "text", "manifest", "jsonld"], "json")?;
    let (profile_path, document_path) = parsed.pair(LABEL_USAGE)?;
    let (tree, engine) = label_document(
        profile_path,
        document_path,
        parsed.compiled,
        parsed.catalog.as_deref(),
    )?;
    let labels = ordered_labels(&tree, engine.result());
    match format.as_str() {
        "text" => {
            for (id, label) in &labels {
                println!("{id}\t{}\t{}", label.value, label.reference);
            }
        }
        "manifest" => println!("{}", Value::Object(manifest_map(&labels))),
        "jsonld" => print!("{}", engine.result().manifest_jsonld_json()),
        _ => {
            let mut out = Map::new();
            for (id, label) in &labels {
                out.insert(id.clone(), forms(label));
            }
            println!("{}", Value::Object(out));
        }
    }
    Ok(0)
}

fn cmd_manifest(args: &[String]) -> std::result::Result<i32, Failure> {
    let parsed = InputArgs::parse(args, &["--catalog", "--compiled", "--format"])?;
    if parsed.help {
        println!("{MANIFEST_USAGE}");
        return Ok(0);
    }
    let format = parsed.format_or(&["json", "jsonld"], "json")?;
    let (profile_path, document_path) = parsed.pair(MANIFEST_USAGE)?;
    let (tree, engine) = label_document(
        profile_path,
        document_path,
        parsed.compiled,
        parsed.catalog.as_deref(),
    )?;
    if format == "jsonld" {
        print!("{}", engine.result().manifest_jsonld_json());
        return Ok(0);
    }
    let labels = ordered_labels(&tree, engine.result());
    println!("{}", Value::Object(manifest_map(&labels)));
    Ok(0)
}

// ---------------------------------------------------------------------------
// verify

/// The labels a document carries, keyed by id in encounter order; each
/// record is the carried `{assignment, reference}` object.
#[derive(Default)]
struct FoundLabels {
    entries: Vec<(String, Map<String, Value>)>,
    index: HashMap<String, usize>,
}

impl FoundLabels {
    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn len(&self) -> usize {
        self.entries.len()
    }

    fn get(&self, id: &str) -> Option<&Map<String, Value>> {
        self.index.get(id).map(|&index| &self.entries[index].1)
    }

    /// Records `record` under `id`: an existing id keeps its position
    /// and takes the new record (Ruby hash assignment).
    fn insert(&mut self, id: String, record: Map<String, Value>) {
        match self.index.get(&id) {
            Some(&index) => self.entries[index].1 = record,
            None => {
                self.index.insert(id.clone(), self.entries.len());
                self.entries.push((id, record));
            }
        }
    }
}

/// One carried label normalized to `{assignment, reference}`: a string
/// is an assignment; an object keeps its `assignment` / `reference`
/// fields; anything else is no label.
fn found_record(value: &Value) -> Option<Map<String, Value>> {
    match value {
        Value::String(text) => {
            let mut record = Map::new();
            record.insert("assignment".to_string(), Value::String(text.clone()));
            Some(record)
        }
        Value::Object(object) => {
            let mut record = Map::new();
            for key in ["assignment", "reference"] {
                if let Some(field) = object.get(key) {
                    record.insert(key.to_string(), field.clone());
                }
            }
            if record.is_empty() {
                None
            } else {
                Some(record)
            }
        }
        _ => None,
    }
}

/// The labels a tree carries on its elements: any element's `label` (a
/// string or an `{assignment, reference}` object) or its
/// `kaleidl-assignment` / `kaleidl-reference` fields, keyed by id.
fn found_in_tree(value: &Value) -> FoundLabels {
    let mut found = FoundLabels::default();
    collect_found(value, &mut found);
    found
}

fn collect_found(node: &Value, found: &mut FoundLabels) {
    let Some(object) = node.as_object() else {
        return;
    };
    let record = object.get("label").and_then(found_record).or_else(|| {
        (object.contains_key("kaleidl-assignment") || object.contains_key("kaleidl-reference"))
            .then(|| {
                let mut record = Map::new();
                for (key, field) in [
                    ("assignment", "kaleidl-assignment"),
                    ("reference", "kaleidl-reference"),
                ] {
                    record.insert(
                        key.to_string(),
                        object.get(field).cloned().unwrap_or(Value::Null),
                    );
                }
                record
            })
    });
    if let Some(record) = record {
        if let Some(id) = object
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
        {
            found.insert(id.to_string(), record);
        }
    }
    if let Some(children) = object.get("children").and_then(Value::as_array) {
        for child in children {
            collect_found(child, found);
        }
    }
}

/// A `{id => label}` map from `--labels`, each label a string or an
/// `{assignment, reference}` object.
fn found_from_map(map: &Value) -> std::result::Result<FoundLabels, Failure> {
    let object = map
        .as_object()
        .ok_or_else(|| fail("--labels must be a JSON object: element id -> label"))?;
    let mut found = FoundLabels::default();
    for (id, value) in object {
        found.insert(id.clone(), found_record(value).unwrap_or_default());
    }
    Ok(found)
}

/// Every element whose carried label differs from what the profile
/// produces: `changed` (assignment or carried reference differs),
/// `missing` (the profile labels the element, the document carries no
/// label) or `unexpected` (the document carries a label the profile
/// does not give).
fn verify_drift(
    tree: &Element,
    found: &FoundLabels,
    expected: &HashMap<String, Label>,
) -> Vec<Value> {
    let mut drift = Vec::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for element in tree.iter() {
        if element.id.is_empty() || !seen.insert(element.id.as_str()) {
            continue;
        }
        compare_label(
            &element.id,
            found.get(&element.id),
            expected.get(&element.id),
            &mut drift,
        );
    }
    for (id, _) in &found.entries {
        if !seen.contains(id.as_str()) {
            drift.push(verify_entry("unexpected", id, found.get(id), None));
        }
    }
    drift
}

fn compare_label(
    id: &str,
    found: Option<&Map<String, Value>>,
    expected: Option<&Label>,
    drift: &mut Vec<Value>,
) {
    match (found, expected) {
        (Some(found), None) => drift.push(verify_entry("unexpected", id, Some(found), None)),
        (None, Some(expected)) => drift.push(verify_entry("missing", id, None, Some(expected))),
        (Some(found), Some(expected)) => {
            let assignment_differs =
                found.get("assignment").and_then(Value::as_str) != Some(expected.value.as_str());
            let reference_differs = found.contains_key("reference")
                && found.get("reference").and_then(Value::as_str)
                    != Some(expected.reference.as_str());
            if assignment_differs || reference_differs {
                drift.push(verify_entry("changed", id, Some(found), Some(expected)));
            }
        }
        (None, None) => {}
    }
}

fn verify_entry(
    kind: &str,
    id: &str,
    found: Option<&Map<String, Value>>,
    expected: Option<&Label>,
) -> Value {
    let mut entry = Map::new();
    entry.insert("id".to_string(), Value::String(id.to_string()));
    entry.insert("kind".to_string(), Value::String(kind.to_string()));
    entry.insert(
        "found".to_string(),
        found
            .map(|record| Value::Object(record.clone()))
            .unwrap_or(Value::Null),
    );
    match expected {
        Some(label) => {
            entry.insert(
                "expected".to_string(),
                serde_json::json!({
                    "assignment": &label.value,
                    "reference": &label.reference,
                }),
            );
            entry.insert(
                "provenance".to_string(),
                serde_json::json!({
                    "hierarchical": &label.hierarchical,
                    "sequence_value": &label.sequence_value,
                    "position": label.position,
                    "labeller_id": &label.labeller_id,
                }),
            );
        }
        None => {
            entry.insert("expected".to_string(), Value::Null);
            entry.insert("provenance".to_string(), Value::Null);
        }
    }
    Value::Object(entry)
}

/// One field of a JSON record rendered the way Ruby interpolates it
/// (`nil` -> "").
fn field(value: &Value, key: &str) -> String {
    match value.get(key) {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(other) => other.to_string(),
    }
}

fn verify_line(entry: &Value) -> String {
    let kind = entry["kind"].as_str().unwrap_or("");
    let id = entry["id"].as_str().unwrap_or("");
    let found = &entry["found"];
    let expected = &entry["expected"];
    let provenance = &entry["provenance"];
    format!(
        "{kind}\t{id}\tfound={}\texpected={}\tfound_reference={}\texpected_reference={}\
         \tlabeller={}\thierarchical={}\tsequence_value={}\tposition={}",
        field(found, "assignment"),
        field(expected, "assignment"),
        field(found, "reference"),
        field(expected, "reference"),
        field(provenance, "labeller_id"),
        field(provenance, "hierarchical"),
        field(provenance, "sequence_value"),
        field(provenance, "position"),
    )
}

fn cmd_verify(args: &[String]) -> std::result::Result<i32, Failure> {
    let parsed = InputArgs::parse(args, &["--labels", "--catalog", "--format", "--compiled"])?;
    if parsed.help {
        println!("{VERIFY_USAGE}");
        return Ok(0);
    }
    let format = parsed.format_or(&["text", "json"], "text")?;
    let (profile_path, document_path) = parsed.pair(VERIFY_USAGE)?;
    let profile = load_profile_arg(profile_path, parsed.compiled)?;
    let document = read_json(document_path)?;
    let root = document_root(&document);
    let catalog = read_catalog(parsed.catalog.as_deref())?;
    let tree = parse_element(root)?;
    let mut engine = Engine::new(profile, catalog).map_err(|err| fail(err.to_string()))?;
    engine.label(&tree).map_err(|err| fail(err.to_string()))?;
    let expected = engine.result().labels_by_element_id();
    let found = match parsed.labels.as_deref() {
        Some(path) => found_from_map(&read_json(path)?)?,
        None => found_in_tree(root),
    };
    if found.is_empty() {
        return Err(fail(format!(
            "no labels found in {document_path} (put label fields on the elements or pass --labels FILE)"
        )));
    }
    let drift = verify_drift(&tree, &found, expected);
    if format == "json" {
        let report = serde_json::json!({
            "ok": drift.is_empty(),
            "checked": found.len(),
            "drift": drift,
        });
        println!("{report}");
    } else if drift.is_empty() {
        println!("ok\t{} labels", found.len());
    } else {
        for entry in &drift {
            println!("{}", verify_line(entry));
        }
        println!("drift\t{} of {} labels", drift.len(), found.len());
    }
    Ok(if drift.is_empty() { 0 } else { 1 })
}

// ---------------------------------------------------------------------------
// compile / to-lml / validate / lint

fn cmd_compile(args: &[String]) -> std::result::Result<i32, Failure> {
    if args.iter().any(|arg| is_help(arg)) {
        println!("{COMPILE_USAGE}");
        return Ok(0);
    }
    let Some(profile_path) = args.first() else {
        return Err(usage(COMPILE_USAGE));
    };
    let out_path = args.get(1).map(String::as_str);
    let profile = kaleidl::load_profile(profile_path).map_err(|err| fail(err.to_string()))?;
    let bytes = kaleidl::profile_to_compiled(&profile).map_err(|err| fail(err.to_string()))?;
    match out_path {
        Some(out) => {
            std::fs::write(out, &bytes)
                .map_err(|err| fail(format!("cannot write {out}: {err}")))?;
            println!(
                "{out}\t{} bytes\t{}",
                bytes.len(),
                kaleidl::COMPILED_PROFILE_SCHEMA
            );
        }
        None => {
            let text = String::from_utf8(bytes).map_err(|err| fail(err.to_string()))?;
            print!("{text}");
            if !text.ends_with('\n') {
                println!();
            }
        }
    }
    Ok(0)
}

fn cmd_to_lml(args: &[String]) -> std::result::Result<i32, Failure> {
    if args.iter().any(|arg| is_help(arg)) {
        println!("{TO_LML_USAGE}");
        return Ok(0);
    }
    let Some(profile_path) = args.first() else {
        return Err(usage(TO_LML_USAGE));
    };
    let profile = kaleidl::load_profile(profile_path).map_err(|err| fail(err.to_string()))?;
    let lml = kaleidl::profile_to_lml(&profile).map_err(|err| fail(err.to_string()))?;
    print!("{lml}");
    if !lml.ends_with('\n') {
        println!();
    }
    Ok(0)
}

fn cmd_validate(args: &[String]) -> std::result::Result<i32, Failure> {
    if args.iter().any(|arg| is_help(arg)) {
        println!("{VALIDATE_USAGE}");
        return Ok(0);
    }
    if args.is_empty() {
        return Err(usage(VALIDATE_USAGE));
    }
    let mut status = 0;
    for path in args {
        match kaleidl::load_profile(path) {
            Ok(profile) => println!("ok\t{path}\t{} instances", profile.instances.len()),
            Err(err) => {
                eprintln!("kaleidl: {path}: {err}");
                status = 1;
            }
        }
    }
    Ok(status)
}

fn cmd_lint(args: &[String]) -> std::result::Result<i32, Failure> {
    let mut format = "text".to_string();
    let mut positional: Vec<String> = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        let option = arg.split_once('=').map_or(arg, |(option, _)| option);
        if is_help(arg) {
            println!("{LINT_USAGE}");
            return Ok(0);
        } else if option == "--format" {
            let value = option_value(args, &mut index, "--format")?;
            if value != "text" && value != "json" {
                return Err(fail(format!("invalid argument: --format {value}")));
            }
            format = value;
        } else if arg.starts_with('-') && arg != "-" {
            return Err(fail(format!("invalid option: {arg}")));
        } else {
            positional.push(arg.to_string());
        }
        index += 1;
    }
    if positional.is_empty() {
        return Err(usage(LINT_USAGE));
    }
    let mut results: Vec<(String, Vec<Finding>)> = Vec::new();
    for path in &positional {
        let profile = kaleidl::load_profile(path).map_err(|err| fail(err.to_string()))?;
        results.push((path.clone(), kaleidl::lint(&profile)));
    }
    if format == "json" {
        let mut out = Map::new();
        for (path, findings) in &results {
            let value = serde_json::to_value(findings).map_err(|err| fail(err.to_string()))?;
            out.insert(path.clone(), value);
        }
        println!("{}", Value::Object(out));
    } else {
        for (path, findings) in &results {
            if findings.is_empty() {
                println!("{path}\tok\t0 findings");
            } else {
                for finding in findings {
                    println!(
                        "{path}\t{}\t{}\t{}\t{}",
                        finding.severity,
                        finding.code,
                        finding.instance.as_deref().unwrap_or(""),
                        finding.message
                    );
                }
            }
        }
    }
    let has_error = results
        .iter()
        .flat_map(|(_, findings)| findings)
        .any(|finding| finding.severity == "error");
    Ok(if has_error { 1 } else { 0 })
}

// ---------------------------------------------------------------------------
// relabel (the fuzzer's deterministic incremental-relabel check)

/// The fuzzer's edit (tools/fuzz.sh --relabel): the root's first child —
/// or the root when it has no children — replaced by itself plus one
/// appended copy of its first child, its id suffixed `--added`.
fn fuzz_edit(root: &Value) -> (Vec<usize>, Value, Value) {
    let has_children = root["children"]
        .as_array()
        .is_some_and(|children| !children.is_empty());
    let path: Vec<usize> = if has_children { vec![0] } else { vec![] };
    let node = if has_children {
        &root["children"][0]
    } else {
        root
    };
    let mut replacement = node.clone();
    let mut template = replacement["children"]
        .as_array()
        .and_then(|children| children.first())
        .cloned()
        .unwrap_or_else(|| {
            let mut stripped = replacement.clone();
            stripped["children"] = serde_json::json!([]);
            stripped
        });
    template["id"] = serde_json::json!(format!("{}--added", template["id"].as_str().unwrap_or("")));
    template["children"] = serde_json::json!([]);
    match replacement["children"].as_array_mut() {
        Some(children) => children.push(template),
        None => replacement["children"] = serde_json::json!([template]),
    }
    let mut edited = root.clone();
    if has_children {
        edited["children"][0] = replacement.clone();
    } else {
        edited = replacement.clone();
    }
    (path, replacement, edited)
}

fn cmd_relabel(args: &[String]) -> std::result::Result<i32, Failure> {
    let parsed = InputArgs::parse(args, &["--catalog", "--compiled", "--manifest", "--format"])?;
    if parsed.help {
        println!("{RELABEL_USAGE}");
        return Ok(0);
    }
    let format = parsed.format_or(
        &["json", "manifest"],
        if parsed.manifest { "manifest" } else { "json" },
    )?;
    let (profile_path, document_path) = parsed.pair(RELABEL_USAGE)?;
    let profile = load_profile_arg(profile_path, parsed.compiled)?;
    let document = read_json(document_path)?;
    let root = document_root(&document);
    let catalog = read_catalog(parsed.catalog.as_deref())?;
    let tree = parse_element(root)?;
    let (path, replacement, edited) = fuzz_edit(root);
    let replacement = parse_element(&replacement)?;
    let edited_tree = parse_element(&edited)?;

    let mut session = Session::label(profile.clone(), catalog.clone(), tree)
        .map_err(|err| fail(format!("label failed: {err}")))?;
    session
        .relabel(&path, replacement)
        .map_err(|err| fail(format!("relabel failed: {err}")))?;
    let mut full = Engine::new(profile, catalog).map_err(|err| fail(err.to_string()))?;
    full.label(&edited_tree)
        .map_err(|err| fail(format!("full label failed: {err}")))?;
    let drifted = session.result().iter().ne(full.result().iter())
        || session.result().manifest() != full.result().manifest();
    if drifted {
        eprintln!("relabel drifted from a full label at {path:?}");
        eprintln!("relabel:\n{}", session.result().manifest_json());
        eprintln!("full:\n{}", full.result().manifest_json());
        return Ok(1);
    }
    if format == "manifest" {
        println!("{}", session.result().manifest());
    } else {
        let mut out = Map::new();
        for label in session.result().iter() {
            if let Some(id) = label.content_element.as_deref().filter(|id| !id.is_empty()) {
                out.insert(id.to_string(), forms(label));
            }
        }
        println!("{}", Value::Object(out));
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// diff (kaleidl/kaleidl-rs#136) / lint-document

/// The ids of `labels` in `result`'s plan (document) order: a repeated
/// id keeps its first position. With `exclude`, ids present there are
/// skipped (the old-only ids that follow the new profile's).
fn plan_order_ids(
    result: &LabelResult,
    labels: &HashMap<String, Label>,
    exclude: Option<&HashMap<String, Label>>,
) -> Vec<String> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut ids = Vec::new();
    for label in result.iter() {
        let Some(id) = label.content_element.as_deref().filter(|id| !id.is_empty()) else {
            continue;
        };
        if !labels.contains_key(id) {
            continue;
        }
        if exclude.is_some_and(|other| other.contains_key(id)) {
            continue;
        }
        if seen.insert(id) {
            ids.push(id.to_string());
        }
    }
    ids
}

/// Every differing field of every element id: new-profile plan order,
/// then the ids only the old profile labels in old-profile order;
/// per id the fields in the order assignment, reference, hierarchical,
/// anchor, only the differing ones.
fn diff_changes(old: &LabelResult, new: &LabelResult) -> Vec<Value> {
    let old_labels = old.labels_by_element_id();
    let new_labels = new.labels_by_element_id();
    let old_anchors = old.anchors_by_element_id();
    let new_anchors = new.anchors_by_element_id();
    let mut ids = plan_order_ids(new, new_labels, None);
    ids.extend(plan_order_ids(old, old_labels, Some(new_labels)));
    let mut changes = Vec::new();
    for id in ids {
        let old_label = old_labels.get(&id);
        let new_label = new_labels.get(&id);
        let mut compare = |field: &str, old_value: Option<&str>, new_value: Option<&str>| {
            if old_value != new_value {
                changes.push(serde_json::json!({
                    "element": id,
                    "field": field,
                    "old": old_value,
                    "new": new_value,
                }));
            }
        };
        compare(
            "assignment",
            old_label.map(|label| label.value.as_str()),
            new_label.map(|label| label.value.as_str()),
        );
        compare(
            "reference",
            old_label.map(|label| label.reference.as_str()),
            new_label.map(|label| label.reference.as_str()),
        );
        compare(
            "hierarchical",
            old_label.and_then(|label| label.hierarchical.as_deref()),
            new_label.and_then(|label| label.hierarchical.as_deref()),
        );
        compare(
            "anchor",
            old_anchors.get(&id).map(String::as_str),
            new_anchors.get(&id).map(String::as_str),
        );
    }
    changes
}

/// A JSON field rendered the way the text formats write a null: empty.
fn text_cell(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn cmd_diff(args: &[String]) -> std::result::Result<i32, Failure> {
    let parsed = InputArgs::parse(args, &["--format"])?;
    if parsed.help {
        println!("{DIFF_USAGE}");
        return Ok(0);
    }
    let format = parsed.format_or(&["text", "json"], "text")?;
    if parsed.positional.len() != 3 {
        return Err(usage(DIFF_USAGE));
    }
    let old_path = parsed.positional[0].as_str();
    let new_path = parsed.positional[1].as_str();
    let document_path = parsed.positional[2].as_str();
    let document = read_json(document_path)?;
    let tree = parse_element(document_root(&document))?;
    let mut results: Vec<LabelResult> = Vec::new();
    for profile_path in [old_path, new_path] {
        let profile = load_profile_arg(profile_path, false)?;
        let mut engine =
            Engine::new(profile, HashMap::new()).map_err(|err| fail(err.to_string()))?;
        engine.label(&tree).map_err(|err| fail(err.to_string()))?;
        results.push(engine.result().clone());
    }
    let changes = diff_changes(&results[0], &results[1]);
    if format == "json" {
        println!("{}", serde_json::json!({ "changes": changes }));
    } else {
        for change in &changes {
            println!(
                "{}\t{}\t{}\t{}",
                change["element"].as_str().unwrap_or(""),
                change["field"].as_str().unwrap_or(""),
                text_cell(&change["old"]),
                text_cell(&change["new"])
            );
        }
    }
    Ok(0)
}

fn cmd_lint_document(args: &[String]) -> std::result::Result<i32, Failure> {
    let parsed = InputArgs::parse(args, &["--format"])?;
    if parsed.help {
        println!("{LINT_DOCUMENT_USAGE}");
        return Ok(0);
    }
    let format = parsed.format_or(&["text", "json", "sarif"], "text")?;
    if parsed.positional.len() != 1 {
        return Err(usage(LINT_DOCUMENT_USAGE));
    }
    let document = read_json(&parsed.positional[0])?;
    let tree = parse_element(document_root(&document))?;
    let findings = kaleidl::lint_document(&tree);
    match format.as_str() {
        "json" => {
            let values: Vec<Value> = findings.iter().map(|finding| finding.to_json()).collect();
            println!("{}", Value::Array(values));
        }
        "sarif" => {
            let diagnostics = kaleidl::document_lint_diagnostics(&findings);
            let sarif = kaleidl::diagnostics_sarif(&diagnostics);
            println!("{}", sarif);
        }
        _ => {
            for finding in &findings {
                println!(
                    "{}\t{}\t{}\t{}",
                    finding.code,
                    finding.severity,
                    finding.element.as_deref().unwrap_or(""),
                    finding.message
                );
            }
        }
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// label-report (kaleidl/kaleidl-rs#156): the error-tolerant labeling
// report — the labels and anchors of the elements that rendered and the
// per-element errors, never aborting the run.

fn cmd_label_report(args: &[String]) -> std::result::Result<i32, Failure> {
    let parsed = InputArgs::parse(args, &["--catalog", "--compiled", "--format"])?;
    if parsed.help {
        println!("{LABEL_REPORT_USAGE}");
        return Ok(0);
    }
    let format = parsed.format_or(&["json", "text"], "json")?;
    let (profile_path, document_path) = parsed.pair(LABEL_REPORT_USAGE)?;
    let profile = load_profile_arg(profile_path, parsed.compiled)?;
    let document = read_json(document_path)?;
    let root = document_root(&document);
    let catalog = read_catalog(parsed.catalog.as_deref())?;
    let tree = parse_element(root)?;
    let mut engine = Engine::new(profile, catalog).map_err(|err| fail(err.to_string()))?;
    let report = engine.label_report(&tree);
    let labels_by_id = report.result.labels_by_element_id();
    let anchors_by_id = report.result.anchors_by_element_id();
    // Document order, the same rule as `label`: an id keeps its first
    // position and takes the last label; anchors accompany their labeled
    // element when it rendered one.
    let mut labels: Vec<(String, Label)> = Vec::new();
    let mut anchor_map = Map::new();
    let mut seen: HashSet<&str> = HashSet::new();
    for element in tree.iter() {
        if element.id.is_empty() || !seen.insert(element.id.as_str()) {
            continue;
        }
        if let Some(label) = labels_by_id.get(&element.id) {
            labels.push((element.id.clone(), label.clone()));
            if let Some(anchor) = anchors_by_id.get(&element.id) {
                anchor_map.insert(element.id.clone(), Value::String(anchor.clone()));
            }
        }
    }
    match format.as_str() {
        "text" => {
            for (id, label) in &labels {
                println!(
                    "label\t{id}\t{}\t{}\t{}",
                    label.value,
                    label.reference,
                    label.anchor.as_deref().unwrap_or("")
                );
            }
            for error in &report.errors {
                println!(
                    "error\t{}\t{}\t{}",
                    error.element.as_deref().unwrap_or(""),
                    error.code,
                    error.message
                );
            }
        }
        _ => {
            let mut label_map = Map::new();
            for (id, label) in &labels {
                label_map.insert(id.clone(), forms(label));
            }
            let errors: Vec<Value> = report
                .errors
                .iter()
                .map(kaleidl::LabelError::to_json)
                .collect();
            let out = serde_json::json!({
                "labels": Value::Object(label_map),
                "anchors": Value::Object(anchor_map),
                "errors": Value::Array(errors),
            });
            let text = serde_json::to_string_pretty(&out).map_err(|err| fail(err.to_string()))?;
            println!("{text}");
        }
    }
    Ok(0)
}

// ---------------------------------------------------------------------------
// profile list / init (kaleidl/kaleidl-rs#139): the convention profile
// library from kaleidl/kaleidl-testsuite, read through the core's
// catalogue accessors (kaleidl/kaleidl-rs#155).

fn cmd_profile(args: &[String]) -> std::result::Result<i32, Failure> {
    let Some(subcommand) = args.first() else {
        return Err(usage(PROFILE_USAGE));
    };
    match subcommand.as_str() {
        "list" => cmd_profile_list(&args[1..]),
        "help" | "--help" | "-h" => {
            println!("{PROFILE_USAGE}");
            Ok(0)
        }
        other => Err(Failure::new(
            format!("unknown profile subcommand {other:?} (see `kaleidl help`)"),
            2,
        )),
    }
}

/// One catalogue row rendered for the text listing: the description's
/// whitespace (the flavor definitions are multi-line) collapsed to
/// single spaces, so every entry stays on one tab-separated line.
fn catalogue_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn print_catalogue<T>(
    entries: &[T],
    json: bool,
    id: impl Fn(&T) -> &str,
    title: impl Fn(&T) -> &str,
    description: impl Fn(&T) -> &str,
) {
    if json {
        let entries: Vec<Value> = entries
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "id": id(entry),
                    "title": title(entry),
                    "description": description(entry),
                })
            })
            .collect();
        println!("{}", Value::Array(entries));
    } else {
        for entry in entries {
            println!(
                "{}\t{}\t{}",
                id(entry),
                catalogue_line(title(entry)),
                catalogue_line(description(entry))
            );
        }
    }
}

fn cmd_profile_list(args: &[String]) -> std::result::Result<i32, Failure> {
    let mut json = false;
    let mut conventions_flag = false;
    let mut flavors_flag = false;
    for arg in args {
        if is_help(arg) {
            println!("{PROFILE_USAGE}");
            return Ok(0);
        } else if arg == "--json" {
            json = true;
        } else if arg == "--conventions" {
            conventions_flag = true;
        } else if arg == "--flavors" {
            flavors_flag = true;
        } else if arg.starts_with('-') && arg != "-" {
            return Err(fail(format!("invalid option: {arg}")));
        } else {
            return Err(usage(PROFILE_USAGE));
        }
    }
    if conventions_flag && flavors_flag {
        return Err(Failure::new(
            "--conventions and --flavors are mutually exclusive",
            2,
        ));
    }
    if flavors_flag {
        let flavors = kaleidl::flavors();
        print_catalogue(
            &flavors,
            json,
            |flavor| &flavor.id,
            |flavor| &flavor.title,
            |flavor| &flavor.description,
        );
        return Ok(0);
    }
    let conventions = kaleidl::conventions();
    print_catalogue(
        &conventions,
        json,
        |convention| &convention.id,
        |convention| &convention.title,
        |convention| &convention.description,
    );
    Ok(0)
}

fn write_profile_source(source: &str, out_path: Option<&str>) -> std::result::Result<i32, Failure> {
    match out_path {
        Some(out) => {
            std::fs::write(out, source)
                .map_err(|err| fail(format!("cannot write {out}: {err}")))?;
        }
        None => print!("{source}"),
    }
    Ok(0)
}

fn cmd_init(args: &[String]) -> std::result::Result<i32, Failure> {
    let mut format = "lml".to_string();
    let mut out_path: Option<String> = None;
    let mut flavor_id: Option<String> = None;
    let mut positional: Vec<String> = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        let option = arg.split_once('=').map_or(arg, |(option, _)| option);
        if is_help(arg) {
            println!("{INIT_USAGE}");
            return Ok(0);
        } else if option == "--format" {
            let value = option_value(args, &mut index, "--format")?;
            if value != "lml" && value != "yaml" {
                return Err(fail(format!("invalid argument: --format {value}")));
            }
            format = value;
        } else if option == "--out" {
            out_path = Some(option_value(args, &mut index, "--out")?);
        } else if option == "--flavor" {
            flavor_id = Some(option_value(args, &mut index, "--flavor")?);
        } else if arg.starts_with('-') && arg != "-" {
            return Err(fail(format!("invalid option: {arg}")));
        } else {
            positional.push(arg.to_string());
        }
        index += 1;
    }
    if flavor_id.is_some() && !positional.is_empty() {
        return Err(Failure::new(
            "init takes either a convention argument or --flavor, not both",
            2,
        ));
    }
    if let Some(id) = flavor_id {
        let flavors = kaleidl::flavors();
        let Some(flavor) = flavors.iter().find(|flavor| flavor.id == id) else {
            let valid: Vec<&str> = flavors.iter().map(|flavor| flavor.id.as_str()).collect();
            return Err(Failure::new(
                format!("unknown flavor {id:?} (valid: {})", valid.join(", ")),
                2,
            ));
        };
        let source = if format == "yaml" {
            &flavor.yaml
        } else {
            &flavor.lml
        };
        return write_profile_source(source, out_path.as_deref());
    }
    if positional.len() != 1 {
        return Err(usage(INIT_USAGE));
    }
    let id = positional[0].as_str();
    let conventions = kaleidl::conventions();
    let Some(convention) = conventions.iter().find(|convention| convention.id == id) else {
        let valid: Vec<&str> = conventions
            .iter()
            .map(|convention| convention.id.as_str())
            .collect();
        return Err(Failure::new(
            format!("unknown convention {id:?} (valid: {})", valid.join(", ")),
            2,
        ));
    };
    let source = if format == "yaml" {
        &convention.yaml
    } else {
        &convention.lml
    };
    write_profile_source(source, out_path.as_deref())
}
