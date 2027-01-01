//! Precono diagnostics and channels (kaleidl/kaleidl-rs#121): the
//! profile fragment validates against the Precono schema and registry,
//! every core failure maps to its `KALEIDL_*` diagnostic, channel
//! events are filtered by declaration and level, and nothing is emitted
//! unless a host installs a handler.

use std::sync::{Arc, Mutex, MutexGuard};

use kaleidl::{
    lint, load_lml, load_profile, load_yaml, ChannelHandler, ChannelLogger, Error, LmlError,
};
use precono::{Applicability, Classification, Level, LogEvent, Registry, Severity};
use serde_json::Value;

/// Serializes the tests that install or clear the process-wide channel
/// handler.
static GLOBAL: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    GLOBAL
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn vectors() -> String {
    format!("{}/vectors", env!("CARGO_MANIFEST_DIR"))
}

/// A real channel sink: records every LogEvent it receives.
#[derive(Default)]
struct RecordingHandler {
    events: Mutex<Vec<LogEvent>>,
}

impl RecordingHandler {
    fn events(&self) -> Vec<LogEvent> {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }
}

impl ChannelHandler for RecordingHandler {
    fn handle(&self, event: &LogEvent) {
        self.events
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(event.clone());
    }
}

/// Installs a handler for one test and restores the default null
/// handler when dropped.
struct InstalledHandler;

impl InstalledHandler {
    fn install(handler: Arc<dyn ChannelHandler>) -> Self {
        kaleidl::set_channel_handler(handler);
        InstalledHandler
    }
}

impl Drop for InstalledHandler {
    fn drop(&mut self) {
        kaleidl::clear_channel_handler();
    }
}

fn assert_valid_diagnostic(diagnostic: &precono::Diagnostic) {
    let value = diagnostic.to_value();
    let errors = precono::validate("diagnostic", &value);
    assert!(errors.is_empty(), "diagnostic schema: {errors:?}\n{value}");
    let registry = Registry::new([kaleidl::precono_profile().clone()]);
    let errors = registry.validate("diagnostic", &value);
    assert!(
        errors.is_empty(),
        "diagnostic registry: {errors:?}\n{value}"
    );
}

#[test]
fn the_profile_fragment_validates_against_the_precono_schema() {
    let profile = kaleidl::precono_profile();
    let errors = precono::validate_profile(profile);
    assert!(errors.is_empty(), "profile validation: {errors:?}");
    assert_eq!(profile["profile"], "kaleidl");
    assert_eq!(profile["source"], "kaleidl");
    assert_eq!(profile["schema_version"], precono::SCHEMA_VERSION);
    for code in [
        "KALEIDL_ERROR",
        "KALEIDL_PARSE_ERROR",
        "KALEIDL_RESOLUTION_ERROR",
        "KALEIDL_SEQUENCE_EXHAUSTED",
        "KALEIDL_UNREACHABLE_INSTANCE",
        "KALEIDL_CONTEXT_WITHOUT_LABELLER",
        "KALEIDL_LABELLER_WITHOUT_TEMPLATE",
        "KALEIDL_DUPLICATE_LABELLER_ID",
        "KALEIDL_SEQUENCE_SHADOWS_BUILTIN",
    ] {
        let entry = &profile["codes"][code];
        assert_eq!(entry["source"], "kaleidl", "{code} is a declared code");
        assert!(entry["summary"].is_string(), "{code} has a summary");
    }
    let channels = kaleidl::precono_channels();
    let channel = channels
        .iter()
        .find(|candidate| candidate.name == "kaleidl.profile")
        .expect("the profile declares kaleidl.profile");
    assert_eq!(channel.level, Level::Info);
    assert_eq!(channel.source, "kaleidl");
}

#[test]
fn the_profile_fragment_declares_classifications() {
    let profile = kaleidl::precono_profile();
    let errors = precono::validate_profile(profile);
    assert!(errors.is_empty(), "profile validation: {errors:?}");
    assert_eq!(
        profile["extensions"]["kaleidl.instance"]["classification"],
        "public"
    );
    assert_eq!(
        profile["extensions"]["kaleidl.path"]["classification"],
        "internal"
    );
    let channels = kaleidl::precono_channels();
    let channel = channels
        .iter()
        .find(|candidate| candidate.name == "kaleidl.profile")
        .expect("the profile declares kaleidl.profile");
    assert_eq!(channel.classification, Some(Classification::Internal));
}

