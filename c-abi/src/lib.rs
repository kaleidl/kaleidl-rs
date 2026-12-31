//! C ABI for the kaleidl core (kaleidl/kaleidl-rs#138): JSON in, JSON
//! out behind three C entry points, so non-Rust ecosystems — Java FFI,
//! Go cgo, .NET P/Invoke, PHP FFI — drive the same engine as the native
//! runtimes.
//!
//! * [`kaleidl_version`] — the ABI version string (static; never freed)
//! * [`kaleidl_call`] — an op name plus a JSON request in, a JSON
//!   response envelope out
//! * [`kaleidl_free`] — releases a string [`kaleidl_call`] returned
//!
//! The envelope is `{"ok":true,"result":<value>}` or
//! `{"ok":false,"error":{"code":"KALEIDL_*","message":"..."}}`. The
//! error codes are the core diagnostics mapping: `KALEIDL_PARSE_ERROR`,
//! `KALEIDL_RESOLUTION_ERROR`, `KALEIDL_SEQUENCE_EXHAUSTED`, and
//! `KALEIDL_ERROR` for everything else (unknown op, malformed request
//! shape). The ops and their exact request/response shapes are
//! documented in `c-abi/README.md`.

use std::collections::{HashMap, HashSet};
use std::ffi::{c_char, CStr, CString};
use std::panic::{catch_unwind, AssertUnwindSafe};

use kaleidl::{Element, Engine, Error, Label, LmlError, Profile};
use serde_json::{json, Map, Value};

/// The C ABI version — the crate version, kept in lockstep with the
/// core at release time.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The ops the dispatcher knows.
pub const OPS: &[&str] = &[
    "label",
    "manifest",
    "verify",
    "lint",
    "lint_document",
    "label_report",
    "validate",
    "compile",
    "to_lml",
    "sequences",
];

const CODE_ERROR: &str = "KALEIDL_ERROR";
const CODE_PARSE: &str = "KALEIDL_PARSE_ERROR";
const CODE_RESOLUTION: &str = "KALEIDL_RESOLUTION_ERROR";
const CODE_SEQUENCE_EXHAUSTED: &str = "KALEIDL_SEQUENCE_EXHAUSTED";

/// A failure inside an op: the `KALEIDL_*` code and message the error
/// envelope reports.
#[derive(Debug)]
struct AbiError {
    code: &'static str,
    message: String,
}

impl AbiError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<Error> for AbiError {
    fn from(error: Error) -> Self {
        let code = match error {
            Error::Parse(_) => CODE_PARSE,
            Error::Resolution(_) => CODE_RESOLUTION,
            Error::SequenceExhausted(_) => CODE_SEQUENCE_EXHAUSTED,
            // `Error` is non-exhaustive; anything else is the base error.
            _ => CODE_ERROR,
        };
        Self::new(code, error.to_string())
    }
}

impl From<LmlError> for AbiError {
    fn from(error: LmlError) -> Self {
        // The core's LmlError -> Error conversion applies the same
        // parse-vs-resolution classification its diagnostics use.
        AbiError::from(Error::from(error))
    }
}

fn ok_envelope(result: Value) -> String {
    json!({ "ok": true, "result": result }).to_string()
}

fn error_envelope(code: &str, message: &str) -> String {
    json!({
        "ok": false,
        "error": { "code": code, "message": message }
    })
    .to_string()
}

/// The decoded request: the common fields every op reads. An empty (or
/// whitespace-only) request string is treated as `{}`. Ops validate the
/// fields they need; absent or wrong-typed fields are request errors
/// (`KALEIDL_ERROR`).
struct Request {
    object: Map<String, Value>,
    format: String,
    labels: HashMap<String, String>,
}

