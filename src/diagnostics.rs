//! Precono diagnostics and channels (kaleidl/kaleidl-rs#121): the
//! shared diagnostics-and-channels contract (precono.org) as API data.
//!
//! * [`profile`] is the `kaleidl` profile fragment — the diagnostic-code
//!   dictionary (core failures, profile lint findings and document lint
//!   findings), the declared `kaleidl.profile` channel and the
//!   `kaleidl.instance` / `kaleidl.element` / `kaleidl.path` extensions,
//!   each with its data classification — validated by
//!   [`precono::validate_profile`] and aggregated by a host into a
//!   [`precono::Registry`].
//! * [`diagnostic_for`] / [`Error::diagnostic`] / [`LmlError::diagnostic`]
//!   map a core failure to its `KALEIDL_*` [`precono::Diagnostic`];
//!   [`Finding::diagnostic`] maps a [`lint`](crate::lint) finding and
//!   attaches a validated [`precono::Fix`] where a machine-applicable
//!   remediation exists; [`LabelError::diagnostic`] maps an
//!   error-tolerant run's per-element failure; and
//!   [`document_lint_diagnostics`] maps
//!   [`lint_document`](crate::lint_document) findings. Every diagnostic
//!   and channel event carries a [`precono::Classification`]: a message
//!   carrying the profile path (`kaleidl.path`, or the `kaleidl.profile`
//!   channel) is `internal`, everything else `public`.
//! * [`ChannelLogger`] emits [`precono::LogEvent`] values on the declared
//!   channels only and filters them by the channel's declared minimum
//!   level. A host installs a [`ChannelHandler`] with
//!   [`set_channel_handler`]; the default [`NullHandler`] discards every
//!   event, so the library prints nothing on its own.
//! * [`diagnostics_sarif`] / [`lint_sarif`] project diagnostics to a
//!   SARIF 2.1.0 document through the SDK's [`precono::to_sarif`].
//!
//! Profile loading (`crate::load_profile`) emits a `kaleidl.profile`
//! event to the installed handler.

use std::sync::{Arc, OnceLock, RwLock};

use precono::{Applicability, Channel, Classification, Diagnostic, Fix, Level, LogEvent, Severity};
use serde_json::{json, Map, Value};

use crate::{DocumentFinding, Error, Finding, LabelError, LmlError, Profile};

/// The `source` value the library puts in diagnostics and channels.
pub const SOURCE: &str = "kaleidl";

/// The declared channel profile-loading telemetry is emitted on.
pub const PROFILE_CHANNEL: &str = "kaleidl.profile";

/// The classification of a message that names no profile path: its
/// content is public.
const PUBLIC_CLASSIFICATION: Classification = Classification::Public;

/// The classification of a profile path: the path is a filesystem
/// location, so `kaleidl.path` and the `kaleidl.profile` channel that
/// reports one are `internal`.
const PATH_CLASSIFICATION: Classification = Classification::Internal;

/// The classification of a message given the attributes it carries: the
/// most restrictive classification the profile declares for them, or
/// `floor` when none is more restrictive. Only keys the profile declares
/// as extensions (`<profile>.<attribute>`) carry a label; any other
/// attribute leaves the classification at `floor`.
fn classification_with(
    attributes: Option<&Map<String, Value>>,
    floor: Classification,
) -> Classification {
    let Some(attributes) = attributes else {
        return floor;
    };
    let extensions = profile()["extensions"]
        .as_object()
        .expect("the kaleidl profile declares extensions");
    attributes
        .keys()
        .filter_map(|key| extensions.get(key))
        .filter_map(|declaration| declaration.get("classification"))
        .filter_map(Value::as_str)
        .filter_map(|raw| raw.parse::<Classification>().ok())
        .fold(floor, Classification::max)
}

fn code_entry(summary: &str, default_severity: &str) -> Value {
    json!({
        "source": SOURCE,
        "default_severity": default_severity,
        "summary": summary,
        "doc_url": "https://www.precono.org/docs/",
    })
}