fn sample_errors() -> Vec<(Error, &'static str)> {
    vec![
        (
            Error::Parse(kaleidl::ParseError("bad parse".to_string())),
            "KALEIDL_PARSE_ERROR",
        ),
        (
            Error::Resolution(kaleidl::ResolutionError("bad reference".to_string())),
            "KALEIDL_RESOLUTION_ERROR",
        ),
        (
            Error::SequenceExhausted(kaleidl::SequenceExhaustedError("past the end".to_string())),
            "KALEIDL_SEQUENCE_EXHAUSTED",
        ),
        (
            Error::Other("unknown labeling format".to_string()),
            "KALEIDL_ERROR",
        ),
    ]
}

#[test]
fn each_error_kind_maps_to_its_kaleidl_diagnostic() {
    for (error, code) in sample_errors() {
        let diagnostic = kaleidl::diagnostic_for(&error);
        assert_eq!(diagnostic.code, code);
        assert_eq!(diagnostic.severity, Severity::Error);
        assert_eq!(diagnostic.source, "kaleidl");
        assert_eq!(diagnostic.message, error.to_string());
        assert_eq!(diagnostic.schema_version, precono::SCHEMA_VERSION);
        assert_eq!(error.diagnostic(), diagnostic);
        assert_valid_diagnostic(&diagnostic);
    }
}

#[test]
fn lml_errors_map_by_parse_or_resolution() {
    let parse: LmlError = load_lml("NotAnLmlDocument").expect_err("LML parse refusal");
    let diagnostic = parse.diagnostic();
    assert_eq!(diagnostic.code, "KALEIDL_PARSE_ERROR");
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(diagnostic.source, "kaleidl");
    assert_eq!(diagnostic.message, parse.to_string());
    assert_eq!(kaleidl::diagnostic_for_lml(&parse), diagnostic);
    assert_valid_diagnostic(&diagnostic);

    let unresolved = load_lml(
        "instance S < LabelStyle { name = \"S\" }\n\
         instance L < Labeller { id = \"l\" context = MissingContext type = \"clause\" }\n",
    )
    .expect_err("unresolved reference");
    let diagnostic = unresolved.diagnostic();
    assert_eq!(diagnostic.code, "KALEIDL_RESOLUTION_ERROR");
    assert_eq!(diagnostic.message, unresolved.to_string());
    assert_eq!(kaleidl::diagnostic_for_lml(&unresolved), diagnostic);
    assert_valid_diagnostic(&diagnostic);
}

const SMELLY: &str = r#"
schema: mn112/1
instances:
- name: Style
  type: LabelStyle
  properties:
    name: "Lint style"
    contexts: [ref: DocContext]
    labellers: ["id:clause_labeller"]
- name: DocContext
  type: LabelContext
  properties: { name: doc }
- name: EmptyContext
  type: LabelContext
  properties: { name: empty }
- name: clause_labeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: clause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
- name: other_labeller
  type: Labeller
  properties:
    id: clause_labeller
    context: {ref: DocContext}
    type: subclause
    sequence: {ref: DecimalNumericSequence}
    template: [ref: ClauseTemplate]
- name: dead_labeller
  type: Labeller
  properties: { id: dead, context: {ref: DocContext}, type: figure }
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
- name: DecimalNumericSequence
  type: NumericSequence
  properties: { format: decimal }
"#;

#[test]
fn lint_findings_map_to_their_declared_codes() {
    let profile = load_yaml(SMELLY).expect("profile");
    let findings = lint(&profile);
    let diagnostics = kaleidl::lint_diagnostics(&findings);
    assert_eq!(diagnostics.len(), findings.len());
    for (finding, diagnostic) in findings.iter().zip(&diagnostics) {
        assert_eq!(diagnostic, &finding.diagnostic());
        assert_eq!(diagnostic.source, "kaleidl");
        assert_eq!(diagnostic.message, finding.message);
        assert_eq!(diagnostic.severity.as_str(), finding.severity);
        assert_eq!(
            diagnostic
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.get("kaleidl.instance"))
                .and_then(Value::as_str),
            finding.instance.as_deref()
        );
        assert_valid_diagnostic(diagnostic);
    }
    let codes: Vec<&str> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    for expected in [
        "KALEIDL_UNREACHABLE_INSTANCE",
        "KALEIDL_CONTEXT_WITHOUT_LABELLER",
        "KALEIDL_LABELLER_WITHOUT_TEMPLATE",
        "KALEIDL_DUPLICATE_LABELLER_ID",
        "KALEIDL_SEQUENCE_SHADOWS_BUILTIN",
    ] {
        assert!(codes.contains(&expected), "{expected} in {codes:?}");
    }
}