impl Request {
    fn parse(request_json: &str) -> Result<Self, AbiError> {
        let trimmed = request_json.trim();
        let value: Value = if trimmed.is_empty() {
            Value::Object(Map::new())
        } else {
            serde_json::from_str(trimmed).map_err(|err| {
                AbiError::new(CODE_PARSE, format!("request JSON parse failed: {err}"))
            })?
        };
        let object = match value {
            Value::Object(object) => object,
            _ => {
                return Err(AbiError::new(
                    CODE_ERROR,
                    "the request must be a JSON object",
                ))
            }
        };
        let format = match object.get("format") {
            None | Some(Value::Null) => "lml".to_string(),
            Some(Value::String(text)) => match text.as_str() {
                "lml" | "yaml" | "compiled" => text.clone(),
                other => {
                    return Err(AbiError::new(
                        CODE_ERROR,
                        format!(
                            "unknown profile format {other:?} \
                             (expected lml, yaml or compiled)"
                        ),
                    ))
                }
            },
            Some(_) => return Err(AbiError::new(CODE_ERROR, "format must be a string")),
        };
        let labels = match object.get("labels") {
            None | Some(Value::Null) => HashMap::new(),
            Some(Value::Object(map)) => map
                .iter()
                .map(|(key, value)| match value {
                    Value::String(text) => Ok((key.clone(), text.clone())),
                    _ => Err(AbiError::new(
                        CODE_ERROR,
                        format!("labels[{key:?}] must be a string"),
                    )),
                })
                .collect::<Result<HashMap<_, _>, _>>()?,
            Some(_) => return Err(AbiError::new(CODE_ERROR, "labels must be a JSON object")),
        };
        Ok(Self {
            object,
            format,
            labels,
        })
    }

    fn profile(&self) -> Result<Profile, AbiError> {
        let source = match self.object.get("profile") {
            Some(Value::String(text)) => text,
            Some(Value::Null) | None => {
                return Err(AbiError::new(CODE_ERROR, "missing request field: profile"))
            }
            Some(_) => return Err(AbiError::new(CODE_ERROR, "profile must be a string")),
        };
        load_profile_source(source, &self.format)
    }

    fn document(&self) -> Result<Element, AbiError> {
        let value = required_field(&self.object, "document")?;
        let document = json_or_string(value, "document")?;
        parse_element(document_root(&document))
    }

    fn expected(&self) -> Result<Value, AbiError> {
        let value = required_field(&self.object, "expected")?;
        json_or_string(value, "expected")
    }
}

fn required_field<'a>(object: &'a Map<String, Value>, key: &str) -> Result<&'a Value, AbiError> {
    match object.get(key) {
        None | Some(Value::Null) => Err(AbiError::new(
            CODE_ERROR,
            format!("missing request field: {key}"),
        )),
        Some(value) => Ok(value),
    }
}

/// A JSON value that may be given inline (an object) or as a JSON
/// string carrying the same JSON.
fn json_or_string(value: &Value, field: &str) -> Result<Value, AbiError> {
    match value {
        Value::String(text) => serde_json::from_str(text)
            .map_err(|err| AbiError::new(CODE_PARSE, format!("{field} JSON parse failed: {err}"))),
        other => Ok(other.clone()),
    }
}

