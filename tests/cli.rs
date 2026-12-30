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
                "labeller_id"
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