#[test]
fn diagnostics_and_events_carry_consistent_classification() {
    // Failures carry no profile path: public.
    for (error, _) in sample_errors() {
        let diagnostic = kaleidl::diagnostic_for(&error);
        assert_eq!(
            diagnostic.classification,
            Some(Classification::Public),
            "{diagnostic:?}"
        );
        assert_valid_diagnostic(&diagnostic);
    }
    // Lint findings carry only kaleidl.instance (public).
    let profile = load_yaml(SMELLY).expect("profile");
    let diagnostics = kaleidl::lint_diagnostics(&lint(&profile));
    assert!(!diagnostics.is_empty());
    for diagnostic in &diagnostics {
        assert_eq!(diagnostic.classification, Some(Classification::Public));
        assert_valid_diagnostic(diagnostic);
    }

    // Channel events carry the declared channel classification: the
    // profile path is internal.
    let recording = Arc::new(RecordingHandler::default());
    let logger = ChannelLogger::with_handler(recording.clone());
    let event = logger
        .log(
            "kaleidl.profile",
            Level::Info,
            Some("Loaded profile"),
            Some(
                [("path".to_string(), Value::String("p.lml".to_string()))]
                    .into_iter()
                    .collect(),
            ),
        )
        .expect("a declared channel event");
    assert_eq!(event.classification, Some(Classification::Internal));
    let structural = logger
        .log(
            "kaleidl.profile",
            Level::Warn,
            Some("profile path"),
            Some(
                [(
                    "kaleidl.path".to_string(),
                    Value::String("p.lml".to_string()),
                )]
                .into_iter()
                .collect(),
            ),
        )
        .expect("a declared channel event");
    assert_eq!(structural.classification, Some(Classification::Internal));

    let registry = Registry::new([kaleidl::precono_profile().clone()]);
    for event in [&event, &structural] {
        let value = event.to_value();
        let errors = precono::validate("log_event", &value);
        assert!(errors.is_empty(), "log event schema: {errors:?}");
        let errors = registry.validate("log_event", &value);
        assert!(errors.is_empty(), "log event registry: {errors:?}");
    }
}

#[test]
fn unreachable_instance_findings_carry_a_safe_delete_fix() {
    let profile = load_yaml(SMELLY).expect("profile");
    let findings = lint(&profile);
    let mut unreachable_instances: Vec<String> = Vec::new();
    for finding in &findings {
        let diagnostic = finding.diagnostic();
        assert_valid_diagnostic(&diagnostic);
        if finding.code == "unreachable_instance" {
            let instance = finding.instance.clone().expect("names its instance");
            unreachable_instances.push(instance.clone());
            let fix = diagnostic
                .fix
                .as_ref()
                .unwrap_or_else(|| panic!("{instance} carries a fix: {diagnostic:?}"));
            assert_eq!(fix.applicability, Applicability::Safe);
            let confidence = fix
                .confidence
                .as_ref()
                .and_then(serde_json::Number::as_f64)
                .expect("a confidence in [0, 1]");
            assert!((0.0..=1.0).contains(&confidence), "{confidence}");
            assert!(
                fix.rationale
                    .as_deref()
                    .is_some_and(|rationale| !rationale.is_empty()),
                "{fix:?}"
            );
            assert_eq!(fix.edits.len(), 1, "{fix:?}");
            let edit = &fix.edits[0];
            assert_eq!(edit.location.symbol.as_deref(), Some(instance.as_str()));
            assert_eq!(edit.replacement, None, "the edit deletes the instance");
            assert!(
                fix.links
                    .as_ref()
                    .is_some_and(|links| links.iter().any(|link| link.contains("://"))),
                "{fix:?}"
            );
            // The fix round-trips through the SDK's validated constructor.
            let value = diagnostic.to_value();
            let parsed = precono::Fix::from_value(&value["fix"]).expect("fix validates");
            assert_eq!(parsed, *fix);
        } else {
            assert!(
                diagnostic.fix.is_none(),
                "{} has no machine-applicable fix",
                finding.code
            );
        }
    }
    assert_eq!(
        unreachable_instances,
        ["EmptyContext", "dead_labeller", "other_labeller"]
    );
}

