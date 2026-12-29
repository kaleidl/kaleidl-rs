//! Precono diagnostics and channels (kaleidl/kaleidl-rs#121): the
//! profile fragment validates against the Precono schema and registry,
//! every core failure maps to its `KALEIDL_*` diagnostic, channel
//! events are filtered by declaration and level, and nothing is emitted
//! unless a host installs a handler.

use std::sync::{Arc, Mutex, MutexGuard};

use kaleidl::{
    lint, load_lml, load_profile, load_yaml, ChannelHandler, ChannelLogger, Error, LmlError,
};
use precono::{Level, LogEvent, Registry, Severity};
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