/// The `kaleidl` Precono profile fragment: source `kaleidl`, the
/// `KALEIDL_*` diagnostic codes the core raises and its lint findings
/// map to, the `kaleidl.*` extension attributes, and the declared
/// `kaleidl.profile` channel.
pub fn profile() -> &'static Value {
    static PROFILE: OnceLock<Value> = OnceLock::new();
    PROFILE.get_or_init(|| {
        json!({
            "profile": SOURCE,
            "profile_version": "0.1.0",
            "schema_version": precono::SCHEMA_VERSION,
            "source": SOURCE,
            "description":
                "Kaleidl — the MN 112 (LADL) labeling engine: LADL profile loading, \
                 linting and labeling of content trees.",
            "code_prefixes": ["KALEIDL_"],
            "codes": {
                "KALEIDL_ERROR": code_entry(
                    "A Kaleidl failure that is not otherwise classified.", "error"),
                "KALEIDL_PARSE_ERROR": code_entry(
                    "A profile document could not be parsed.", "error"),
                "KALEIDL_RESOLUTION_ERROR": code_entry(
                    "A profile references an instance that is not declared.", "error"),
                "KALEIDL_SEQUENCE_EXHAUSTED": code_entry(
                    "A sequence cannot produce the requested position.", "error"),
                "KALEIDL_UNREACHABLE_INSTANCE": code_entry(
                    "A profile instance is not reachable from the label style.", "warning"),
                "KALEIDL_CONTEXT_WITHOUT_LABELLER": code_entry(
                    "A label context has no labeller.", "warning"),
                "KALEIDL_LABELLER_WITHOUT_TEMPLATE": code_entry(
                    "A labeller has no label template.", "warning"),
                "KALEIDL_DUPLICATE_LABELLER_ID": code_entry(
                    "More than one labeller shares the same model id.", "warning"),
                "KALEIDL_SEQUENCE_SHADOWS_BUILTIN": code_entry(
                    "A profile sequence shadows a built-in MN 112 sequence.", "warning"),
                "KALEIDL_MISSING_ELEMENT_ID": code_entry(
                    "A content element has no id.", "warning"),
                "KALEIDL_DUPLICATE_ELEMENT_ID": code_entry(
                    "More than one content element shares the same id.", "error"),
                "KALEIDL_SELF_TARGET": code_entry(
                    "A content element targets itself.", "error"),
                "KALEIDL_DANGLING_TARGET": code_entry(
                    "A content element targets an unknown element id.", "error"),
            },
            "extensions": {
                "kaleidl.element": {
                    "type": "string",
                    "description":
                        "Content element id involved in the diagnostic, e.g. a document \
                         lint finding's element.",
                    "applies_to": ["Diagnostic"],
                    "classification": PUBLIC_CLASSIFICATION.as_str(),
                },
                "kaleidl.instance": {
                    "type": "string",
                    "description":
                        "Profile instance name involved in the diagnostic, e.g. a lint \
                         finding's instance.",
                    "applies_to": ["Diagnostic"],
                    "classification": PUBLIC_CLASSIFICATION.as_str(),
                },
                "kaleidl.path": {
                    "type": "string",
                    "description": "Profile file path involved in the diagnostic or event.",
                    "applies_to": ["Diagnostic", "LogEvent"],
                    "classification": PATH_CLASSIFICATION.as_str(),
                },
            },
            "channels": [
                {
                    "name": PROFILE_CHANNEL,
                    "level": "info",
                    "source": SOURCE,
                    "description": "Profile loading and linting telemetry.",
                    "classification": PATH_CLASSIFICATION.as_str(),
                },
            ],
        })
    })
}

/// The channels the profile declares, parsed as [`precono::Channel`]
/// values.
pub fn channels() -> &'static [Channel] {
    static CHANNELS: OnceLock<Vec<Channel>> = OnceLock::new();
    CHANNELS.get_or_init(|| {
        profile()["channels"]
            .as_array()
            .expect("the kaleidl profile declares channels")
            .iter()
            .map(|value| Channel::from_value(value).expect("declared channel validates"))
            .collect()
    })
}