#[test]
fn lint_sarif_projects_the_sdk_sarif_document() {
    let profile = load_yaml(SMELLY).expect("profile");
    let findings = lint(&profile);
    let diagnostics = kaleidl::lint_diagnostics(&findings);
    let sarif = kaleidl::lint_sarif(&profile);
    assert_eq!(kaleidl::diagnostics_sarif(&diagnostics), sarif);
    let payload = serde_json::json!({
        "diagnostics": diagnostics.iter().map(precono::Diagnostic::to_value).collect::<Vec<_>>(),
    });
    assert_eq!(sarif, precono::to_sarif(&payload));

    assert_eq!(sarif["version"], "2.1.0");
    assert!(sarif["$schema"]
        .as_str()
        .is_some_and(|schema| schema.contains("sarif")));
    let run = &sarif["runs"][0];
    assert_eq!(run["tool"]["driver"]["name"], "precono");
    let rule_ids: Vec<&str> = run["tool"]["driver"]["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .filter_map(|rule| rule["id"].as_str())
        .collect();
    for expected in [
        "KALEIDL_UNREACHABLE_INSTANCE",
        "KALEIDL_CONTEXT_WITHOUT_LABELLER",
        "KALEIDL_LABELLER_WITHOUT_TEMPLATE",
        "KALEIDL_DUPLICATE_LABELLER_ID",
        "KALEIDL_SEQUENCE_SHADOWS_BUILTIN",
    ] {
        assert!(rule_ids.contains(&expected), "{expected} in {rule_ids:?}");
    }
    let results = run["results"].as_array().expect("results");
    assert_eq!(results.len(), findings.len());
    assert!(!results.is_empty(), "the smelly profile has findings");
    for (result, diagnostic) in results.iter().zip(&diagnostics) {
        assert_eq!(result["ruleId"], diagnostic.code.as_str());
        assert_eq!(result["message"]["text"], diagnostic.message.as_str());
        let expected_level = match diagnostic.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info | Severity::Hint => "note",
        };
        assert_eq!(result["level"], expected_level, "{result}");
        assert!(
            result["partialFingerprints"]["precono/v1"].is_string(),
            "{result}"
        );
    }
    assert!(results
        .iter()
        .any(|result| result["ruleId"] == "KALEIDL_UNREACHABLE_INSTANCE"));

    // A clean profile projects to a SARIF document with no results.
    let clean = load_yaml(CLEAN).expect("clean profile");
    let clean_sarif = kaleidl::lint_sarif(&clean);
    assert_eq!(clean_sarif["version"], "2.1.0");
    assert!(clean_sarif["runs"][0]["results"]
        .as_array()
        .expect("results")
        .is_empty());
}

const CLEAN: &str = r#"
schema: mn112/1
instances:
- name: Style
  type: LabelStyle
  properties:
    name: "Clean style"
    contexts: [ref: DocContext]
    labellers: ["id:clause_labeller"]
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
- name: ClauseTemplate
  type: LabelTemplate
  properties: { pattern: "%n" }
"#;

#[cfg(feature = "tools")]
#[test]
fn the_lint_bin_projects_sarif_for_a_smelly_profile() {
    let path =
        std::env::temp_dir().join(format!("kaleidl-lint-smelly-{}.yaml", std::process::id()));
    std::fs::write(&path, SMELLY).expect("write the smelly profile");
    let output = std::process::Command::new(env!("CARGO_BIN_EXE_lint"))
        .arg("--sarif")
        .arg(&path)
        .output()
        .expect("run lint --sarif");
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        output.status.code(),
        Some(1),
        "the smelly profile has an error finding: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let sarif: Value = serde_json::from_slice(&output.stdout).expect("lint --sarif prints JSON");
    assert_eq!(sarif["version"], "2.1.0");
    assert_eq!(sarif["runs"][0]["tool"]["driver"]["name"], "precono");
    let results = sarif["runs"][0]["results"].as_array().expect("results");
    assert!(!results.is_empty());
    assert!(results
        .iter()
        .any(|result| result["ruleId"] == "KALEIDL_UNREACHABLE_INSTANCE"));
}