/// Loads a profile from its source text in the requested realization:
/// `lml` (the default), `yaml`, or `compiled` (the cache form
/// `compile` writes).
fn load_profile_source(source: &str, format: &str) -> Result<Profile, AbiError> {
    match format {
        "lml" => kaleidl::load_lml(source).map_err(AbiError::from),
        "yaml" => kaleidl::load_yaml(source).map_err(AbiError::from),
        "compiled" => kaleidl::load_profile_compiled(source.as_bytes()).map_err(AbiError::from),
        other => Err(AbiError::new(
            CODE_ERROR,
            format!("unknown profile format {other:?} (expected lml, yaml or compiled)"),
        )),
    }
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
/// is a JSON object carrying a `type`, as in the CLI's document shape.
fn parse_element(value: &Value) -> Result<Element, AbiError> {
    let object = value
        .as_object()
        .filter(|object| object.get("type").is_some_and(|value| !value.is_null()))
        .ok_or_else(|| {
            AbiError::new(
                CODE_PARSE,
                "a document element is a JSON object with a type",
            )
        })?;
    let children = match object.get("children").and_then(Value::as_array) {
        Some(children) => children
            .iter()
            .map(parse_element)
            .collect::<Result<Vec<Element>, AbiError>>()?,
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

/// Loads the profile, parses the document and labels the tree with the
/// optional host label catalog.
fn label_document(request: &Request) -> Result<(Element, Engine), AbiError> {
    let profile = request.profile()?;
    let tree = request.document()?;
    let mut engine = Engine::new(profile, request.labels.clone()).map_err(AbiError::from)?;
    engine.label(&tree).map_err(AbiError::from)?;
    Ok((tree, engine))
}

/// The labels keyed by element id in document order — an id keeps its
/// first position and takes the last label, as the CLI's label and
/// manifest output do.
fn ordered_labels(tree: &Element, result: &kaleidl::Result) -> Vec<(String, Label)> {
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

/// The full provenance record of each label ([`Label::manifest`]),
/// keyed by element id in document order.
fn manifest_map(labels: &[(String, Label)]) -> Map<String, Value> {
    let mut out = Map::new();
    for (id, label) in labels {
        out.insert(id.clone(), label.manifest());
    }
    out
}

/// Anchor records keyed by element id (kaleidl/kaleidl-rs#136), in
/// document order: the ids the labeled result gave an anchor.
fn anchors_map(labels: &[(String, Label)], result: &kaleidl::Result) -> Value {
    let anchors = result.anchors_by_element_id();
    let mut out = Map::new();
    for (id, _) in labels {
        if let Some(anchor) = anchors.get(id) {
            out.insert(id.clone(), Value::String(anchor.clone()));
        }
    }
    Value::Object(out)
}

// ---------------------------------------------------------------------------
// Ops

fn op_label(request: &Request) -> Result<Value, AbiError> {
    let (tree, engine) = label_document(request)?;
    let labels = ordered_labels(&tree, engine.result());
    Ok(json!({
        "labels": Value::Object(manifest_map(&labels)),
        "anchors": anchors_map(&labels, engine.result()),
    }))
}

fn op_manifest(request: &Request) -> Result<Value, AbiError> {
    let (tree, engine) = label_document(request)?;
    let labels = ordered_labels(&tree, engine.result());
    Ok(Value::Object(manifest_map(&labels)))
}

/// One expected label: the fields a caller pins on an element. A bare
/// string expects the assignment form; an object checks whichever of
/// `assignment` / `reference` it carries.
struct ExpectedLabel {
    assignment: Option<Value>,
    reference: Option<Value>,
}

fn expected_labels(
    value: &Value,
) -> Result<(Vec<String>, HashMap<String, ExpectedLabel>), AbiError> {
    let object = value.as_object().ok_or_else(|| {
        AbiError::new(
            CODE_ERROR,
            "expected must be a JSON object: element id -> label",
        )
    })?;
    let mut order = Vec::with_capacity(object.len());
    let mut map = HashMap::with_capacity(object.len());
    for (id, raw) in object {
        let entry = match raw {
            Value::String(text) => ExpectedLabel {
                assignment: Some(Value::String(text.clone())),
                reference: None,
            },
            Value::Object(fields) => ExpectedLabel {
                assignment: fields.get("assignment").cloned(),
                reference: fields.get("reference").cloned(),
            },
            _ => {
                return Err(AbiError::new(
                    CODE_ERROR,
                    format!(
                        "expected label for {id:?} must be a string or an object \
                         with assignment and/or reference"
                    ),
                ))
            }
        };
        order.push(id.clone());
        map.insert(id.clone(), entry);
    }
    Ok((order, map))
}

fn compare_field(
    id: &str,
    field: &str,
    expected: &Value,
    actual: Option<&String>,
    mismatches: &mut Vec<Value>,
) {
    let actual_value = actual
        .map(|text| Value::String(text.clone()))
        .unwrap_or(Value::Null);
    if &actual_value != expected {
        mismatches.push(json!({
            "element": id,
            "field": field,
            "expected": expected,
            "actual": actual_value,
        }));
    }
}

fn op_verify(request: &Request) -> Result<Value, AbiError> {
    let expected_value = request.expected()?;
    let (order, expected) = expected_labels(&expected_value)?;
    let (tree, engine) = label_document(request)?;
    let labels = ordered_labels(&tree, engine.result());
    let mut mismatches: Vec<Value> = Vec::new();
    let mut checked: HashSet<&str> = HashSet::new();
    for (id, label) in &labels {
        checked.insert(id.as_str());
        match expected.get(id) {
            Some(entry) => {
                if let Some(want) = &entry.assignment {
                    compare_field(id, "assignment", want, Some(&label.value), &mut mismatches);
                }
                if let Some(want) = &entry.reference {
                    compare_field(
                        id,
                        "reference",
                        want,
                        Some(&label.reference),
                        &mut mismatches,
                    );
                }
            }
            None => {
                // An element the engine labels that `expected` does not
                // name: expected absent on both forms.
                compare_field(
                    id,
                    "assignment",
                    &Value::Null,
                    Some(&label.value),
                    &mut mismatches,
                );
                compare_field(
                    id,
                    "reference",
                    &Value::Null,
                    Some(&label.reference),
                    &mut mismatches,
                );
            }
        }
    }
    for id in &order {
        if checked.contains(id.as_str()) {
            continue;
        }
        let entry = &expected[id];
        if let Some(want) = &entry.assignment {
            compare_field(id, "assignment", want, None, &mut mismatches);
        }
        if let Some(want) = &entry.reference {
            compare_field(id, "reference", want, None, &mut mismatches);
        }
    }
    Ok(json!({
        "conformant": mismatches.is_empty(),
        "mismatches": mismatches,
    }))
}

fn op_lint(request: &Request) -> Result<Value, AbiError> {
    let profile = request.profile()?;
    let findings = kaleidl::lint(&profile);
    let findings = serde_json::to_value(&findings).map_err(|err| {
        AbiError::new(CODE_ERROR, format!("findings serialization failed: {err}"))
    })?;
    Ok(json!({ "findings": findings }))
}

/// The document lint (kaleidl/kaleidl-rs#136): the content tree alone,
/// no profile — each finding is the core's `DocumentFinding::to_json()`
/// shape, `{code, severity, element, message}` with `element` null when
/// the finding names none.
fn op_lint_document(request: &Request) -> Result<Value, AbiError> {
    let tree = request.document()?;
    let findings: Vec<Value> = kaleidl::lint_document(&tree)
        .iter()
        .map(|finding| finding.to_json())
        .collect();
    Ok(json!({ "findings": findings }))
}

/// Error-tolerant labeling (kaleidl/kaleidl-rs#136): the labels that
/// succeeded, their anchors and the per-element failures, in document
/// order. Profile, request and document-parse failures are error
/// envelopes; failures inside the run itself (planning, per-element
/// rendering) are entries in `errors`, each `{element, code, message}`
/// (element null for a planning failure).
fn op_label_report(request: &Request) -> Result<Value, AbiError> {
    let profile = request.profile()?;
    let tree = request.document()?;
    let mut engine = Engine::new(profile, request.labels.clone()).map_err(AbiError::from)?;
    let report = engine.label_report(&tree);
    let labels = ordered_labels(&tree, &report.result);
    let errors: Vec<Value> = report.errors.iter().map(|error| error.to_json()).collect();
    Ok(json!({
        "labels": Value::Object(manifest_map(&labels)),
        "anchors": anchors_map(&labels, &report.result),
        "errors": errors,
    }))
}

fn op_validate(request: &Request) -> Result<Value, AbiError> {
    let profile = request.profile()?;
    Ok(json!({
        "valid": true,
        "instances": profile.instances.len(),
    }))
}

fn op_compile(request: &Request) -> Result<Value, AbiError> {
    let profile = request.profile()?;
    let bytes = kaleidl::profile_to_compiled(&profile).map_err(AbiError::from)?;
    let compiled = String::from_utf8(bytes).map_err(|err| {
        AbiError::new(CODE_ERROR, format!("compiled profile is not UTF-8: {err}"))
    })?;
    Ok(json!({ "compiled": compiled }))
}

fn op_to_lml(request: &Request) -> Result<Value, AbiError> {
    let profile = request.profile()?;
    let lml = kaleidl::profile_to_lml(&profile).map_err(AbiError::from)?;
    Ok(json!({ "lml": lml }))
}

fn op_sequences() -> Result<Value, AbiError> {
    let builtins = kaleidl::builtin_sequence_names();
    Ok(json!({ "builtins": builtins }))
}

fn dispatch_op(op: &str, request_json: &str) -> Result<Value, AbiError> {
    if !OPS.contains(&op) {
        return Err(AbiError::new(CODE_ERROR, format!("unknown op {op:?}")));
    }
    let request = Request::parse(request_json)?;
    match op {
        "label" => op_label(&request),
        "manifest" => op_manifest(&request),
        "verify" => op_verify(&request),
        "lint" => op_lint(&request),
        "lint_document" => op_lint_document(&request),
        "label_report" => op_label_report(&request),
        "validate" => op_validate(&request),
        "compile" => op_compile(&request),
        "to_lml" => op_to_lml(&request),
        "sequences" => op_sequences(),
        _ => unreachable!("every op in OPS is dispatched above"),
    }
}

/// The response envelope for `op` and `request_json` as a JSON string —
/// the safe Rust form of [`kaleidl_call`].
pub fn call(op: &str, request_json: &str) -> String {
    match dispatch_op(op, request_json) {
        Ok(result) => ok_envelope(result),
        Err(error) => error_envelope(error.code, &error.message),
    }
}

/// The ABI version as a Rust string (the safe form of
/// [`kaleidl_version`]).
pub fn version() -> &'static str {
    VERSION
}

// ---------------------------------------------------------------------------
// The C ABI surface

/// The ABI version, as a static NUL-terminated C string. Never free it.
#[no_mangle]
pub extern "C" fn kaleidl_version() -> *const c_char {
    static VERSION_C: std::sync::OnceLock<CString> = std::sync::OnceLock::new();
    VERSION_C
        .get_or_init(|| CString::new(VERSION).expect("the version has no NUL"))
        .as_ptr()
}

fn into_c_string(text: String) -> *mut c_char {
    match CString::new(text) {
        Ok(text) => text.into_raw(),
        Err(_) => CString::new(error_envelope(
            CODE_ERROR,
            "the response contained an interior NUL",
        ))
        .expect("the fallback envelope has no NUL")
        .into_raw(),
    }
}

/// Dispatches `op` with the JSON request `request_json` and returns the
/// JSON response envelope.
///
/// `op` and `request_json` are NUL-terminated UTF-8 C strings. The
/// returned string is a heap-allocated, NUL-terminated UTF-8 JSON
/// envelope that the caller releases with [`kaleidl_free`]. Returns NULL
/// when `op` or `request_json` is NULL.
///
/// # Safety
///
/// `op` and `request_json` must be valid NUL-terminated C strings (or
/// NULL).
#[no_mangle]
pub unsafe extern "C" fn kaleidl_call(
    op: *const c_char,
    request_json: *const c_char,
) -> *mut c_char {
    if op.is_null() || request_json.is_null() {
        return std::ptr::null_mut();
    }
    let response = catch_unwind(AssertUnwindSafe(|| {
        let op = match unsafe { CStr::from_ptr(op) }.to_str() {
            Ok(text) => text,
            Err(_) => return error_envelope(CODE_PARSE, "op is not valid UTF-8"),
        };
        let request_json = match unsafe { CStr::from_ptr(request_json) }.to_str() {
            Ok(text) => text,
            Err(_) => return error_envelope(CODE_PARSE, "request is not valid UTF-8"),
        };
        call(op, request_json)
    }))
    .unwrap_or_else(|_| error_envelope(CODE_ERROR, "panic in the kaleidl core"));
    into_c_string(response)
}

/// Frees a string returned by [`kaleidl_call`]. NULL is a no-op.
///
/// # Safety
///
/// `ptr` must be a pointer returned by [`kaleidl_call`] that has not yet
/// been freed, or NULL. Never pass the [`kaleidl_version`] string.
#[no_mangle]
pub unsafe extern "C" fn kaleidl_free(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    drop(unsafe { CString::from_raw(ptr) });
}