fn diagnostic(
    code: &str,
    severity: Severity,
    message: impl Into<String>,
    metadata: Option<Map<String, Value>>,
    fix: Option<Fix>,
) -> Diagnostic {
    let classification = classification_with(metadata.as_ref(), PUBLIC_CLASSIFICATION);
    let mut value = json!({
        "schema_version": precono::SCHEMA_VERSION,
        "code": code,
        "severity": severity.as_str(),
        "message": message.into(),
        "source": SOURCE,
        "classification": classification.as_str(),
    });
    if let Some(metadata) = metadata {
        value["metadata"] = Value::Object(metadata);
    }
    if let Some(fix) = fix {
        value["fix"] = fix.to_value();
    }
    Diagnostic::from_value(&value).expect("a Kaleidl diagnostic satisfies the Precono schema")
}

/// The `KALEIDL_*` code of a core failure: by error kind
/// (`KALEIDL_PARSE_ERROR`, `KALEIDL_RESOLUTION_ERROR`,
/// `KALEIDL_SEQUENCE_EXHAUSTED`; `KALEIDL_ERROR` otherwise).
pub(crate) fn code_for_error(error: &Error) -> &'static str {
    match error {
        Error::Parse(_) => "KALEIDL_PARSE_ERROR",
        Error::Resolution(_) => "KALEIDL_RESOLUTION_ERROR",
        Error::SequenceExhausted(_) => "KALEIDL_SEQUENCE_EXHAUSTED",
        Error::Other(_) => "KALEIDL_ERROR",
    }
}

/// The [`precono::Diagnostic`] for a core failure: the code by error
/// kind (`KALEIDL_PARSE_ERROR`, `KALEIDL_RESOLUTION_ERROR`,
/// `KALEIDL_SEQUENCE_EXHAUSTED`; `KALEIDL_ERROR` otherwise), severity
/// `error`, source `kaleidl`, and the error's message.
pub fn diagnostic_for(error: &Error) -> Diagnostic {
    diagnostic(
        code_for_error(error),
        Severity::Error,
        error.to_string(),
        None,
        None,
    )
}

/// The [`precono::Diagnostic`] for an LML loading failure:
/// `KALEIDL_RESOLUTION_ERROR` when a reference does not resolve,
/// `KALEIDL_PARSE_ERROR` otherwise.
pub fn diagnostic_for_lml(error: &LmlError) -> Diagnostic {
    let code = if error.is_resolution() {
        "KALEIDL_RESOLUTION_ERROR"
    } else {
        "KALEIDL_PARSE_ERROR"
    };
    diagnostic(code, Severity::Error, error.to_string(), None, None)
}

impl Error {
    /// The failure as a [`precono::Diagnostic`] ([`diagnostic_for`]).
    pub fn diagnostic(&self) -> Diagnostic {
        diagnostic_for(self)
    }
}

impl LmlError {
    /// The failure as a [`precono::Diagnostic`]
    /// ([`diagnostic_for_lml`]).
    pub fn diagnostic(&self) -> Diagnostic {
        diagnostic_for_lml(self)
    }
}

impl LabelError {
    /// The per-element failure of an error-tolerant labeling run as a
    /// [`precono::Diagnostic`] (kaleidl/kaleidl-rs#136): its `KALEIDL_*`
    /// code, severity `error`, its message, and the element id carried
    /// as the `kaleidl.element` extension attribute when it names one.
    pub fn diagnostic(&self) -> Diagnostic {
        let metadata = self.element.as_ref().map(|element| {
            let mut metadata = Map::new();
            metadata.insert("kaleidl.element".to_string(), json!(element));
            metadata
        });
        diagnostic(
            &self.code,
            Severity::Error,
            self.message.clone(),
            metadata,
            None,
        )
    }
}