#[test]
fn the_channel_logger_filters_by_declaration_and_declared_level() {
    let recording = Arc::new(RecordingHandler::default());
    let logger = ChannelLogger::with_handler(recording.clone());

    let emitted = logger
        .log(
            "kaleidl.profile",
            Level::Info,
            Some("loaded"),
            Some(
                [("path".to_string(), Value::String("p.lml".to_string()))]
                    .into_iter()
                    .collect(),
            ),
        )
        .expect("a declared channel at its declared level emits");
    assert_eq!(emitted.channel, "kaleidl.profile");
    assert_eq!(emitted.level, Level::Info);
    assert_eq!(emitted.message.as_deref(), Some("loaded"));
    assert_eq!(emitted.classification, Some(Classification::Internal));
    assert_eq!(
        emitted
            .attributes
            .as_ref()
            .and_then(|attributes| attributes.get("path"))
            .and_then(Value::as_str),
        Some("p.lml")
    );
    let errors = precono::validate("log_event", &emitted.to_value());
    assert!(errors.is_empty(), "log event schema: {errors:?}");

    // Above the declared minimum emits too.
    assert!(logger
        .log("kaleidl.profile", Level::Warn, Some("louder"), None)
        .is_some());
    // Below the declared minimum is dropped.
    assert!(logger
        .log("kaleidl.profile", Level::Debug, Some("quiet"), None)
        .is_none());
    assert!(logger
        .log("kaleidl.profile", Level::Trace, None, None)
        .is_none());
    // An undeclared channel is dropped even at the highest level.
    assert!(logger
        .log("kaleidl.other", Level::Fatal, Some("unknown"), None)
        .is_none());

    let events = recording.events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].channel, "kaleidl.profile");
    assert_eq!(events[1].level, Level::Warn);

    // The default (null) handler discards every event and builds none.
    let silent = ChannelLogger::default();
    assert!(silent
        .log("kaleidl.profile", Level::Fatal, Some("dropped"), None)
        .is_none());
}

#[test]
fn nothing_is_emitted_until_a_host_installs_a_handler() {
    let _guard = lock();
    kaleidl::clear_channel_handler();
    assert!(kaleidl::channel_handler().is_null());
    assert!(kaleidl::log("kaleidl.profile", Level::Fatal, Some("silent"), None).is_none());

    let path = format!("{}/profiles/iso_iec_label_style.yaml", vectors());
    let profile = load_profile(&path).expect("profile loads");
    assert!(!profile.instances.is_empty());
    assert!(kaleidl::log("kaleidl.profile", Level::Fatal, Some("still silent"), None).is_none());
}

#[test]
fn profile_loading_emits_on_the_declared_channel_to_the_installed_handler() {
    let _guard = lock();
    let recording = Arc::new(RecordingHandler::default());
    let _installed = InstalledHandler::install(recording.clone());
    assert!(!kaleidl::channel_handler().is_null());

    let path = format!("{}/profiles/iso_iec_label_style.yaml", vectors());
    let profile = load_profile(&path).expect("profile loads");
    let events = recording.events();
    assert_eq!(events.len(), 1, "{events:?}");
    let event = &events[0];
    assert_eq!(event.channel, "kaleidl.profile");
    assert_eq!(event.level, Level::Info);
    assert_eq!(event.message.as_deref(), Some("Loaded profile"));
    assert_eq!(event.classification, Some(Classification::Internal));
    assert_eq!(
        event
            .attributes
            .as_ref()
            .and_then(|attributes| attributes.get("path"))
            .and_then(Value::as_str),
        Some(path.as_str())
    );
    assert_eq!(
        event
            .attributes
            .as_ref()
            .and_then(|attributes| attributes.get("instances"))
            .and_then(Value::as_u64),
        Some(profile.instances.len() as u64)
    );
    let errors = precono::validate("log_event", &event.to_value());
    assert!(errors.is_empty(), "log event schema: {errors:?}");
    let registry = Registry::new([kaleidl::precono_profile().clone()]);
    let errors = registry.validate("log_event", &event.to_value());
    assert!(errors.is_empty(), "log event registry: {errors:?}");

    // A host can log through the installed handler too; the same
    // declaration and level filters apply.
    assert!(kaleidl::log("kaleidl.profile", Level::Debug, None, None).is_none());
    assert!(kaleidl::log("kaleidl.other", Level::Error, None, None).is_none());
    assert!(kaleidl::log("kaleidl.profile", Level::Info, Some("manual"), None).is_some());
    assert_eq!(recording.events().len(), 2);
}

