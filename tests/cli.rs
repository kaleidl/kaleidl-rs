//! The unified `kaleidl` CLI (kaleidl/kaleidl-rs#130): the built
//! binary mirrors kaleidl-ruby's `kaleidl` command over the core's
//! public APIs — label (JSON, text and manifest), verify, compile,
//! to-lml, validate, lint, manifest, relabel, version and help.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::{json, Value};

fn vectors() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

fn profile() -> String {
    format!("{}/profiles/iso_iec_label_style.yaml", vectors())
}

fn profile_lml() -> String {
    format!("{}/profiles/iso_iec_label_style.lml", vectors())
}

fn document() -> String {
    format!("{}/documents/golden-tree.json", vectors())
}

fn expected(name: &str) -> Value {
    let source = std::fs::read_to_string(format!("{}/expected/{name}", vectors()))
        .unwrap_or_else(|err| panic!("expected/{name}: {err}"));
    serde_json::from_str(&source).expect("expected JSON parses")
}

/// The JSON-LD envelope the format derives from a manifest map
/// (kaleidl/kaleidl-rs#161), built independently of the binary.
fn expected_jsonld(manifest: &Value) -> Value {
    let labels: Vec<Value> = manifest
        .as_object()
        .expect("manifest object")
        .iter()
        .map(|(id, record)| {
            json!({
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
        })
        .collect();
    json!({
        "@context": {
            "@vocab": "https://www.kaleidl.org/ns#",
            "labels": { "@container": "@list" }
        },
        "@type": "LabelManifest",
        "schema": "kaleidl-label-manifest-jsonld/1",
        "labels": labels,
    })
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kaleidl"))
        .args(args)
        .output()
        .expect("the kaleidl binary runs")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn scratch_dir(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("kaleidl-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("scratch dir creates");
    dir
}

fn write(dir: &Path, name: &str, content: &str) -> String {
    let path = dir.join(name);
    std::fs::write(&path, content).expect("scratch file writes");
    path.to_string_lossy().into_owned()
}

#[test]
fn label_prints_the_golden_tree_labels_keyed_by_element_id() {
    let want = expected("golden-tree-labels.json");
    for profile_path in [profile(), profile_lml()] {
        let output = run(&["label", &profile_path, &document()]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stderr(&output).is_empty(), "{}", stderr(&output));
        let got: Value = serde_json::from_str(&stdout(&output)).expect("label JSON");
        assert_eq!(got, want);
    }
}

#[test]
fn label_format_text_prints_id_assignment_reference_per_line() {
    let output = run(&["label", &profile(), &document(), "--format", "text"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let want = expected("golden-tree-labels.json");
    let rows: Vec<Vec<String>> = stdout(&output)
        .lines()
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect();
    assert_eq!(rows.len(), want.as_object().unwrap().len());
    for row in rows {
        assert_eq!(row.len(), 3, "{row:?}");
        let entry = &want[row[0].as_str()];
        assert_eq!(entry["assignment"], row[1]);
        assert_eq!(entry["reference"], row[2]);
    }
}

#[test]
fn label_format_manifest_prints_the_provenance_in_document_order() {
    let output = run(&["label", &profile(), &document(), "--format", "manifest"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let manifest: Value = serde_json::from_str(&stdout(&output)).expect("manifest JSON");
    let want = expected("golden-tree-labels.json");
    let keys: Vec<&str> = manifest
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let want_keys: Vec<&str> = want
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, want_keys);
    for (id, entry) in manifest.as_object().unwrap() {
        let fields: Vec<&str> = entry
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        assert_eq!(
            fields,
            [
                "assignment",
                "reference",
                "hierarchical",
                "sequence_value",
                "position",
                "labeller_id",
                "anchor"
            ],
            "{id}"
        );
        assert_eq!(entry["assignment"], want[id]["assignment"], "{id}");
        assert_eq!(entry["reference"], want[id]["reference"], "{id}");
    }
    assert_eq!(manifest["scope"]["hierarchical"], "1");
    assert_eq!(manifest["scope"]["sequence_value"], "1");
    assert_eq!(manifest["scope"]["position"], 1);
    assert_eq!(manifest["scope"]["labeller_id"], "clause_labeller");
    assert_eq!(manifest["general"]["hierarchical"], "1.1");
    assert_eq!(manifest["fig_arch"]["labeller_id"], "figure_labeller");
    assert_eq!(manifest["note_single"]["reference"], "Clause 2, NOTE");
}

#[test]
fn manifest_matches_the_label_manifest_format() {
    let manifest = run(&["manifest", &profile(), &document()]);
    assert!(manifest.status.success(), "{}", stderr(&manifest));
    let formatted = run(&["label", &profile(), &document(), "--format", "manifest"]);
    assert!(formatted.status.success(), "{}", stderr(&formatted));
    assert_eq!(stdout(&manifest), stdout(&formatted));
}

#[test]
fn label_applies_a_host_catalog() {
    let vocab = format!("{}/profiles/vocab-label-style.yaml", vectors());
    let tree = format!("{}/documents/vocab-tree.json", vectors());
    let catalog = format!("{}/documents/labels-fr.json", vectors());
    let output = run(&["label", &vocab, &tree, "--catalog", &catalog]);
    assert!(output.status.success(), "{}", stderr(&output));
    let got: Value = serde_json::from_str(&stdout(&output)).expect("label JSON");
    assert_eq!(got, expected("vocab-tree-labels-fr.json"));
}

#[test]
fn label_reads_a_compiled_profile() {
    let dir = scratch_dir("compiled");
    let output = run(&["compile", &profile_lml()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let compiled_text = stdout(&output);
    let compiled: Value = serde_json::from_str(&compiled_text).expect("compiled JSON");
    assert_eq!(compiled["schema"], "kaleidl-profile-compiled/1");
    assert!(compiled_text.ends_with('\n'));
    let compiled_path = write(&dir, "iso.kaleidl.json", &compiled_text);

    let output = run(&["label", "--compiled", &compiled_path, &document()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let got: Value = serde_json::from_str(&stdout(&output)).expect("label JSON");
    assert_eq!(got, expected("golden-tree-labels.json"));

    let foreign = write(
        &dir,
        "foreign.json",
        r#"{"schema":"kaleidl-profile-compiled/2","instances":[]}"#,
    );
    let output = run(&["label", "--compiled", &foreign, &document()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("unsupported compiled profile schema"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn label_errors_match_the_ruby_cli() {
    let dir = scratch_dir("label-errors");
    let no_type = write(&dir, "no-type.json", r#"{"children":[]}"#);
    let output = run(&["label", &profile(), &no_type]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("a document element is a JSON object with a type"),
        "{}",
        stderr(&output)
    );

    let output = run(&["label", &profile()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl label"),
        "{}",
        stderr(&output)
    );

    let output = run(&["label", &profile(), "/nonexistent/document.json"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).starts_with("kaleidl: "),
        "{}",
        stderr(&output)
    );
}

#[test]
fn verify_passes_when_every_carried_label_matches() {
    let dir = scratch_dir("verify-ok");
    let want = expected("golden-tree-labels.json");
    let count = want.as_object().unwrap().len();
    let labels = write(&dir, "labels.json", &want.to_string());
    let output = run(&["verify", &profile(), &document(), "--labels", &labels]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), format!("ok\t{count} labels\n"));
}

#[test]
fn verify_reports_changed_missing_and_unexpected_labels() {
    let dir = scratch_dir("verify-drift");
    let want = expected("golden-tree-labels.json");
    let count = want.as_object().unwrap().len();

    let mut altered = want.clone();
    altered["general"]["assignment"] = json!("1.99");
    let labels = write(&dir, "changed.json", &altered.to_string());
    let output = run(&["verify", &profile(), &document(), "--labels", &labels]);
    assert_eq!(output.status.code(), Some(1));
    let lines: Vec<String> = stdout(&output).lines().map(str::to_string).collect();
    assert_eq!(
        lines[0].split('\t').collect::<Vec<_>>(),
        [
            "changed",
            "general",
            "found=1.99",
            "expected=1.1",
            "found_reference=1.1",
            "expected_reference=1.1",
            "labeller=subclause_labeller",
            "hierarchical=1.1",
            "sequence_value=1",
            "position=1"
        ]
    );
    assert_eq!(
        lines.last().unwrap(),
        &format!("drift\t1 of {count} labels")
    );

    let mut altered = want.clone();
    altered["note_single"]["reference"] = json!("Clause 9, NOTE");
    let labels = write(&dir, "reference.json", &altered.to_string());
    let output = run(&["verify", &profile(), &document(), "--labels", &labels]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains(
            "changed\tnote_single\tfound=NOTE\texpected=NOTE\tfound_reference=Clause 9, NOTE\t"
        ),
        "{}",
        stdout(&output)
    );

    let mut altered = want.clone();
    altered.as_object_mut().unwrap().remove("fig_arch");
    let labels = write(&dir, "missing.json", &altered.to_string());
    let output = run(&["verify", &profile(), &document(), "--labels", &labels]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output)
            .contains("missing\tfig_arch\tfound=\texpected=Figure 1\tfound_reference=\t"),
        "{}",
        stdout(&output)
    );
    assert!(
        stdout(&output).contains("labeller=figure_labeller"),
        "{}",
        stdout(&output)
    );

    let mut altered = want.clone();
    altered["doc"] = json!("0");
    let labels = write(&dir, "unexpected.json", &altered.to_string());
    let output = run(&["verify", &profile(), &document(), "--labels", &labels]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains("unexpected\tdoc\tfound=0\texpected="),
        "{}",
        stdout(&output)
    );
}

#[test]
fn verify_prints_a_machine_report_with_format_json() {
    let dir = scratch_dir("verify-json");
    let mut altered = expected("golden-tree-labels.json");
    let count = altered.as_object().unwrap().len();
    altered["general"]["assignment"] = json!("1.99");
    let labels = write(&dir, "altered.json", &altered.to_string());
    let output = run(&[
        "verify",
        &profile(),
        &document(),
        "--labels",
        &labels,
        "--format",
        "json",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_str(&stdout(&output)).expect("verify report");
    assert_eq!(report["ok"], false);
    assert_eq!(report["checked"], count);
    let drift = report["drift"].as_array().unwrap();
    assert_eq!(drift.len(), 1);
    assert_eq!(drift[0]["id"], "general");
    assert_eq!(drift[0]["kind"], "changed");
    assert_eq!(
        drift[0]["found"],
        json!({"assignment": "1.99", "reference": "1.1"})
    );
    assert_eq!(
        drift[0]["expected"],
        json!({"assignment": "1.1", "reference": "1.1"})
    );
    assert_eq!(drift[0]["provenance"]["labeller_id"], "subclause_labeller");
    assert_eq!(drift[0]["provenance"]["hierarchical"], "1.1");
}

#[test]
fn verify_reads_the_labels_carried_on_the_tree_elements() {
    let dir = scratch_dir("verify-tree");
    let want = expected("golden-tree-labels.json");
    let count = want.as_object().unwrap().len();
    let mut tree: Value =
        serde_json::from_str(&std::fs::read_to_string(document()).expect("document"))
            .expect("document JSON");
    attach(&mut tree["root"], &want);
    let path = write(&dir, "carried.json", &tree.to_string());
    let output = run(&["verify", &profile(), &path]);
    assert!(output.status.success(), "{}", stdout(&output));
    assert_eq!(stdout(&output), format!("ok\t{count} labels\n"));
}

fn attach(node: &mut Value, want: &Value) {
    let id = node["id"].as_str().unwrap_or("").to_string();
    if let Some(label) = want.get(id.as_str()) {
        if id == "general" {
            node["kaleidl-assignment"] = label["assignment"].clone();
            node["kaleidl-reference"] = label["reference"].clone();
        } else {
            node["label"] = label["assignment"].clone();
        }
    }
    if let Some(children) = node["children"].as_array_mut() {
        for child in children {
            attach(child, want);
        }
    }
}

#[test]
fn verify_fails_when_the_document_carries_no_labels() {
    let output = run(&["verify", &profile(), &document()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(&format!("no labels found in {}", document())),
        "{}",
        stderr(&output)
    );

    let output = run(&["verify", &profile()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl verify"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn verify_works_from_a_compiled_profile() {
    let dir = scratch_dir("verify-compiled");
    let compiled = stdout(&run(&["compile", &profile_lml()]));
    let compiled_path = write(&dir, "iso.kaleidl.json", &compiled);
    let want = expected("golden-tree-labels.json");
    let count = want.as_object().unwrap().len();
    let labels = write(&dir, "labels.json", &want.to_string());
    let output = run(&[
        "verify",
        "--compiled",
        &compiled_path,
        &document(),
        "--labels",
        &labels,
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), format!("ok\t{count} labels\n"));
}

#[test]
fn compile_writes_the_cache_form_and_reports_the_written_file() {
    let dir = scratch_dir("compile");
    let out_path = dir.join("iso.kaleidl.json");
    let out_arg = out_path.to_string_lossy().into_owned();
    let output = run(&["compile", &profile_lml(), &out_arg]);
    assert!(output.status.success(), "{}", stderr(&output));
    let bytes = std::fs::read(&out_path).expect("compiled file");
    let compiled: Value = serde_json::from_slice(&bytes).expect("compiled JSON");
    assert_eq!(compiled["schema"], "kaleidl-profile-compiled/1");
    assert_eq!(
        stdout(&output),
        format!(
            "{out_arg}\t{} bytes\tkaleidl-profile-compiled/1\n",
            bytes.len()
        )
    );

    let output = run(&["compile"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl compile"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn to_lml_prints_the_canonical_lml_realization() {
    let output = run(&["to-lml", &profile()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let lml = stdout(&output);
    assert!(lml.ends_with('\n'));
    let loaded = kaleidl::load_profile(&profile()).expect("profile loads");
    assert_eq!(lml, kaleidl::profile_to_lml(&loaded).expect("LML writes"));
    assert_eq!(kaleidl::load_lml(&lml).expect("LML reloads"), loaded);

    let output = run(&["to-lml"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl to-lml"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn validate_reports_each_profile_and_exits_1_on_a_bad_one() {
    let output = run(&["validate", &profile(), &profile_lml()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let lines: Vec<String> = stdout(&output).lines().map(str::to_string).collect();
    assert_eq!(lines.len(), 2);
    assert!(
        lines[0].starts_with(&format!("ok\t{}\t", profile())),
        "{}",
        lines[0]
    );
    assert!(lines[0].ends_with(" instances"));

    let dir = scratch_dir("validate");
    let broken = write(&dir, "broken.yaml", "schema: not-a-schema\ninstances: []\n");
    let output = run(&["validate", &broken, &profile()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(&format!("kaleidl: {broken}: ")),
        "{}",
        stderr(&output)
    );
    assert!(
        stdout(&output).contains(&format!("ok\t{}\t", profile())),
        "{}",
        stdout(&output)
    );

    let output = run(&["validate"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl validate"),
        "{}",
        stderr(&output)
    );
}

const SMELLY: &str = "\
schema: mn112/1
instances:
- name: Style
  type: LabelStyle
  properties:
    name: \"Lint style\"
    contexts: [ref: DocContext]
    labellers: [\"id:clause_labeller\"]
- name: DocContext
  type: LabelContext
  properties: { name: doc }
- name: clause_labeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
- name: dead_labeller
  type: Labeller
  properties: { id: dead, context: {ref: DocContext}, type: figure }
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: \"%n\" }
- name: DecimalNumericSequence
  type: NumericSequence
  properties: { format: decimal }
";

#[test]
fn lint_reports_findings_and_exits_1_on_an_error() {
    let output = run(&["lint", &profile()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), format!("{}\tok\t0 findings\n", profile()));

    let vocab = format!("{}/profiles/vocab-label-style.yaml", vectors());
    let output = run(&["lint", &vocab]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("\twarning\tcontext_without_labeller\tAnnexClauseContext\t"),
        "{}",
        stdout(&output)
    );

    let dir = scratch_dir("lint");
    let smelly = write(&dir, "smelly.yaml", SMELLY);
    let output = run(&["lint", &smelly, "--format", "json"]);
    assert_eq!(output.status.code(), Some(1));
    let report: Value = serde_json::from_str(&stdout(&output)).expect("lint JSON");
    let findings = report[smelly.as_str()].as_array().unwrap();
    assert_eq!(findings.first().unwrap()["severity"], "error");
    let dead: Vec<&str> = findings
        .iter()
        .filter(|finding| finding["instance"] == "dead_labeller")
        .map(|finding| finding["code"].as_str().unwrap())
        .collect();
    assert_eq!(dead, ["labeller_without_template", "unreachable_instance"]);
    let shadows: Vec<&str> = findings
        .iter()
        .filter(|finding| finding["instance"] == "DecimalNumericSequence")
        .map(|finding| finding["code"].as_str().unwrap())
        .collect();
    assert_eq!(shadows, ["sequence_shadows_builtin"]);

    let output = run(&["lint", &smelly]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stdout(&output).contains(&format!(
            "{smelly}\terror\tlabeller_without_template\tdead_labeller\t"
        )),
        "{}",
        stdout(&output)
    );

    let output = run(&["lint"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl lint"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn relabel_prints_the_edited_documents_labels() {
    let output = run(&["relabel", &profile(), &document()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let labels: Value = serde_json::from_str(&stdout(&output)).expect("relabel JSON");
    let want = expected("golden-tree-labels.json");
    for (id, entry) in want.as_object().unwrap() {
        assert_eq!(labels[id], *entry, "{id}");
    }
    // The fuzzer's edit appends one copy of the first child's first
    // child ("general") with its id suffixed "--added"; it carries the
    // same declared context, so it labels like its source.
    assert_eq!(labels["general--added"], labels["general"]);

    let output = run(&["relabel", &profile(), &document(), "--manifest"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let manifest: Value = serde_json::from_str(&stdout(&output)).expect("relabel manifest");
    assert_eq!(
        manifest["general--added"], manifest["general"],
        "the edited tree's manifest carries the added element's provenance"
    );
    assert_eq!(
        manifest["general--added"]["labeller_id"],
        "subclause_labeller"
    );
}

#[test]
fn version_help_and_unknown_commands() {
    let version = env!("CARGO_PKG_VERSION");
    let expected_version = format!("kaleidl {version} (engine {version})\n");
    for command in ["version", "--version", "-v"] {
        let output = run(&[command]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert_eq!(stdout(&output), expected_version);
    }

    let output = run(&["help"]);
    assert!(output.status.success());
    assert!(stdout(&output).contains("usage: kaleidl <command>"));
    let output = run(&["--help"]);
    assert!(output.status.success());
    assert!(stdout(&output).contains("usage: kaleidl <command>"));

    let output = run(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("no command given"),
        "{}",
        stderr(&output)
    );

    let output = run(&["frobnicate"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains(r#"unknown command "frobnicate""#),
        "{}",
        stderr(&output)
    );
}

// ---------------------------------------------------------------------------
// diff / lint-document (kaleidl/kaleidl-rs#136)

const ANCHOR_PROFILE: &str = "\
schema: mn112/1
instances:
- name: DocContext
  type: LabelContext
  properties: { name: document }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    global_template: [ref: ClauseGlobalTemplate]
    anchor: \"clause-%h\"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: \"%n\" }
- name: ClauseGlobalTemplate
  type: LabelTemplate
  properties: { pattern: \"Clause %n\" }
";

#[test]
fn manifest_and_label_manifest_include_the_anchor() {
    let dir = scratch_dir("manifest-anchor");
    let profile = write(&dir, "anchor.yaml", ANCHOR_PROFILE);
    let document = write(
        &dir,
        "document.json",
        r#"{"root":{"type":"document","id":"doc","context":"DocContext",
           "children":[{"type":"clause","id":"c1"},{"type":"clause","id":"c2"}]}}"#,
    );
    let manifest = run(&["manifest", &profile, &document]);
    assert!(manifest.status.success(), "{}", stderr(&manifest));
    let manifest_json: Value = serde_json::from_str(&stdout(&manifest)).expect("manifest JSON");
    assert_eq!(manifest_json["c1"]["anchor"], "clause-1");
    assert_eq!(manifest_json["c2"]["anchor"], "clause-2");
    assert_eq!(manifest_json["c1"]["assignment"], "1");
    assert_eq!(manifest_json["c2"]["reference"], "Clause 2");

    let formatted = run(&["label", &profile, &document, "--format", "manifest"]);
    assert!(formatted.status.success(), "{}", stderr(&formatted));
    assert_eq!(stdout(&manifest), stdout(&formatted));

    // The plain JSON label map keeps its two forms.
    let labels = run(&["label", &profile, &document]);
    assert!(labels.status.success(), "{}", stderr(&labels));
    let map: Value = serde_json::from_str(&stdout(&labels)).expect("labels JSON");
    assert_eq!(
        map,
        json!({
            "c1": {"assignment": "1", "reference": "Clause 1"},
            "c2": {"assignment": "2", "reference": "Clause 2"},
        })
    );
}

// ---------------------------------------------------------------------------
// JSON-LD label manifest (kaleidl/kaleidl-rs#161).

#[test]
fn manifest_format_jsonld_prints_the_jsonld_label_manifest() {
    let output = run(&["manifest", &profile(), &document(), "--format", "jsonld"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.ends_with('\n'), "{text:?}");
    assert!(!text.ends_with("\n\n"), "exactly one trailing newline");

    let got: Value = serde_json::from_str(&text).expect("JSON-LD JSON");
    let want = expected_jsonld(&expected("golden-tree-manifest.json"));
    assert_eq!(
        serde_json::to_string(&got).unwrap(),
        serde_json::to_string(&want).unwrap()
    );
    assert_eq!(
        text,
        format!("{}\n", serde_json::to_string_pretty(&want).unwrap())
    );
    let keys: Vec<&str> = got
        .as_object()
        .expect("JSON-LD object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(keys, ["@context", "@type", "schema", "labels"]);
    assert_eq!(got["@type"], "LabelManifest");
    assert_eq!(got["schema"], "kaleidl-label-manifest-jsonld/1");
    assert_eq!(
        got["@context"],
        json!({
            "@vocab": "https://www.kaleidl.org/ns#",
            "labels": { "@container": "@list" }
        })
    );
    let first = &got["labels"][0];
    let entry_keys: Vec<&str> = first
        .as_object()
        .expect("entry object")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        entry_keys,
        [
            "@type",
            "element",
            "assignment",
            "reference",
            "hierarchical",
            "sequence_value",
            "position",
            "labeller_id",
            "anchor"
        ]
    );
    assert_eq!(
        first,
        &json!({
            "@type": "ElementLabel",
            "element": "scope",
            "assignment": "1",
            "reference": "Clause 1",
            "hierarchical": "1",
            "sequence_value": "1",
            "position": 1,
            "labeller_id": "clause_labeller",
            "anchor": null,
        })
    );

    // `label --format jsonld` prints the same JSON-LD manifest.
    let formatted = run(&["label", &profile(), &document(), "--format", "jsonld"]);
    assert!(formatted.status.success(), "{}", stderr(&formatted));
    assert_eq!(text, stdout(&formatted));

    // The default `manifest` output keeps its JSON map shape.
    let plain = run(&["manifest", &profile(), &document()]);
    assert!(plain.status.success(), "{}", stderr(&plain));
    assert_eq!(
        serde_json::from_str::<Value>(&stdout(&plain)).unwrap(),
        expected("golden-tree-manifest.json")
    );
}

#[test]
fn manifest_format_jsonld_reads_a_compiled_profile() {
    let dir = scratch_dir("manifest-jsonld-compiled");
    let output = run(&["compile", &profile_lml()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let compiled = write(&dir, "iso.kaleidl.json", &stdout(&output));

    let compiled_out = run(&[
        "manifest",
        "--compiled",
        "--format",
        "jsonld",
        &compiled,
        &document(),
    ]);
    assert!(compiled_out.status.success(), "{}", stderr(&compiled_out));
    let direct = run(&["manifest", &profile(), &document(), "--format", "jsonld"]);
    assert!(direct.status.success(), "{}", stderr(&direct));
    assert_eq!(stdout(&compiled_out), stdout(&direct));
}

#[test]
fn manifest_and_label_jsonld_format_carry_the_anchor() {
    let dir = scratch_dir("manifest-jsonld-anchor");
    let profile = write(&dir, "anchor.yaml", ANCHOR_PROFILE);
    let document = write(
        &dir,
        "document.json",
        r#"{"root":{"type":"document","id":"doc","context":"DocContext",
           "children":[{"type":"clause","id":"c1"},{"type":"clause","id":"c2"}]}}"#,
    );
    let output = run(&["manifest", &profile, &document, "--format", "jsonld"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let got: Value = serde_json::from_str(&stdout(&output)).expect("JSON-LD JSON");
    let labels = got["labels"].as_array().expect("labels array");
    assert_eq!(labels.len(), 2);
    assert_eq!(labels[0]["element"], "c1");
    assert_eq!(labels[0]["assignment"], "1");
    assert_eq!(labels[0]["reference"], "Clause 1");
    assert_eq!(labels[0]["anchor"], "clause-1");
    assert_eq!(labels[1]["element"], "c2");
    assert_eq!(labels[1]["assignment"], "2");
    assert_eq!(labels[1]["reference"], "Clause 2");
    assert_eq!(labels[1]["anchor"], "clause-2");

    let formatted = run(&["label", &profile, &document, "--format", "jsonld"]);
    assert!(formatted.status.success(), "{}", stderr(&formatted));
    assert_eq!(stdout(&output), stdout(&formatted));
}

#[test]
fn manifest_format_jsonld_emits_the_envelope_when_nothing_is_labeled() {
    let dir = scratch_dir("manifest-jsonld-empty");
    let profile = write(&dir, "anchor.yaml", ANCHOR_PROFILE);
    let document = write(
        &dir,
        "empty.json",
        r#"{"root":{"type":"document","id":"doc","context":"DocContext"}}"#,
    );
    let output = run(&["manifest", &profile, &document, "--format", "jsonld"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    let got: Value = serde_json::from_str(&text).expect("JSON-LD JSON");
    assert_eq!(
        got,
        json!({
            "@context": {
                "@vocab": "https://www.kaleidl.org/ns#",
                "labels": { "@container": "@list" }
            },
            "@type": "LabelManifest",
            "schema": "kaleidl-label-manifest-jsonld/1",
            "labels": [],
        })
    );
    assert!(text.contains("\"labels\": []"), "{text}");
    assert!(text.ends_with('\n'));
    assert!(!text.ends_with("\n\n"));

    let formatted = run(&["label", &profile, &document, "--format", "jsonld"]);
    assert!(formatted.status.success(), "{}", stderr(&formatted));
    assert_eq!(text, stdout(&formatted));
}

#[test]
fn manifest_rejects_unknown_formats_and_lists_jsonld_in_help() {
    let output = run(&["manifest", &profile(), &document(), "--format", "yaml"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("invalid argument: --format yaml"),
        "{}",
        stderr(&output)
    );

    let help = run(&["manifest", "--help"]);
    assert!(help.status.success(), "{}", stderr(&help));
    assert!(
        stdout(&help).contains(
            "manifest [--catalog FILE] [--compiled] [--format json|jsonld] PROFILE DOCUMENT"
        ),
        "{}",
        stdout(&help)
    );
    let label_help = run(&["label", "--help"]);
    assert!(label_help.status.success(), "{}", stderr(&label_help));
    assert!(
        stdout(&label_help).contains("[--format json|text|manifest|jsonld]"),
        "{}",
        stdout(&label_help)
    );
    let usage = run(&["help"]);
    assert!(usage.status.success(), "{}", stderr(&usage));
    assert!(
        stdout(&usage).contains("--format jsonld"),
        "{}",
        stdout(&usage)
    );
}

const DIFF_OLD: &str = "\
schema: mn112/1
instances:
- name: DocContext
  type: LabelContext
  properties: { name: document }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    global_template: [ref: ClauseGlobalTemplate]
    anchor: \"a-%h\"
- name: NoteLabeller
  type: Labeller
  properties:
    id: note_labeller
    context: {ref: DocContext}
    type: note
    template: [ref: NoteTemplate]
    anchor: \"old-note\"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: \"%n\" }
- name: ClauseGlobalTemplate
  type: LabelTemplate
  properties: { pattern: \"Clause %n\" }
- name: NoteTemplate
  type: LabelTemplate
  properties: { pattern: \"NOTE\" }
";

const DIFF_NEW: &str = "\
schema: mn112/1
instances:
- name: DocContext
  type: LabelContext
  properties: { name: document }
- name: ClauseLabeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: AlphaUpperNumericSequence}
    template: [ref: ClauseTemplate]
    global_template: [ref: ClauseGlobalTemplate]
    anchor: \"b-%h\"
- name: FigureLabeller
  type: Labeller
  properties:
    id: fig_labeller
    context: {ref: DocContext}
    type: figure
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
    global_template: [ref: FigureGlobalTemplate]
    anchor: \"b-fig\"
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: \"%n\" }
- name: ClauseGlobalTemplate
  type: LabelTemplate
  properties: { pattern: \"Section %n\" }
- name: FigureGlobalTemplate
  type: LabelTemplate
  properties: { pattern: \"Figure %n\" }
";

const DIFF_DOCUMENT: &str = r#"{
  "root": {
    "type": "document",
    "id": "doc",
    "context": "DocContext",
    "children": [
      {"type": "clause", "id": "c1"},
      {"type": "note", "id": "n1"},
      {"type": "figure", "id": "f1"},
      {"type": "clause", "id": "c2"}
    ]
  }
}"#;

#[test]
fn diff_reports_every_differing_field_in_document_then_old_only_order() {
    let dir = scratch_dir("diff");
    let old = write(&dir, "old.yaml", DIFF_OLD);
    let new = write(&dir, "new.yaml", DIFF_NEW);
    let document = write(&dir, "document.json", DIFF_DOCUMENT);

    let output = run(&["diff", &old, &new, &document, "--format", "json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let report: Value = serde_json::from_str(&stdout(&output)).expect("diff JSON");
    let changes = report["changes"].as_array().expect("changes");
    // New-profile plan order: c1, f1, c2; old-only ids follow: n1.
    let ordering: Vec<(&str, &str)> = changes
        .iter()
        .map(|change| {
            (
                change["element"].as_str().unwrap(),
                change["field"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        ordering,
        [
            ("c1", "assignment"),
            ("c1", "reference"),
            ("c1", "hierarchical"),
            ("c1", "anchor"),
            ("f1", "assignment"),
            ("f1", "reference"),
            ("f1", "hierarchical"),
            ("f1", "anchor"),
            ("c2", "assignment"),
            ("c2", "reference"),
            ("c2", "hierarchical"),
            ("c2", "anchor"),
            ("n1", "assignment"),
            ("n1", "reference"),
            ("n1", "anchor"),
        ]
    );
    assert_eq!(
        changes[0],
        json!({"element": "c1", "field": "assignment", "old": "1", "new": "A"})
    );
    assert_eq!(
        changes[1],
        json!({"element": "c1", "field": "reference", "old": "Clause 1", "new": "Section A"})
    );
    assert_eq!(
        changes[2],
        json!({"element": "c1", "field": "hierarchical", "old": "1", "new": "A"})
    );
    assert_eq!(
        changes[3],
        json!({"element": "c1", "field": "anchor", "old": "a-1", "new": "b-A"})
    );
    // f1 is labeled only under the new profile: null on the old side.
    assert_eq!(
        changes[4],
        json!({"element": "f1", "field": "assignment", "old": null, "new": "1"})
    );
    assert_eq!(
        changes[5],
        json!({"element": "f1", "field": "reference", "old": null, "new": "Figure 1"})
    );
    assert_eq!(
        changes[6],
        json!({"element": "f1", "field": "hierarchical", "old": null, "new": "1"})
    );
    assert_eq!(
        changes[7],
        json!({"element": "f1", "field": "anchor", "old": null, "new": "b-fig"})
    );
    // n1 is labeled only under the old profile: null on the new side;
    // its hierarchical is null on both sides, so it does not appear.
    assert_eq!(
        changes[12],
        json!({"element": "n1", "field": "assignment", "old": "NOTE", "new": null})
    );
    assert_eq!(
        changes[13],
        json!({"element": "n1", "field": "reference", "old": "NOTE", "new": null})
    );
    assert_eq!(
        changes[14],
        json!({"element": "n1", "field": "anchor", "old": "old-note", "new": null})
    );
    // The JSON change objects carry their keys in order.
    let text = serde_json::to_string(&changes[0]).unwrap();
    assert!(
        text.starts_with(r#"{"element":"c1","field":"assignment","old":"1","new":"A"}"#),
        "{text}"
    );

    let output = run(&["diff", &old, &new, &document]);
    assert!(output.status.success(), "{}", stderr(&output));
    let lines: Vec<String> = stdout(&output).lines().map(str::to_string).collect();
    assert_eq!(lines.len(), 15);
    assert_eq!(lines[0], "c1\tassignment\t1\tA");
    assert_eq!(lines[4], "f1\tassignment\t\t1");
    assert_eq!(lines[12], "n1\tassignment\tNOTE\t");
    assert_eq!(lines[14], "n1\tanchor\told-note\t");
}

#[test]
fn diff_of_a_profile_with_itself_has_no_changes() {
    let dir = scratch_dir("diff-same");
    let profile = write(&dir, "profile.yaml", DIFF_OLD);
    let document = write(&dir, "document.json", DIFF_DOCUMENT);
    let output = run(&["diff", &profile, &profile, &document, "--format", "json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let report: Value = serde_json::from_str(&stdout(&output)).expect("diff JSON");
    assert_eq!(report, json!({"changes": []}));

    let output = run(&["diff", &profile, &profile, &document]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).is_empty());

    let output = run(&["diff", &profile, &profile]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl diff"),
        "{}",
        stderr(&output)
    );

    let output = run(&["diff", &profile, &profile, &document, "--format", "yaml"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("invalid argument: --format yaml"),
        "{}",
        stderr(&output)
    );
}

const LINT_DOCUMENT: &str = r#"{
  "root": {
    "type": "document",
    "id": "doc",
    "children": [
      {"type": "clause", "id": "loop", "target": "loop"},
      {"type": "clause", "id": "c1", "target": "ghost"},
      {"type": "note", "id": ""},
      {"type": "clause", "id": "dup"},
      {"type": "note", "id": "dup"}
    ]
  }
}"#;

#[test]
fn lint_document_prints_text_json_and_sarif() {
    let dir = scratch_dir("lint-document");
    let path = write(&dir, "document.json", LINT_DOCUMENT);

    let output = run(&["lint-document", &path]);
    assert!(output.status.success(), "{}", stderr(&output));
    let lines: Vec<String> = stdout(&output).lines().map(str::to_string).collect();
    assert_eq!(
        lines,
        [
            "self_target\terror\tloop\tElement 'loop' targets itself.",
            "dangling_target\terror\tc1\tElement 'c1' targets unknown element id 'ghost'.",
            "missing_element_id\twarning\t\tElement of type 'note' has no id.",
            "duplicate_element_id\terror\tdup\tElement id 'dup' is used by more than one element.",
        ]
    );

    let output = run(&["lint-document", &path, "--format", "json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let findings: Value = serde_json::from_str(&stdout(&output)).expect("findings JSON");
    let array = findings.as_array().expect("an array of findings");
    assert_eq!(array.len(), 4);
    assert_eq!(
        array[0],
        json!({
            "code": "self_target",
            "severity": "error",
            "element": "loop",
            "message": "Element 'loop' targets itself.",
        })
    );
    assert_eq!(
        array[2],
        json!({
            "code": "missing_element_id",
            "severity": "warning",
            "element": null,
            "message": "Element of type 'note' has no id.",
        })
    );

    let output = run(&["lint-document", &path, "--format", "sarif"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let sarif: Value = serde_json::from_str(&stdout(&output)).expect("SARIF JSON");
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(sarif["runs"][0]["tool"]["driver"]["name"], "precono");
    let rule_ids: Vec<&str> = sarif["runs"][0]["tool"]["driver"]["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .filter_map(|rule| rule["id"].as_str())
        .collect();
    for expected in [
        "KALEIDL_SELF_TARGET",
        "KALEIDL_DANGLING_TARGET",
        "KALEIDL_MISSING_ELEMENT_ID",
        "KALEIDL_DUPLICATE_ELEMENT_ID",
    ] {
        assert!(rule_ids.contains(&expected), "{expected} in {rule_ids:?}");
    }
    let results = sarif["runs"][0]["results"].as_array().expect("results");
    assert_eq!(results.len(), 4);
    assert_eq!(results[0]["ruleId"], "KALEIDL_SELF_TARGET");
    assert_eq!(results[2]["ruleId"], "KALEIDL_MISSING_ELEMENT_ID");

    // A clean document has no findings and still exits 0.
    let clean_path = document();
    let clean = run(&["lint-document", &clean_path]);
    assert!(clean.status.success(), "{}", stderr(&clean));
    assert!(stdout(&clean).is_empty());
    let clean_json = run(&["lint-document", &clean_path, "--format", "json"]);
    assert!(clean_json.status.success(), "{}", stderr(&clean_json));
    assert_eq!(
        serde_json::from_str::<Value>(&stdout(&clean_json)).unwrap(),
        json!([])
    );

    let output = run(&["lint-document"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl lint-document"),
        "{}",
        stderr(&output)
    );
}

// ---------------------------------------------------------------------------
// profile list / init (kaleidl/kaleidl-rs#139): the convention profile
// library vendored from kaleidl/kaleidl-testsuite.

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
fn profile_list_prints_the_seven_conventions_as_text_and_json() {
    let output = run(&["profile", "list"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
    let lines: Vec<Vec<String>> = stdout(&output)
        .lines()
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect();
    assert_eq!(lines.len(), CONVENTION_IDS.len(), "{}", stdout(&output));
    let ids: Vec<&str> = lines.iter().map(|fields| fields[0].as_str()).collect();
    assert_eq!(ids, CONVENTION_IDS);
    for fields in &lines {
        assert_eq!(fields.len(), 3, "{fields:?}");
        assert!(!fields[1].is_empty(), "title empty for {}", fields[0]);
        assert!(!fields[2].is_empty(), "description empty for {}", fields[0]);
    }

    let output = run(&["profile", "list", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let entries: Value =
        serde_json::from_str(&stdout(&output)).expect("profile list --json is JSON");
    let entries = entries.as_array().expect("profile list --json is an array");
    assert_eq!(entries.len(), CONVENTION_IDS.len());
    for (entry, (id, fields)) in entries.iter().zip(CONVENTION_IDS.iter().zip(lines.iter())) {
        assert_eq!(entry["id"], *id);
        assert_eq!(entry["title"], fields[1]);
        assert_eq!(entry["description"], fields[2]);
        let object = entry.as_object().expect("a JSON object");
        assert_eq!(object.len(), 3, "{entry}");
        assert!(object.contains_key("id"));
        assert!(object.contains_key("title"));
        assert!(object.contains_key("description"));
    }
}

#[test]
fn profile_requires_the_list_subcommand() {
    let output = run(&["profile"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl profile list"),
        "{}",
        stderr(&output)
    );

    let output = run(&["profile", "show"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("unknown profile subcommand \"show\""),
        "{}",
        stderr(&output)
    );
}

#[test]
fn init_ietf_rfc_writes_an_lml_profile_that_loads() {
    let output = run(&["init", "ietf-rfc"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
    let lml = stdout(&output);
    assert!(lml.contains("LabelStyle"), "{lml}");
    let profile = kaleidl::load_lml(&lml).expect("init ietf-rfc LML loads");
    assert!(!profile.instances.is_empty());
}

#[test]
fn init_every_convention_loads_as_a_profile_in_lml_and_yaml() {
    for id in CONVENTION_IDS {
        for format in ["lml", "yaml"] {
            let output = run(&["init", id, "--format", format]);
            assert!(
                output.status.success(),
                "{id} {format}: {}",
                stderr(&output)
            );
            let text = stdout(&output);
            assert!(!text.is_empty(), "{id} {format} wrote nothing");
            let profile = if format == "yaml" {
                kaleidl::load_yaml(&text).unwrap_or_else(|err| panic!("{id} yaml: {err}"))
            } else {
                kaleidl::load_lml(&text).unwrap_or_else(|err| panic!("{id} lml: {err}"))
            };
            assert!(!profile.instances.is_empty(), "{id} {format}");
        }
    }
}

#[test]
fn init_out_writes_the_profile_source_to_a_file() {
    let dir = scratch_dir("init");
    let lml_path = dir.join("ietf-rfc.lml").to_string_lossy().into_owned();
    let stdout_lml = stdout(&run(&["init", "ietf-rfc"]));

    let output = run(&["init", "ietf-rfc", "--out", &lml_path]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).is_empty(), "{}", stdout(&output));
    let written = std::fs::read_to_string(&lml_path).expect("init --out writes the file");
    assert_eq!(written, stdout_lml);
    kaleidl::load_lml(&written).expect("the written LML loads");
    let output = run(&["validate", &lml_path]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).starts_with(&format!("ok\t{lml_path}\t")),
        "{}",
        stdout(&output)
    );

    let yaml_path = dir.join("ietf-rfc.yaml").to_string_lossy().into_owned();
    let output = run(&["init", "ietf-rfc", "--format", "yaml", "--out", &yaml_path]);
    assert!(output.status.success(), "{}", stderr(&output));
    let yaml = std::fs::read_to_string(&yaml_path).expect("init --out writes the YAML");
    let stdout_yaml = stdout(&run(&["init", "ietf-rfc", "--format", "yaml"]));
    assert_eq!(yaml, stdout_yaml);
    kaleidl::load_profile(&yaml_path).expect("the written YAML loads through load_profile");
}

#[test]
fn init_rejects_unknown_conventions_and_missing_arguments() {
    let output = run(&["init", "nope"]);
    assert_eq!(output.status.code(), Some(2));
    let err = stderr(&output);
    assert!(err.contains("unknown convention \"nope\""), "{err}");
    for id in CONVENTION_IDS {
        assert!(err.contains(id), "{err} does not name {id}");
    }

    let output = run(&["init"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl init"),
        "{}",
        stderr(&output)
    );

    let output = run(&["init", "ietf-rfc", "--format", "txt"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("invalid argument: --format txt"),
        "{}",
        stderr(&output)
    );
}

// ---------------------------------------------------------------------------
// Metanorma flavor profiles (kaleidl/kaleidl-rs#150): the catalogue
// vendored from kaleidl/kaleidl-testsuite data/flavors.json.

const FLAVOR_IDS: [&str; 36] = [
    "bipm",
    "bsh",
    "bsi",
    "cc",
    "cie",
    "csa",
    "dsa",
    "elf",
    "enosema",
    "evs",
    "gb",
    "generic",
    "iala",
    "iala-guideline",
    "iala-standard",
    "icc",
    "iec",
    "ieee",
    "ietf",
    "iho",
    "iso",
    "itu",
    "jcgm",
    "jis",
    "m3aawg",
    "mbxif",
    "nist",
    "ogc",
    "oiml",
    "oiml-cs",
    "pdfa",
    "plateau",
    "ribose",
    "swf",
    "un",
    "wmo",
];

fn normalize_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn flavor_catalogue() -> Value {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/src/flavors.json"))
        .expect("src/flavors.json");
    serde_json::from_str(&source).expect("flavors.json parses")
}

#[test]
fn profile_list_flavors_prints_the_36_flavors_as_text_and_json() {
    let catalogue = flavor_catalogue();
    assert_eq!(catalogue["schema"], "kaleidl-flavors/1");
    let expected_entries = catalogue["flavors"].as_array().expect("flavors array");
    assert_eq!(expected_entries.len(), FLAVOR_IDS.len());

    let output = run(&["profile", "list", "--flavors"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));
    let text = stdout(&output);
    // One line per flavor even though the catalogue descriptions are
    // multi-line: the text listing collapses their whitespace.
    let lines: Vec<Vec<String>> = text
        .lines()
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect();
    assert_eq!(lines.len(), FLAVOR_IDS.len(), "{text}");
    let ids: Vec<&str> = lines.iter().map(|fields| fields[0].as_str()).collect();
    assert_eq!(ids, FLAVOR_IDS);
    for ((fields, expected_entry), id) in lines
        .iter()
        .zip(expected_entries.iter())
        .zip(FLAVOR_IDS.iter())
    {
        assert_eq!(fields.len(), 3, "{fields:?}");
        assert_eq!(fields[0], *id);
        assert_eq!(fields[0], expected_entry["id"].as_str().unwrap());
        assert_eq!(
            fields[1],
            normalize_whitespace(expected_entry["title"].as_str().unwrap())
        );
        assert_eq!(
            fields[2],
            normalize_whitespace(expected_entry["description"].as_str().unwrap())
        );
        assert!(!fields[1].is_empty(), "title empty for {}", fields[0]);
        assert!(!fields[2].is_empty(), "description empty for {}", fields[0]);
    }

    let output = run(&["profile", "list", "--flavors", "--json"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let entries: Value =
        serde_json::from_str(&stdout(&output)).expect("profile list --flavors --json is JSON");
    let entries = entries.as_array().expect("a JSON array");
    assert_eq!(entries.len(), FLAVOR_IDS.len());
    for ((entry, expected_entry), id) in entries
        .iter()
        .zip(expected_entries.iter())
        .zip(FLAVOR_IDS.iter())
    {
        assert_eq!(entry["id"], *id);
        assert_eq!(entry["title"], expected_entry["title"]);
        assert_eq!(entry["description"], expected_entry["description"]);
        let object = entry.as_object().expect("a JSON object");
        assert_eq!(object.len(), 3, "{entry}");
        assert!(object.contains_key("id"));
        assert!(object.contains_key("title"));
        assert!(object.contains_key("description"));
    }
}

#[test]
fn profile_list_defaults_to_conventions_and_the_catalogues_are_exclusive() {
    let default = run(&["profile", "list"]);
    assert!(default.status.success(), "{}", stderr(&default));
    let conventions = run(&["profile", "list", "--conventions"]);
    assert!(conventions.status.success(), "{}", stderr(&conventions));
    assert_eq!(stdout(&default), stdout(&conventions));
    assert_eq!(stdout(&default).lines().count(), CONVENTION_IDS.len());

    let output = run(&["profile", "list", "--conventions", "--flavors"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--conventions and --flavors are mutually exclusive"),
        "{}",
        stderr(&output)
    );

    let output = run(&["profile", "list", "--flavors", "bipm"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl profile list"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn init_flavor_writes_the_lml_and_yaml_sources_that_load() {
    for id in FLAVOR_IDS {
        let lml_output = run(&["init", "--flavor", id]);
        assert!(lml_output.status.success(), "{id}: {}", stderr(&lml_output));
        let lml = stdout(&lml_output);
        assert!(lml.contains("LabelStyle"), "{id}");
        let profile = kaleidl::load_lml(&lml).unwrap_or_else(|err| panic!("{id} lml: {err}"));
        assert!(!profile.instances.is_empty(), "{id} lml");

        let yaml_output = run(&["init", "--flavor", id, "--format", "yaml"]);
        assert!(
            yaml_output.status.success(),
            "{id}: {}",
            stderr(&yaml_output)
        );
        let yaml = stdout(&yaml_output);
        assert!(!yaml.is_empty(), "{id} yaml wrote nothing");
        let profile = kaleidl::load_yaml(&yaml).unwrap_or_else(|err| panic!("{id} yaml: {err}"));
        assert!(!profile.instances.is_empty(), "{id} yaml");
    }
}

#[test]
fn init_flavor_out_writes_the_profile_source_to_a_file_and_inline_equals() {
    let dir = scratch_dir("init-flavor");
    let lml_path = dir.join("bipm.lml").to_string_lossy().into_owned();
    let stdout_lml = stdout(&run(&["init", "--flavor", "bipm"]));

    let output = run(&["init", "--flavor", "bipm", "--out", &lml_path]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stdout(&output).is_empty(), "{}", stdout(&output));
    let written = std::fs::read_to_string(&lml_path).expect("init --flavor --out writes the file");
    assert_eq!(written, stdout_lml);
    kaleidl::load_lml(&written).expect("the written LML loads");
    let output = run(&["validate", &lml_path]);
    assert!(output.status.success(), "{}", stderr(&output));

    let yaml_path = dir.join("bipm.yaml").to_string_lossy().into_owned();
    let output = run(&[
        "init", "--flavor", "bipm", "--format", "yaml", "--out", &yaml_path,
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let yaml = std::fs::read_to_string(&yaml_path).expect("init --flavor --out writes the YAML");
    let stdout_yaml = stdout(&run(&["init", "--flavor=bipm", "--format=yaml"]));
    assert_eq!(yaml, stdout_yaml);
    kaleidl::load_profile(&yaml_path).expect("the written YAML loads through load_profile");
}

#[test]
fn init_flavor_rejects_unknown_ids_conflicts_and_missing_arguments() {
    let output = run(&["init", "--flavor", "nope"]);
    assert_eq!(output.status.code(), Some(2));
    let err = stderr(&output);
    assert!(err.contains("unknown flavor \"nope\""), "{err}");
    for id in FLAVOR_IDS {
        assert!(err.contains(id), "{err} does not name {id}");
    }

    let output = run(&["init", "--flavor"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("missing argument: --flavor"),
        "{}",
        stderr(&output)
    );

    let output = run(&["init", "ietf-rfc", "--flavor", "bipm"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("init takes either a convention argument or --flavor, not both"),
        "{}",
        stderr(&output)
    );

    let output = run(&["init", "--flavor", "bipm", "--format", "txt"]);
    assert!(!output.status.success());
    assert!(
        stderr(&output).contains("invalid argument: --format txt"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn help_lists_the_flavor_catalogue_commands() {
    let output = run(&["help"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("profile list [--conventions|--flavors]"),
        "{text}"
    );
    assert!(text.contains("init --flavor <id>"), "{text}");

    let output = run(&["profile", "list", "--help"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("--flavors"), "{text}");

    let output = run(&["init", "--help"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("--flavor <id>"), "{text}");
}

// ---------------------------------------------------------------------------
// label-report (kaleidl/kaleidl-rs#156): the error-tolerant labeling
// report — the conformance report shape of vectors/expected/label-report.json.

fn label_report_profile(format: &str) -> String {
    format!("{}/profiles/anchors_label_style.{format}", vectors())
}

fn label_report_document() -> String {
    format!("{}/documents/label-report-tree.json", vectors())
}

fn pretty_expected(name: &str) -> String {
    format!(
        "{}\n",
        serde_json::to_string_pretty(&expected(name)).expect("re-serializes")
    )
}

#[test]
fn label_report_prints_the_conformance_report_as_pretty_json() {
    let want_text = pretty_expected("label-report.json");
    let want = expected("label-report.json");
    assert_eq!(want["errors"].as_array().unwrap().len(), 2);
    for profile_path in [label_report_profile("lml"), label_report_profile("yaml")] {
        let output = run(&["label-report", &profile_path, &label_report_document()]);
        assert!(output.status.success(), "{}", stderr(&output));
        assert!(stderr(&output).is_empty(), "{}", stderr(&output));
        assert_eq!(stdout(&output), want_text, "profile {profile_path}");

        let explicit = run(&[
            "label-report",
            "--format",
            "json",
            &profile_path,
            &label_report_document(),
        ]);
        assert!(explicit.status.success(), "{}", stderr(&explicit));
        assert_eq!(stdout(&explicit), want_text);
    }

    // The bare element form is the same document without the `root` envelope.
    let dir = scratch_dir("label-report-bare");
    let parsed: Value =
        serde_json::from_str(&std::fs::read_to_string(label_report_document()).unwrap()).unwrap();
    let bare = write(&dir, "bare.json", &parsed["root"].to_string());
    let output = run(&["label-report", &label_report_profile("lml"), &bare]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), want_text);
}

#[test]
fn label_report_reads_a_compiled_profile() {
    let want_text = pretty_expected("label-report.json");
    let dir = scratch_dir("label-report-compiled");
    let profile = kaleidl::load_profile(&label_report_profile("lml")).expect("profile loads");
    let compiled = kaleidl::profile_to_compiled(&profile).expect("compiles");
    let path = dir.join("anchors.compiled.json");
    std::fs::write(&path, &compiled).expect("compiled profile writes");

    let output = run(&[
        "label-report",
        "--compiled",
        path.to_str().unwrap(),
        &label_report_document(),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), want_text);
}

#[test]
fn label_report_applies_a_host_catalog() {
    let profile = format!("{}/profiles/vocab-label-style.yaml", vectors());
    let document = format!("{}/documents/vocab-tree.json", vectors());
    let catalog = format!("{}/documents/labels-fr.json", vectors());
    let labels = run(&["label", &profile, &document, "--catalog", &catalog]);
    assert!(labels.status.success(), "{}", stderr(&labels));
    let expected_labels: Value = serde_json::from_str(&stdout(&labels)).expect("labels JSON");

    let report = run(&["label-report", &profile, &document, "--catalog", &catalog]);
    assert!(report.status.success(), "{}", stderr(&report));
    let report_json: Value = serde_json::from_str(&stdout(&report)).expect("report JSON");
    assert_eq!(report_json["labels"], expected_labels);
    assert_eq!(report_json["anchors"], json!({}));
    assert_eq!(report_json["errors"], json!([]));

    // Without the catalog the host wording is gone: the vocabulary falls
    // back to the English defaults.
    let plain = run(&["label-report", &profile, &document]);
    assert!(plain.status.success(), "{}", stderr(&plain));
    let plain_json: Value = serde_json::from_str(&stdout(&plain)).expect("report JSON");
    assert_ne!(plain_json["labels"], expected_labels);
}

#[test]
fn label_report_format_text_prints_labels_then_errors() {
    let output = run(&[
        "label-report",
        &label_report_profile("lml"),
        &label_report_document(),
        "--format",
        "text",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let lines: Vec<Vec<String>> = stdout(&output)
        .lines()
        .map(|line| line.split('\t').map(str::to_string).collect())
        .collect();
    let want = expected("label-report.json");
    let labels = want["labels"].as_object().expect("labels");
    let anchors = want["anchors"].as_object().expect("anchors");
    let errors = want["errors"].as_array().expect("errors");
    assert_eq!(lines.len(), labels.len() + errors.len(), "{lines:?}");

    let ids: Vec<&str> = labels.keys().map(String::as_str).collect();
    for (line, id) in lines.iter().take(labels.len()).zip(ids) {
        assert_eq!(line.len(), 5, "{line:?}");
        assert_eq!(line[0], "label");
        assert_eq!(line[1], id);
        assert_eq!(line[2], labels[id]["assignment"]);
        assert_eq!(line[3], labels[id]["reference"]);
        assert_eq!(line[4], anchors[id]);
    }
    for (line, error) in lines.iter().skip(labels.len()).zip(errors) {
        assert_eq!(line.len(), 4, "{line:?}");
        assert_eq!(line[0], "error");
        assert_eq!(line[1], error["element"].as_str().unwrap());
        assert_eq!(line[2], error["code"]);
        assert_eq!(line[3], error["message"]);
    }
}

#[test]
fn label_report_error_paths() {
    let output = run(&["label-report", &label_report_profile("lml")]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("usage: kaleidl label-report"),
        "{}",
        stderr(&output)
    );

    let output = run(&[
        "label-report",
        "/nonexistent/profile.lml",
        &label_report_document(),
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).starts_with("kaleidl: "),
        "{}",
        stderr(&output)
    );

    let output = run(&[
        "label-report",
        &label_report_profile("lml"),
        "/nonexistent/document.json",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).starts_with("kaleidl: "),
        "{}",
        stderr(&output)
    );

    let dir = scratch_dir("label-report-errors");
    let bad = write(&dir, "bad.json", r#"{"children":[]}"#);
    let output = run(&["label-report", &label_report_profile("lml"), &bad]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("a document element is a JSON object with a type"),
        "{}",
        stderr(&output)
    );

    let output = run(&[
        "label-report",
        &label_report_profile("lml"),
        &label_report_document(),
        "--format",
        "yaml",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("invalid argument: --format yaml"),
        "{}",
        stderr(&output)
    );

    let output = run(&["label-report", "--help"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("usage: kaleidl label-report"),
        "{}",
        stdout(&output)
    );

    let help = run(&["help"]);
    assert!(stdout(&help).contains(
        "label-report [--catalog FILE] [--compiled] [--format json|text] PROFILE DOCUMENT"
    ));
}