/// The profile lint check code to the `KALEIDL_*` profile code.
const LINT_CODES: [(&str, &str); 5] = [
    ("unreachable_instance", "KALEIDL_UNREACHABLE_INSTANCE"),
    (
        "context_without_labeller",
        "KALEIDL_CONTEXT_WITHOUT_LABELLER",
    ),
    (
        "labeller_without_template",
        "KALEIDL_LABELLER_WITHOUT_TEMPLATE",
    ),
    ("duplicate_labeller_id", "KALEIDL_DUPLICATE_LABELLER_ID"),
    (
        "sequence_shadows_builtin",
        "KALEIDL_SEQUENCE_SHADOWS_BUILTIN",
    ),
];

/// The machine-applicable fix for a lint finding, when one exists.
///
/// An `unreachable_instance` finding deletes the instance: the edit is
/// anchored on an abstract [`precono::Location`] carrying the instance
/// name as its `symbol`, and carries no replacement (deletion). Nothing
/// in the style reaches the instance, so deleting it changes no label.
/// The other lint findings have no single deterministic edit — a missing
/// template, an ambiguous labeller id or a shadowed sequence needs a
/// human choice — and carry no fix.
fn finding_fix(finding: &Finding) -> Option<Fix> {
    if finding.code != "unreachable_instance" {
        return None;
    }
    let instance = finding.instance.as_deref()?;
    let value = json!({
        "applicability": Applicability::Safe.as_str(),
        "confidence": 0.9,
        "rationale": format!(
            "Instance {instance:?} is not reachable from the label style — no context, \
             labeller or template references it — so deleting it changes no label."
        ),
        "edits": [
            {
                "location": { "symbol": instance },
            },
        ],
        "links": ["https://www.precono.org/docs/"],
    });
    Some(Fix::from_value(&value).expect("a Kaleidl lint fix satisfies the Precono schema"))
}

/// The [`precono::Diagnostic`] for a [`lint`](crate::lint) finding: the
/// finding's check code mapped to its `KALEIDL_*` profile code, the
/// finding's severity and message, its instance carried as the
/// `kaleidl.instance` extension attribute, and a validated
/// [`precono::Fix`] where a machine-applicable remediation exists.
pub fn diagnostic_for_finding(finding: &Finding) -> Diagnostic {
    let code = LINT_CODES
        .iter()
        .find(|(finding_code, _)| *finding_code == finding.code)
        .map(|(_, code)| *code)
        .unwrap_or("KALEIDL_ERROR");
    let severity = finding
        .severity
        .parse::<Severity>()
        .unwrap_or(Severity::Error);
    let metadata = finding.instance.as_ref().map(|instance| {
        let mut metadata = Map::new();
        metadata.insert("kaleidl.instance".to_string(), json!(instance));
        metadata
    });
    diagnostic(
        code,
        severity,
        finding.message.clone(),
        metadata,
        finding_fix(finding),
    )
}

impl Finding {
    /// The finding as a [`precono::Diagnostic`]
    /// ([`diagnostic_for_finding`]).
    pub fn diagnostic(&self) -> Diagnostic {
        diagnostic_for_finding(self)
    }
}

/// The [`precono::Diagnostic`] for every finding of a
/// [`lint`](crate::lint) run.
pub fn lint_diagnostics(findings: &[Finding]) -> Vec<Diagnostic> {
    findings.iter().map(Finding::diagnostic).collect()
}

/// The SARIF 2.1.0 document for `diagnostics`, projected through the
/// SDK's [`precono::to_sarif`].
pub fn diagnostics_sarif(diagnostics: &[Diagnostic]) -> Value {
    precono::to_sarif(&json!({ "diagnostics": diagnostics }))
}

/// The document lint check code to the `KALEIDL_*` profile code
/// (kaleidl/kaleidl-rs#136).
const DOCUMENT_LINT_CODES: [(&str, &str); 4] = [
    ("missing_element_id", "KALEIDL_MISSING_ELEMENT_ID"),
    ("duplicate_element_id", "KALEIDL_DUPLICATE_ELEMENT_ID"),
    ("self_target", "KALEIDL_SELF_TARGET"),
    ("dangling_target", "KALEIDL_DANGLING_TARGET"),
];