#[test]
fn the_document_lint_codes_and_element_extension_are_declared() {
    let profile = kaleidl::precono_profile();
    let errors = precono::validate_profile(profile);
    assert!(errors.is_empty(), "profile validation: {errors:?}");
    for (code, severity) in [
        ("KALEIDL_MISSING_ELEMENT_ID", "warning"),
        ("KALEIDL_DUPLICATE_ELEMENT_ID", "error"),
        ("KALEIDL_SELF_TARGET", "error"),
        ("KALEIDL_DANGLING_TARGET", "error"),
    ] {
        let entry = &profile["codes"][code];
        assert_eq!(entry["source"], "kaleidl", "{code} is a declared code");
        assert_eq!(entry["default_severity"], severity, "{code}");
        assert!(entry["summary"].is_string(), "{code} has a summary");
    }
    let extension = &profile["extensions"]["kaleidl.element"];
    assert_eq!(extension["type"], "string");
    assert_eq!(extension["applies_to"], serde_json::json!(["Diagnostic"]));
    assert_eq!(extension["classification"], "public");
}

#[test]
fn document_lint_findings_map_to_their_declared_codes_and_element_metadata() {
    let element = |etype: &str, id: &str, target: Option<&str>| kaleidl::Element {
        etype: etype.to_string(),
        id: id.to_string(),
        context: None,
        definition: None,
        number: None,
        target: target.map(str::to_string),
        children: Vec::new(),
    };
    let mut root = element("document", "doc", None);
    root.add_child(element("clause", "loop", Some("loop")));
    root.add_child(element("clause", "c1", Some("ghost")));
    root.add_child(element("note", "", None));
    root.add_child(element("clause", "dup", None));
    root.add_child(element("clause", "dup", None));
    let findings = kaleidl::lint_document(&root);
    let diagnostics = kaleidl::document_lint_diagnostics(&findings);
    assert_eq!(diagnostics.len(), findings.len());
    for (finding, diagnostic) in findings.iter().zip(&diagnostics) {
        assert_eq!(diagnostic.source, "kaleidl");
        assert_eq!(diagnostic.message, finding.message);
        assert_eq!(diagnostic.severity.as_str(), finding.severity);
        assert_eq!(
            diagnostic
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.get("kaleidl.element"))
                .and_then(Value::as_str),
            finding.element.as_deref()
        );
        assert_valid_diagnostic(diagnostic);
    }
    let codes: Vec<&str> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    for expected in [
        "KALEIDL_SELF_TARGET",
        "KALEIDL_DANGLING_TARGET",
        "KALEIDL_MISSING_ELEMENT_ID",
        "KALEIDL_DUPLICATE_ELEMENT_ID",
    ] {
        assert!(codes.contains(&expected), "{expected} in {codes:?}");
    }
    // SARIF goes through the existing helper.
    let sarif = kaleidl::diagnostics_sarif(&diagnostics);
    assert_eq!(sarif["version"], "2.1.0");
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
}

#[test]
fn label_error_diagnostics_carry_the_code_severity_message_and_element() {
    let error = kaleidl::LabelError {
        element: Some("r1".to_string()),
        code: "KALEIDL_RESOLUTION_ERROR".to_string(),
        message: "target reference names no labeled element: \"ghost\"".to_string(),
    };
    let diagnostic = error.diagnostic();
    assert_eq!(diagnostic.code, "KALEIDL_RESOLUTION_ERROR");
    assert_eq!(diagnostic.severity, Severity::Error);
    assert_eq!(diagnostic.source, "kaleidl");
    assert_eq!(diagnostic.message, error.message);
    assert_eq!(
        diagnostic
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.get("kaleidl.element"))
            .and_then(Value::as_str),
        Some("r1")
    );
    assert_eq!(diagnostic.classification, Some(Classification::Public));
    assert_valid_diagnostic(&diagnostic);

    let idless = kaleidl::LabelError {
        element: None,
        code: "KALEIDL_SEQUENCE_EXHAUSTED".to_string(),
        message: "past the end".to_string(),
    };
    let diagnostic = idless.diagnostic();
    assert_eq!(diagnostic.code, "KALEIDL_SEQUENCE_EXHAUSTED");
    assert!(diagnostic.metadata.is_none());
    assert_valid_diagnostic(&diagnostic);
}