/// The [`precono::Diagnostic`] for a document lint finding: the
/// finding's check code mapped to its `KALEIDL_*` profile code, its
/// severity and message, and its element id carried as the
/// `kaleidl.element` extension attribute when it names one.
pub fn document_lint_diagnostic(finding: &DocumentFinding) -> Diagnostic {
    let code = DOCUMENT_LINT_CODES
        .iter()
        .find(|(finding_code, _)| *finding_code == finding.code)
        .map(|(_, code)| *code)
        .unwrap_or("KALEIDL_ERROR");
    let severity = finding
        .severity
        .parse::<Severity>()
        .unwrap_or(Severity::Error);
    let metadata = finding.element.as_ref().map(|element| {
        let mut metadata = Map::new();
        metadata.insert("kaleidl.element".to_string(), json!(element));
        metadata
    });
    diagnostic(code, severity, finding.message.clone(), metadata, None)
}

/// The [`precono::Diagnostic`] for every finding of a
/// [`lint_document`](crate::lint_document) run.
pub fn document_lint_diagnostics(findings: &[DocumentFinding]) -> Vec<Diagnostic> {
    findings.iter().map(document_lint_diagnostic).collect()
}

/// The SARIF 2.1.0 document for every lint finding of `profile`,
/// projected through the SDK's [`precono::to_sarif`].
pub fn lint_sarif(profile: &Profile) -> Value {
    diagnostics_sarif(&lint_diagnostics(&profile.lint()))
}

/// The host-installed sink for channel telemetry. A handler receives
/// every [`precono::LogEvent`] a [`ChannelLogger`] emits; the default
/// [`NullHandler`] discards them all. A closure
/// `Fn(&precono::LogEvent) + Send + Sync` is a handler too.
pub trait ChannelHandler: Send + Sync {
    fn handle(&self, event: &LogEvent);

    /// True for a handler that discards every event (the default
    /// [`NullHandler`]): the logger then constructs no event at all.
    fn is_null(&self) -> bool {
        false
    }
}

/// The default channel handler: drops every event. The library prints
/// nothing unless a host installs a handler with
/// [`set_channel_handler`].
#[derive(Debug, Clone, Copy, Default)]
pub struct NullHandler;

impl ChannelHandler for NullHandler {
    fn handle(&self, _event: &LogEvent) {}

    fn is_null(&self) -> bool {
        true
    }
}

impl<F> ChannelHandler for F
where
    F: Fn(&LogEvent) + Send + Sync,
{
    fn handle(&self, event: &LogEvent) {
        self(event);
    }
}

fn null_handler() -> Arc<dyn ChannelHandler> {
    Arc::new(NullHandler)
}

/// The installed channel handler; the null handler while a host has not
/// installed one.
static HANDLER: RwLock<Option<Arc<dyn ChannelHandler>>> = RwLock::new(None);

/// The installed channel handler; the default [`NullHandler`] while a
/// host has not installed one.
pub fn channel_handler() -> Arc<dyn ChannelHandler> {
    HANDLER
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .unwrap_or_else(null_handler)
}

/// Installs the host's channel handler: profile loading and [`log`]
/// deliver events to it.
pub fn set_channel_handler(handler: Arc<dyn ChannelHandler>) {
    *HANDLER
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(handler);
}

/// Restores the default [`NullHandler`].
pub fn clear_channel_handler() {
    *HANDLER
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

fn level_rank(level: Level) -> usize {
    Level::ALL
        .iter()
        .position(|candidate| *candidate == level)
        .expect("a Precono level is in the vocabulary")
}

/// The declared-channel logger: accepts only channels the profile
/// declares, drops events below the channel's declared minimum level,
/// and hands [`precono::LogEvent`] values to the handler. With the
/// default [`NullHandler`] no event is constructed.
#[derive(Clone)]
pub struct ChannelLogger {
    handler: Arc<dyn ChannelHandler>,
}

impl Default for ChannelLogger {
    fn default() -> Self {
        Self::with_handler(null_handler())
    }
}

impl ChannelLogger {
    /// A logger delivering events to `handler`.
    pub fn with_handler(handler: Arc<dyn ChannelHandler>) -> Self {
        Self { handler }
    }

    /// A logger delivering events to the process-wide installed handler
    /// ([`channel_handler`]).
    pub fn installed() -> Self {
        Self::with_handler(channel_handler())
    }

    /// The handler this logger delivers to.
    pub fn handler(&self) -> &Arc<dyn ChannelHandler> {
        &self.handler
    }

    /// Emits `level` on `channel` with a message and attributes.
    /// Returns the [`precono::LogEvent`], or `None` when the channel is
    /// not declared, the level is below the channel's declared minimum,
    /// or the handler is the null handler.
    pub fn log(
        &self,
        channel: &str,
        level: Level,
        message: Option<&str>,
        attributes: Option<Map<String, Value>>,
    ) -> Option<LogEvent> {
        let declared = channels()
            .iter()
            .find(|candidate| candidate.name == channel)?;
        if level_rank(level) < level_rank(declared.level) {
            return None;
        }
        if self.handler.is_null() {
            return None;
        }
        let classification = classification_with(
            attributes.as_ref(),
            declared.classification.unwrap_or(PUBLIC_CLASSIFICATION),
        );
        let mut value = json!({
            "schema_version": precono::SCHEMA_VERSION,
            "timestamp": utc_timestamp(),
            "channel": channel,
            "level": level.as_str(),
            "classification": classification.as_str(),
        });
        if let Some(message) = message {
            value["message"] = Value::String(message.to_string());
        }
        if let Some(attributes) = attributes {
            value["attributes"] = Value::Object(attributes);
        }
        let event = LogEvent::from_value(&value)
            .expect("a Kaleidl channel event satisfies the Precono schema");
        self.handler.handle(&event);
        Some(event)
    }
}

/// Emits a telemetry event on a declared channel to the installed
/// channel handler. Returns the [`precono::LogEvent`], or `None` when
/// the event is dropped (undeclared channel, level below the channel's
/// declared minimum, or the null handler).
pub fn log(
    channel: &str,
    level: Level,
    message: Option<&str>,
    attributes: Option<Map<String, Value>>,
) -> Option<LogEvent> {
    ChannelLogger::installed().log(channel, level, message, attributes)
}

/// Emits the profile-load telemetry event on the declared
/// `kaleidl.profile` channel.
pub(crate) fn log_profile_loaded(path: &str, instances: usize) -> Option<LogEvent> {
    let mut attributes = Map::new();
    attributes.insert("path".to_string(), json!(path));
    attributes.insert("instances".to_string(), json!(instances));
    log(
        PROFILE_CHANNEL,
        Level::Info,
        Some("Loaded profile"),
        Some(attributes),
    )
}

fn utc_timestamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    format_utc(seconds)
}

/// RFC 3339 UTC timestamp (second resolution) for Unix epoch seconds.
fn format_utc(seconds: u64) -> String {
    let days = (seconds / 86_400) as i64;
    let time = seconds % 86_400;
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        time / 3600,
        (time % 3600) / 60,
        time % 60
    )
}

/// The Gregorian civil date for days since 1970-01-01 (Howard Hinnant's
/// `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 {
        shifted
    } else {
        shifted - 146_096
    } / 146_097;
    let day_of_era = (shifted - era * 146_097) as u64;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era as i64 + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * month_index + 2) / 5 + 1) as u32;
    let month = (if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    }) as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_utc_renders_known_instants() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(86_399), "1970-01-01T23:59:59Z");
        assert_eq!(format_utc(86_400), "1970-01-02T00:00:00Z");
        // 2024-02-29T12:34:56Z (leap day), Unix 1_709_210_096.
        assert_eq!(format_utc(1_709_210_096), "2024-02-29T12:34:56Z");
        // 2026-12-30T00:00:00Z, Unix 1_798_588_800.
        assert_eq!(format_utc(1_798_588_800), "2026-12-30T00:00:00Z");
    }

    #[test]
    fn levels_rank_in_schema_order() {
        assert!(level_rank(Level::Info) > level_rank(Level::Debug));
        assert!(level_rank(Level::Fatal) > level_rank(Level::Error));
    }
}
