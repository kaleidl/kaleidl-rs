//! LML (LutaML) profile loading — the textual MN 112 realization —
//! through the sealed parsanol `ladl` grammar artifact.
//!
//! Provenance: parsanol/grammars grammars/ladl.parg (the `ladl` flavor,
//! the MN 112 LADL labeling-profile realization), artifact
//! sha256:8589c19b551a97bdd94c20320c14bf45a4d0bb3b23ada2b47d69dfba9a6e8608,
//! compiled with parsanol 1.8.18.3. This seal carries the module syntax
//! of kaleidl/kaleidl-rs#87 on top of the previous ladl source: the
//! top-level `import "path"` directive and the `override` instance
//! keyword. The registry's corpus freezes the kaleidl golden fixtures.
//! Re-vendor the artifact from parsanol/grammars when its seal changes —
//! never hand-edit it here. The seal is a raw-byte digest, so the
//! artifact travels as a vendored file and `PargArtifact::from_json`
//! re-verifies it on load.
//!
//! The tree mapper mirrors kaleidl-ts/src/lml.ts: value kinds are
//! string (raw, with quotes — unquote), integer, symbol (bare →
//! `{ref: Name}`), `ref:(Name)` (→ `{ref: Name}`), arrays, inline
//! blocks (→ nested objects) and prose (trim the braces).

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::OnceLock;

use parsanol::PargArtifact;
use serde_json::{json, Map, Value};

use crate::{Error, Instance, Profile};

/// The sealed parsanol `ladl` grammar artifact, byte-exact as baked by
/// parsanol/grammars (LF line endings).
pub const LML_ARTIFACT: &str = include_str!("lml-artifact.json");

/// The artifact seal — the checksum the envelope carries; verified on
/// every load by the parsanol runtime.
pub const LML_ARTIFACT_CHECKSUM: &str =
    "sha256:8589c19b551a97bdd94c20320c14bf45a4d0bb3b23ada2b47d69dfba9a6e8608";

/// LML loading failure: artifact verification, parse rejection, or a
/// tree that does not carry the instance shape the mapper expects.
#[derive(Debug)]
pub struct LmlError {
    message: String,
    resolution: bool,
}

impl LmlError {
    pub(crate) fn parse(message: impl Into<String>) -> Self {
        LmlError {
            message: message.into(),
            resolution: false,
        }
    }

    pub(crate) fn resolution(message: impl Into<String>) -> Self {
        LmlError {
            message: message.into(),
            resolution: true,
        }
    }

    pub(crate) fn is_resolution(&self) -> bool {
        self.resolution
    }

    pub(crate) fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for LmlError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for LmlError {}

impl From<parsanol::PargError> for LmlError {
    fn from(err: parsanol::PargError) -> Self {
        LmlError::parse(err.to_string())
    }
}

/// The artifact text with line endings normalized to LF. The seal is a
/// raw-byte digest over the LF source, so a CRLF checkout of the
/// vendored `lml-artifact.json` (Windows `core.autocrlf`, an archive
/// tool that rewrites line endings, a mirror) must not break
/// verification (kaleidl/kaleidl-rs#183).
fn normalized_artifact_text(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('\r') {
        std::borrow::Cow::Owned(normalize_line_endings(text))
    } else {
        std::borrow::Cow::Borrowed(text)
    }
}

/// Parse a `ladl` artifact text and verify it against its seal,
/// tolerating CRLF line endings in the vendored file.
fn verify_artifact(text: &str) -> Result<PargArtifact, LmlError> {
    PargArtifact::from_json(&normalized_artifact_text(text)).map_err(LmlError::from)
}

/// The checksum-verified artifact, loaded once per process.
fn lml_artifact() -> &'static PargArtifact {
    static ARTIFACT: OnceLock<PargArtifact> = OnceLock::new();
    ARTIFACT.get_or_init(|| {
        verify_artifact(LML_ARTIFACT)
            .expect("the vendored lml artifact must verify against its seal")
    })
}

/// Strip one level of quoting and the escape backslashes: the raw span
/// text `"a \"b\""` yields `a "b"`.
fn unquote(raw: &str) -> String {
    let inner = raw
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or(raw);
    let mut out = String::with_capacity(inner.len());
    let mut escaped = false;
    for ch in inner.chars() {
        if escaped {
            out.push(ch);
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    out
}

fn span_value<'a>(node: &'a Value, key: &str) -> Result<&'a str, LmlError> {
    node.get(key)
        .and_then(|span| span.get("value"))
        .and_then(Value::as_str)
        .ok_or_else(|| LmlError::parse(format!("LML parse tree: missing span {key:?}")))
}

/// The items of a repetition site (`block`, `array`, the instance
/// spine). The parslet shape law flattens a single iteration to the
/// bare node, an empty repetition to null — normalize to a list.
fn items(node: Option<&Value>) -> Vec<&Value> {
    match node {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(Value::Object(_)) => vec![node.expect("object arm")],
        _ => Vec::new(),
    }
}

/// Map a parsanol `lml` value node to the property value the engine
/// consumes (the YAML property conventions).
fn map_value(node: &Value) -> Result<Value, LmlError> {
    if node.get("string").is_some() {
        return Ok(Value::String(unquote(span_value(node, "string")?)));
    }
    if node.get("integer").is_some() {
        let raw = span_value(node, "integer")?;
        let parsed: i64 = raw
            .parse()
            .map_err(|_| LmlError::parse(format!("LML integer {raw:?} is out of range")))?;
        return Ok(json!(parsed));
    }
    if node.get("symbol").is_some() {
        // A bare identifier is a reference: `{ref: Name}`.
        return Ok(json!({ "ref": span_value(node, "symbol")? }));
    }
    if let Some(reference) = node.get("ref") {
        return Ok(json!({
            "ref": span_value(reference, "symbol")?,
        }));
    }
    if let Some(prose) = node.get("prose") {
        // Free text inside braces. The `ladl` artifact captures the body as
        // `definition_text` inside the `prose` node; the older `lml` seal
        // carried the braced span in `prose` itself — accept both.
        let raw = if prose.get("value").is_some() {
            span_value(node, "prose")?
        } else {
            prose
                .get("definition_text")
                .and_then(|text| text.get("value"))
                .and_then(Value::as_str)
                .unwrap_or_default()
        };
        let trimmed = raw.trim_start_matches(['{', ' ', '\n', '\r', '\t']);
        let trimmed = trimmed.trim_end_matches(|ch: char| ch == '}' || ch.is_whitespace());
        return Ok(Value::String(trimmed.to_string()));
    }
    if node.get("array").is_some() {
        let mut out = Vec::new();
        for item in items(node.get("array")) {
            if item.get("comment_line").is_some() {
                continue;
            }
            out.push(map_value(item)?);
        }
        return Ok(Value::Array(out));
    }
    if node.get("block").is_some() {
        // Inline block: a nested attribute object.
        let mut out = Map::new();
        for entry in items(node.get("block")) {
            let Some(attr) = entry.get("attr") else {
                continue;
            };
            let key = span_value(attr, "key")?;
            out.insert(key.to_string(), map_value(attr)?);
        }
        return Ok(Value::Object(out));
    }
    Err(LmlError::parse("unreachable LML value kind"))
}

/// A bare span node holding only whitespace — the parse tree of a
/// document of blank lines, which carries no instance.
fn is_blank_span(node: &Value) -> bool {
    node.get("offset").is_some()
        && node
            .get("value")
            .and_then(Value::as_str)
            .is_some_and(|value| value.trim().is_empty())
}

/// One LML source's top-level statements (kaleidl/kaleidl-rs#87): its
/// `import "path"` directives in file order, and the instances it
/// declares — each flagged whether an `override` keyword preceded it.
struct LmlModule {
    imports: Vec<String>,
    instances: Vec<LmlInstance>,
}

struct LmlInstance {
    instance: Instance,
    override_: bool,
}

/// Map a parsanol `lml` parse tree to the module it declares (no
/// validation, no import resolution — [`profile_from_lml_tree`] and the
/// file loaders do that).
fn lml_module_from_tree(tree: &Value) -> Result<LmlModule, LmlError> {
    let mut imports: Vec<String> = Vec::new();
    let mut instances: Vec<LmlInstance> = Vec::new();
    for node in items(Some(tree)) {
        if let Some(import) = node.get("import") {
            let path = unquote(span_value(import, "string")?);
            if path.is_empty() {
                return Err(LmlError::parse("LML import: the path is empty"));
            }
            imports.push(path);
            continue;
        }
        let Some(inst) = node.get("instance") else {
            // Comments are captured by the `ladl` artifact wherever `sp`
            // appears; skip them at the instance spine. A document of
            // blank lines parses to a bare whitespace span — nothing to
            // map either, and the empty profile, as the reference reads
            // it (kaleidl/kaleidl-testsuite#96's LML fuzz target).
            if node.get("comment_line").is_some() || is_blank_span(node) {
                continue;
            }
            return Err(LmlError::parse("LML parse tree: expected an instance node"));
        };
        // The quoted-name header form (Type "Name") captures the name
        // with its quotes; normalize to the bare identifier.
        let raw_name = inst
            .get("name")
            .and_then(|span| span.get("value"))
            .and_then(Value::as_str)
            .unwrap_or_default();
        let name = if raw_name.starts_with('"') {
            unquote(raw_name)
        } else {
            raw_name.to_string()
        };
        let mut isa_type: Option<String> = None;
        let mut properties = Map::new();
        for entry in items(inst.get("block")) {
            if let Some(isa) = entry.get("isa") {
                isa_type = Some(span_value(isa, "type")?.to_string());
                continue;
            }
            let Some(attr) = entry.get("attr") else {
                continue;
            };
            let key = span_value(attr, "key")?;
            properties.insert(key.to_string(), map_value(attr)?);
        }
        let instance_type = match span_value(inst, "type") {
            Ok(instance_type) => instance_type.to_string(),
            Err(_) => isa_type.unwrap_or_default(),
        };
        if name.is_empty() || instance_type.is_empty() {
            return Err(LmlError::parse(
                "LML parse tree: instance needs name and type",
            ));
        }
        instances.push(LmlInstance {
            override_: inst.get("override").is_some(),
            instance: Instance {
                name,
                instance_type,
                properties: Value::Object(properties),
            },
        });
    }
    Ok(LmlModule { imports, instances })
}

/// Map a parsanol `lml` parse tree to the Profile the engine consumes.
/// The tree is one LML source without a base path: an `import` in it is
/// an error (only the module loaders resolve imports — use
/// [`load_lml_file`], [`load_lml_with_base`] or
/// [`load_lml_with_imports`]).
pub fn profile_from_lml_tree(tree: &Value) -> Result<Profile, LmlError> {
    let module = lml_module_from_tree(tree)?;
    if let Some(import) = module.imports.first() {
        return Err(LmlError::parse(format!(
            "LML import {import:?} requires a base path: load the profile from a file \
             (load_lml_file), pass its directory (load_lml_with_base) or supply the \
             imported sources (load_lml_with_imports)"
        )));
    }
    if let Some(decl) = module.instances.iter().find(|decl| decl.override_) {
        return Err(LmlError::parse(format!(
            "override of instance {:?}: no imported base instance to replace",
            decl.instance.name
        )));
    }
    let instances: Vec<Instance> = module
        .instances
        .into_iter()
        .map(|decl| decl.instance)
        .collect();
    validate_lml_instances(&instances)?;
    Ok(Profile { instances })
}

/// MN 112 "Validation" over the LML realization's instances: unique
/// names, known model types, well-formed references, and references
/// that resolve to a declared instance or a built-in sequence.
fn validate_lml_instances(instances: &[Instance]) -> Result<(), LmlError> {
    crate::validate_instance_list(instances).map_err(|err| match err {
        crate::Error::Resolution(error) => LmlError::resolution(error.0.to_string()),
        other => LmlError::parse(other.to_string()),
    })
}

/// Normalize profile-source line endings once at the input: CRLF
/// (Windows) and lone CR (classic Mac) both become LF, so a CRLF
/// profile parses identically to its LF twin and no `\r` survives
/// into any mapped value. The sealed artifact bytes are untouched —
/// normalization applies to profile text, not the grammar.
fn normalize_line_endings(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            out.push('\n');
        } else {
            out.push(ch);
        }
    }
    out
}

/// The lexical-token captures the parsanol/grammars `ladl` artifact adds
/// around keywords and punctuation (the registry's grammar marks every
/// lexical token for appearance bindings). They carry no data for the
/// instance model; [`decapture`] strips them so the mapper sees the tree
/// shape the earlier seal carried.
const CAPTURE_TOKENS: [&str; 21] = [
    "keyword_instance",
    "keyword_isa",
    "keyword_definition",
    "keyword_ref",
    "keyword_import",
    "lt_header",
    "equals_attr",
    "semicolon_isa",
    "colon_ref",
    "lparen_ref",
    "rparen_ref",
    "lbrace_attr_block",
    "rbrace_attr_block",
    "lbrace_inline_block",
    "rbrace_inline_block",
    "lbrace_prose_block",
    "rbrace_prose_block",
    "lbracket_array",
    "rbracket_array",
    "comma_array",
    "comma_array_trailing",
];

fn is_capture_token(key: &str) -> bool {
    CAPTURE_TOKENS.contains(&key)
}

/// Strip the registry artifact's lexical-token captures from a parse
/// tree (kaleidl/kaleidl-rs#87): capture-only nodes (punctuation and
/// keywords) are dropped, and the `definition` shorthand's key capture
/// (`key: { keyword_definition: span }`) unwraps to the span.
fn decapture(node: &Value) -> Value {
    match node {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .filter_map(|item| {
                    let cleaned = decapture(item);
                    match &cleaned {
                        Value::Object(map) if map.is_empty() => None,
                        _ => Some(cleaned),
                    }
                })
                .collect(),
        ),
        Value::Object(map) => {
            let mut out = Map::new();
            for (key, value) in map {
                if is_capture_token(key) {
                    continue;
                }
                if key == "key" {
                    if let Some(inner) = value.get("keyword_definition") {
                        out.insert(key.clone(), inner.clone());
                        continue;
                    }
                }
                out.insert(key.clone(), decapture(value));
            }
            Value::Object(out)
        }
        other => other.clone(),
    }
}

/// Parse LML source to the parse-tree shape the mapper consumes.
fn parse_lml_shape(source: &str) -> Result<Value, LmlError> {
    let tree = lml_artifact().parse_shape("main", &normalize_line_endings(source))?;
    Ok(decapture(&tree))
}

/// Parse LML source (the textual MN 112 realization) into a Profile.
pub fn load_lml(source: &str) -> Result<Profile, LmlError> {
    let tree = parse_lml_shape(source)?;
    profile_from_lml_tree(&tree)
}

/// One module resolved for composition: the identity used for cycle and
/// diamond bookkeeping, the display path its origins and errors name,
/// and the LML source text.
struct LmlModuleSource {
    identity: String,
    display: String,
    source: String,
}

/// Resolves a module's `import "path"` directives to their sources — the
/// filesystem for [`load_lml_file_with_imports`] (kaleidl/kaleidl-rs#87),
/// the caller's in-memory file map for [`load_lml_with_imports`]
/// (kaleidl/kaleidl-rs#154).
trait LmlImportResolver {
    /// Resolves `import` as declared in the module `from` (its identity).
    fn resolve(&mut self, from: &str, import: &str) -> Result<LmlModuleSource, LmlError>;
}

/// The loader state while an LML profile's imports compose
/// (kaleidl/kaleidl-rs#87): the instance list so far, each entry's
/// declaring module, the modules already merged (diamond imports load
/// once) and the stack being loaded (cycle detection).
struct LmlLoader {
    instances: Vec<Instance>,
    origins: Vec<String>,
    index: HashMap<String, usize>,
    composed: Vec<String>,
    loaded: HashSet<String>,
    stack: Vec<(String, String)>,
}

impl LmlLoader {
    fn new() -> Self {
        LmlLoader {
            instances: Vec::new(),
            origins: Vec::new(),
            index: HashMap::new(),
            composed: Vec::new(),
            loaded: HashSet::new(),
            stack: Vec::new(),
        }
    }

    /// Loads the module `identity` (displayed as `display`): depth-first
    /// through its imports in file order, then merged after them. A
    /// module already being loaded is a cycle; one already composed (a
    /// diamond) loads once.
    fn load(
        &mut self,
        identity: &str,
        display: &str,
        source: &str,
        resolver: &mut dyn LmlImportResolver,
    ) -> Result<(), LmlError> {
        if self.stack.iter().any(|(id, _)| id == identity) {
            let mut chain: Vec<String> = self
                .stack
                .iter()
                .map(|(_, module_display)| module_display.clone())
                .collect();
            chain.push(display.to_string());
            return Err(LmlError::parse(format!(
                "LML import cycle: {}",
                chain.join(" -> ")
            )));
        }
        if self.loaded.contains(identity) {
            return Ok(());
        }
        let tree = parse_lml_shape(source)?;
        let module = lml_module_from_tree(&tree)?;
        self.stack.push((identity.to_string(), display.to_string()));
        for import in &module.imports {
            let child = resolver.resolve(identity, import)?;
            self.load(&child.identity, &child.display, &child.source, resolver)?;
        }
        self.stack.pop();
        self.merge(&module, display)?;
        self.loaded.insert(identity.to_string());
        self.composed.push(display.to_string());
        Ok(())
    }

    /// Merges a module's own instances into the composition: an
    /// `override` replaces the same-named instance at its position (the
    /// instance type must not change); a duplicate name without
    /// `override` is an error naming both modules.
    fn merge(&mut self, module: &LmlModule, origin: &str) -> Result<(), LmlError> {
        for decl in &module.instances {
            let name = decl.instance.name.as_str();
            if decl.override_ {
                match self.index.get(name) {
                    Some(&i) => {
                        if self.instances[i].instance_type != decl.instance.instance_type {
                            return Err(LmlError::parse(format!(
                                "override of instance {name:?} changes its type from {:?} to {:?} ({origin})",
                                self.instances[i].instance_type, decl.instance.instance_type
                            )));
                        }
                        self.instances[i] = decl.instance.clone();
                    }
                    None => {
                        return Err(LmlError::parse(format!(
                            "override of instance {name:?}: no instance of that name is declared ({origin})"
                        )));
                    }
                }
            } else if let Some(&i) = self.index.get(name) {
                return Err(LmlError::parse(format!(
                    "duplicate instance name in profile: {name} (declared in {} and {origin})",
                    self.origins[i]
                )));
            } else {
                self.index.insert(name.to_string(), self.instances.len());
                self.instances.push(decl.instance.clone());
                self.origins.push(origin.to_string());
            }
        }
        Ok(())
    }
}

/// The filesystem resolver: each import resolves relative to the
/// importing file's directory.
struct FileImportResolver;

impl LmlImportResolver for FileImportResolver {
    fn resolve(&mut self, from: &str, import: &str) -> Result<LmlModuleSource, LmlError> {
        let directory = Path::new(from).parent().unwrap_or_else(|| Path::new(""));
        let path = directory.join(import);
        let canonical = std::fs::canonicalize(&path)
            .map_err(|err| LmlError::parse(format!("cannot read {}: {err}", path.display())))?;
        let display = canonical.display().to_string();
        let source = std::fs::read_to_string(&canonical).map_err(|err| {
            LmlError::parse(format!("cannot read {}: {err}", canonical.display()))
        })?;
        Ok(LmlModuleSource {
            identity: display.clone(),
            display,
            source,
        })
    }
}

/// Loads one filesystem module into the composition.
fn load_file_into(
    loader: &mut LmlLoader,
    resolver: &mut FileImportResolver,
    path: &Path,
) -> Result<(), LmlError> {
    let canonical = std::fs::canonicalize(path)
        .map_err(|err| LmlError::parse(format!("cannot read {}: {err}", path.display())))?;
    let display = canonical.display().to_string();
    let source = std::fs::read_to_string(&canonical)
        .map_err(|err| LmlError::parse(format!("cannot read {}: {err}", canonical.display())))?;
    loader.load(&display, &display, &source, resolver)
}

/// Parse an LML profile file into a Profile. Its `import "path"`
/// directives resolve relative to the file's directory
/// (kaleidl/kaleidl-rs#87): imported instances come first in import
/// order, an `override` replaces the same-named instance at its
/// position, and the file's own instances follow in file order.
pub fn load_lml_file(path: &str) -> Result<Profile, LmlError> {
    load_lml_file_with_imports(path).map(|(profile, _)| profile)
}

/// [`load_lml_file`] and the files it composed, in composition order
/// (imported files before the importing file; the root file last).
pub fn load_lml_file_with_imports(path: &str) -> Result<(Profile, Vec<String>), LmlError> {
    let mut loader = LmlLoader::new();
    let mut resolver = FileImportResolver;
    load_file_into(&mut loader, &mut resolver, Path::new(path))?;
    validate_lml_instances(&loader.instances)?;
    Ok((
        Profile {
            instances: loader.instances,
        },
        loader.composed,
    ))
}

/// Parse LML source with a base directory its `import` paths resolve
/// from — the string API's form of [`load_lml_file`]
/// (kaleidl/kaleidl-rs#87).
pub fn load_lml_with_base(source: &str, base_path: &str) -> Result<Profile, LmlError> {
    let tree = parse_lml_shape(source)?;
    let module = lml_module_from_tree(&tree)?;
    let mut loader = LmlLoader::new();
    let mut resolver = FileImportResolver;
    let base = Path::new(base_path);
    for import in &module.imports {
        load_file_into(&mut loader, &mut resolver, &base.join(import))?;
    }
    loader.merge(&module, "<source>")?;
    validate_lml_instances(&loader.instances)?;
    Ok(Profile {
        instances: loader.instances,
    })
}

/// A normalized virtual base directory for the in-memory module loader
/// (kaleidl/kaleidl-rs#154): the `base_path` the caller supplied, with
/// `.` and `..` components collapsed lexically.
struct BasePath {
    absolute: bool,
    components: Vec<String>,
}

impl BasePath {
    fn parse(base_path: &str) -> Result<Self, LmlError> {
        let trimmed = base_path.trim();
        let absolute = trimmed.starts_with('/');
        let mut components: Vec<String> = Vec::new();
        for part in trimmed.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    if components.pop().is_none() {
                        return Err(LmlError::parse(format!(
                            "LML import base path {base_path:?} escapes the virtual root"
                        )));
                    }
                }
                other => components.push(other.to_string()),
            }
        }
        Ok(BasePath {
            absolute,
            components,
        })
    }

    /// The base directory as displayed in errors: `.` for the entry
    /// file's own directory, `/` for the root, the normalized path
    /// otherwise.
    fn display(&self) -> String {
        if self.components.is_empty() {
            if self.absolute {
                "/".to_string()
            } else {
                ".".to_string()
            }
        } else {
            format!(
                "{}{}",
                if self.absolute { "/" } else { "" },
                self.components.join("/")
            )
        }
    }

    /// The virtual path of a relative path under this base.
    fn virtual_display(&self, relative: &str) -> String {
        if self.components.is_empty() {
            format!("{}{relative}", if self.absolute { "/" } else { "" })
        } else {
            format!("{}/{relative}", self.display())
        }
    }

    /// The path relative to the base for the normalized virtual path
    /// `target`, or None when `target` lies outside the base directory.
    fn within(&self, target: &[String]) -> Option<String> {
        if target.len() < self.components.len()
            || target.iter().zip(&self.components).any(|(a, b)| a != b)
        {
            return None;
        }
        Some(target[self.components.len()..].join("/"))
    }
}

/// Lexically normalize a relative POSIX path: collapse `.` and `..`
/// components. Returns None for an absolute path or one climbing above
/// its root.
fn normalize_relative(path: &str) -> Option<Vec<String>> {
    if path.starts_with('/') {
        return None;
    }
    let mut components: Vec<String> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                components.pop()?;
            }
            other => components.push(other.to_string()),
        }
    }
    Some(components)
}

/// The in-memory module resolver: the caller's file map keyed by the
/// normalized path relative to the base directory, each entry carrying
/// its virtual display path and source text.
struct MemoryImportResolver {
    base: BasePath,
    files: HashMap<String, (String, String)>,
}

impl MemoryImportResolver {
    /// Builds the lookup from the caller's file map: every key must be a
    /// relative POSIX path inside the base directory. A key is taken
    /// relative to `base_path`, or — when it already carries the
    /// `base_path` prefix — as a virtual path in the same namespace;
    /// both spellings name the same file.
    fn new(base: BasePath, files: &HashMap<String, String>) -> Result<Self, LmlError> {
        let mut entries: HashMap<String, (String, String)> = HashMap::new();
        for (path, source) in files {
            if path.starts_with('/') {
                return Err(LmlError::parse(format!(
                    "import map path {path:?}: absolute paths are not allowed"
                )));
            }
            let Some(components) = normalize_relative(path) else {
                return Err(LmlError::parse(format!(
                    "import map path {path:?} escapes the base directory {:?}",
                    base.display()
                )));
            };
            let relative_components: Vec<String> =
                if !base.components.is_empty() && components.starts_with(&base.components) {
                    components[base.components.len()..].to_vec()
                } else {
                    components
                };
            if relative_components.is_empty() {
                return Err(LmlError::parse(format!(
                    "import map path {path:?} names the base directory itself"
                )));
            }
            let relative = relative_components.join("/");
            let display = base.virtual_display(&relative);
            if entries
                .insert(relative.clone(), (display, source.clone()))
                .is_some()
            {
                return Err(LmlError::parse(format!(
                    "import map path {path:?} duplicates the entry {relative:?}"
                )));
            }
        }
        Ok(MemoryImportResolver {
            base,
            files: entries,
        })
    }

    /// The module display path named in a resolve error: the importing
    /// module's virtual path, or `<source>` for the entry source.
    fn importer_display(&self, from: &str) -> String {
        if from.is_empty() {
            "<source>".to_string()
        } else {
            self.base.virtual_display(from)
        }
    }
}

impl LmlImportResolver for MemoryImportResolver {
    fn resolve(&mut self, from: &str, import: &str) -> Result<LmlModuleSource, LmlError> {
        if import.starts_with('/') {
            return Err(LmlError::parse(format!(
                "LML import {import:?}: absolute import paths are not allowed"
            )));
        }
        // The virtual path of the imported module: the importing module's
        // directory (the base directory for the entry source) followed by
        // the import's components, normalized lexically.
        let mut target = self.base.components.clone();
        if !from.is_empty() {
            let mut directory: Vec<&str> = from.split('/').collect();
            directory.pop();
            target.extend(directory.into_iter().map(str::to_string));
        }
        let escapes = || {
            LmlError::parse(format!(
                "LML import {import:?} from {}: path escapes the base directory {:?}",
                self.importer_display(from),
                self.base.display()
            ))
        };
        for part in import.split('/') {
            match part {
                "" | "." => {}
                ".." => {
                    if target.pop().is_none() {
                        return Err(escapes());
                    }
                }
                other => target.push(other.to_string()),
            }
        }
        let Some(key) = self.base.within(&target) else {
            return Err(escapes());
        };
        match self.files.get(&key) {
            Some((display, source)) => Ok(LmlModuleSource {
                identity: key,
                display: display.clone(),
                source: source.clone(),
            }),
            None => Err(LmlError::parse(format!(
                "LML import {import:?}: no such file {:?} in the import map",
                self.base.virtual_display(&key)
            ))),
        }
    }
}

/// Parse LML source whose `import "path"` directives resolve against a
/// caller-supplied in-memory file map (kaleidl/kaleidl-rs#154) — the
/// virtual-filesystem form of [`load_lml_with_base`] and
/// [`load_lml_file_with_imports`].
///
/// `files` maps POSIX-style paths relative to `base_path` to LML source
/// text (e.g. `{"base.lml": "…", "sub/x.lml": "…"}`); `base_path` is
/// the virtual directory of the entry `source` — `"."` when the keys
/// are relative to the entry file's directory. Imports resolve relative
/// to the importing file's directory, depth-first in file order,
/// normalized lexically; a diamond loads once, a cycle is an error, and
/// an `override` replaces the same-named instance in place (the
/// instance type must not change). A missing path, an absolute path or
/// a path escaping `base_path` is an error.
pub fn load_lml_with_imports(
    source: &str,
    base_path: &str,
    files: &HashMap<String, String>,
) -> Result<Profile, LmlError> {
    let base = BasePath::parse(base_path)?;
    let mut resolver = MemoryImportResolver::new(base, files)?;
    let mut loader = LmlLoader::new();
    loader.load("", "<source>", source, &mut resolver)?;
    validate_lml_instances(&loader.instances)?;
    Ok(Profile {
        instances: loader.instances,
    })
}

/// Quote a string value: escape backslashes, quotes and the control
/// whitespace the LML lexer understands.
fn quote(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// A `{ref: Name}` mapping — the reference convention the mapper and
/// the YAML loader produce — or None.
fn ref_name(map: &Map<String, Value>) -> Option<&str> {
    if map.len() == 1 {
        if let Some(Value::String(name)) = map.get("ref") {
            return Some(name);
        }
    }
    None
}

/// Render one property value as LML.
fn format_lml_value(value: &Value) -> Result<String, Error> {
    Ok(match value {
        Value::String(text) => quote(text),
        Value::Number(number) => {
            if let Some(integer) = number.as_i64() {
                integer.to_string()
            } else if let Some(integer) = number.as_u64() {
                integer.to_string()
            } else {
                return Err(Error::Other(format!(
                    "cannot serialize non-integer number {number}"
                )));
            }
        }
        Value::Array(items) => {
            let mut rendered = Vec::with_capacity(items.len());
            for item in items {
                rendered.push(format_lml_value(item)?);
            }
            format!("[{}]", rendered.join(", "))
        }
        Value::Object(map) => {
            if let Some(name) = ref_name(map) {
                return Ok(format!("ref:({name})"));
            }
            let mut rendered = Vec::with_capacity(map.len());
            for (key, nested) in map {
                rendered.push(format!("{key} = {}", format_lml_value(nested)?));
            }
            format!("{{ {} }}", rendered.join(" "))
        }
        Value::Null => return Err(Error::Other("cannot serialize null attribute".to_string())),
        Value::Bool(_) => {
            return Err(Error::Other(
                "cannot serialize boolean attribute".to_string(),
            ))
        }
    })
}

/// Serialize one profile instance to the canonical LML form: an
/// `instance Name < Type { ... }` header, `ref:(Name)` references,
/// quoted strings, bare integers, bracketed arrays and braced inline
/// blocks; a multiline `definition` becomes a prose block. Mirrors
/// kaleidl-ts `writeInstance` and pure-Ruby `Kaleidl::Lml::Writer`.
pub fn write_instance(instance: &Instance) -> Result<String, Error> {
    let mut lines = vec![format!(
        "instance {} < {} {{",
        instance.name, instance.instance_type
    )];
    match &instance.properties {
        Value::Object(properties) => {
            for (key, value) in properties {
                if key == "definition" {
                    if let Some(text) = value.as_str() {
                        if text.contains('\n') {
                            lines.push(format!("  definition {{\n{text}\n  }}"));
                            continue;
                        }
                    }
                }
                lines.push(format!("  {key} = {}", format_lml_value(value)?));
            }
        }
        Value::Null => {}
        _ => {
            return Err(Error::Other(format!(
                "instance {} properties must be an object",
                instance.name
            )))
        }
    }
    lines.push("}".to_string());
    Ok(lines.join("\n"))
}

/// Serialize a loaded profile to the canonical LML document (the
/// inverse of [`load_lml`]). Mirrors kaleidl-ts `profileToLml` and the
/// pure-Ruby `Kaleidl::Profile#to_lml`.
pub fn profile_to_lml(profile: &Profile) -> Result<String, Error> {
    let mut rendered = Vec::with_capacity(profile.instances.len());
    for instance in &profile.instances {
        rendered.push(write_instance(instance)?);
    }
    Ok(format!("{}\n", rendered.join("\n\n")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn the_vendored_artifact_verifies_against_its_seal() {
        let artifact = verify_artifact(LML_ARTIFACT).expect("artifact must verify");
        assert_eq!(artifact.grammar_name(), Some("Ladl"));
        assert_eq!(artifact.shape(), Some("parsanol-tree/v2"));
        assert_eq!(artifact.checksum(), Some(LML_ARTIFACT_CHECKSUM));
        assert_eq!(artifact.entry_names(), vec!["main"]);
    }

    #[test]
    fn a_crlf_checkout_of_the_artifact_verifies_against_the_lf_seal() {
        // A Windows checkout with core.autocrlf=true rewrites the vendored
        // artifact to CRLF; verification normalizes it back to the LF
        // bytes the seal was baked over. Build the fixture from the LF
        // form so the test holds under either line-ending checkout.
        let lf = normalize_line_endings(LML_ARTIFACT);
        assert!(!lf.contains('\r'), "the LF form carries no CR");
        let crlf = lf.replace('\n', "\r\n");
        assert!(crlf.contains("\r\n"), "the fixture really is CRLF");
        let artifact =
            verify_artifact(&crlf).expect("a CRLF checkout must verify against the LF seal");
        assert_eq!(artifact.grammar_name(), Some("Ladl"));
        assert_eq!(artifact.checksum(), Some(LML_ARTIFACT_CHECKSUM));
    }

    #[test]
    fn a_minimal_profile_maps_to_the_engine_model() {
        let source = r#"
            LabelContext "Doc" {
              name = "document"
            }
            Labeller "ClauseLabeller" {
              id = "clause_labeller"
              sequence = ref:(DecimalNumericSequence)
              context = ref:(Doc)
              type = "clause"
              template = ref:(T)
              definition "one line"
              count = 3
            }
            LabelTemplate "T" {
              pattern = "%n"
            }
        "#;
        let profile = load_lml(source).expect("the minimal profile must load");
        assert_eq!(profile.instances.len(), 3);
        let labeller = profile
            .instances
            .iter()
            .find(|i| i.name == "ClauseLabeller")
            .expect("labeller present");
        assert_eq!(labeller.instance_type, "Labeller");
        assert_eq!(labeller.ref_("sequence"), "DecimalNumericSequence");
        assert_eq!(labeller.ref_("context"), "Doc");
        assert_eq!(labeller.prop_str("type"), Some("clause"));
        assert_eq!(labeller.ref_("definition"), "one line");
        assert_eq!(labeller.properties.get("count"), Some(&json!(3)));
    }

    #[test]
    fn single_element_repetition_sites_normalize() {
        // A one-attribute block and a one-item explicit list both
        // flatten to the bare node in the shaped tree.
        let source = r#"LabelTemplate "T" {
          pattern = "%n"
        }
        Labeller "L" {
          template = [ref:(T)]
        }"#;
        let profile = load_lml(source).expect("the flattening profile must load");
        let template = profile
            .instances
            .iter()
            .find(|i| i.name == "T")
            .expect("template present");
        assert_eq!(template.prop_str("pattern"), Some("%n"));
        let labeller = profile
            .instances
            .iter()
            .find(|i| i.name == "L")
            .expect("labeller present");
        assert_eq!(labeller.refs("template"), vec!["T"]);
    }

    #[test]
    fn prose_blocks_trim_the_braces() {
        let source = r#"LabelStyle "S" {
          definition {
            first line
            * bullet
          }
        }"#;
        let profile = load_lml(source).expect("the prose profile must load");
        let style = &profile.instances[0];
        assert_eq!(
            style.properties.get("definition"),
            Some(&json!("first line\n            * bullet"))
        );
    }

    #[test]
    fn an_empty_document_yields_an_empty_profile() {
        let profile = load_lml("").expect("an empty document must load");
        assert!(profile.instances.is_empty());
    }

    #[test]
    fn isa_body_statements_map_to_the_same_instance_type_as_the_header_form() {
        let quoted = load_lml("instance \"Doc\" {\n  isa LabelContext;\n  name = \"document\"\n}")
            .expect("quoted isa form must load");
        assert_eq!(quoted.instances[0].instance_type, "LabelContext");
        assert_eq!(quoted.instances[0].name, "Doc");
        let bare = load_lml("instance Doc {\n  isa LabelContext\n  name = \"document\"\n}")
            .expect("bare isa form must load");
        assert_eq!(bare.instances[0].instance_type, "LabelContext");
        assert_eq!(bare.instances[0].name, "Doc");
        assert!(load_lml("instance \"Doc\" {\n  name = \"document\"\n}").is_err());
    }

    #[test]
    fn negative_integers_map_through_the_lml_loader() {
        let profile = load_lml(
            "instance S < NumericSequence {\n  definition = \"descending\"\n  increment = -1\n}",
        )
        .expect("the negative-increment profile must load");
        let seq = &profile.instances[0];
        assert_eq!(seq.properties.get("increment"), Some(&json!(-1)));
        let threshold = load_lml(
            "instance A < Labeller {\n  condition = {\n    type = \"element_count_gt\"\n    threshold = -2\n  }\n}",
        )
        .expect("the negative-threshold profile must load");
        assert_eq!(
            threshold.instances[0]
                .properties
                .get("condition")
                .and_then(|condition| condition.get("threshold")),
            Some(&json!(-2))
        );
    }

    #[test]
    fn the_definition_shorthand_is_limited_to_definition() {
        assert!(load_lml("instance A < LabelTemplate {\n  name \"x\"\n}").is_err());
        let profile = load_lml("instance A < LabelTemplate {\n  definition = \"ordinary\"\n}")
            .expect("definition = value must load");
        assert_eq!(
            profile.instances[0].properties.get("definition"),
            Some(&json!("ordinary"))
        );
    }

    #[test]
    fn integer_array_items_map_through_the_lml_loader() {
        let profile = load_lml("instance A < LabelStyle {\n  values = [1, -2]\n}")
            .expect("the integer-array profile must load");
        assert_eq!(
            profile.instances[0].properties.get("values"),
            Some(&json!([1, -2]))
        );
    }

    #[test]
    fn spaced_reference_tokens_map_through_the_lml_loader() {
        let profile = load_lml("instance A < Labeller {\n  x = ref : (DecimalNumericSequence)\n}")
            .expect("the spaced reference profile must load");
        assert_eq!(profile.instances[0].ref_("x"), "DecimalNumericSequence");
    }

    #[test]
    fn the_empty_profile_round_trips() {
        // The canonical LML of the empty profile is a single newline; a
        // document of blank lines reads back as the empty profile, as
        // the reference reads it (the LML fuzz target found the mapper
        // refusing the bare whitespace span).
        let empty = load_lml("").expect("the empty LML parses");
        assert!(empty.instances.is_empty());
        let rendered = profile_to_lml(&empty).expect("serializes");
        assert_eq!(rendered, "\n");
        assert!(load_lml(&rendered)
            .expect("reads back")
            .instances
            .is_empty());
        assert!(load_lml("  \n\n")
            .expect("blank lines parse")
            .instances
            .is_empty());
    }

    #[test]
    fn unquote_strips_escapes() {
        assert_eq!(unquote(r#""a \"b\"""#), "a \"b\"");
        assert_eq!(unquote("plain"), "plain");
    }

    fn scratch_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("kaleidl-lml-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("scratch dir creates");
        dir
    }

    const BASE_LML: &str = "LabelContext \"C\" {\n  name = \"c\"\n}\n\
        LabelTemplate \"T\" {\n  pattern = \"%n\"\n}\n\
        Labeller \"L\" {\n  id = \"l\"\n  type = \"clause\"\n  context = ref:(C)\n  \
        template = ref:(T)\n  sequence = ref:(DecimalNumericSequence)\n}\n";

    #[test]
    fn a_module_import_composes_and_an_override_replaces_in_place() {
        let dir = scratch_dir("import-override");
        std::fs::write(dir.join("base.lml"), BASE_LML).unwrap();
        std::fs::write(
            dir.join("child.lml"),
            "import \"base.lml\"\n\n\
             override Labeller \"L\" {\n  id = \"l2\"\n  type = \"clause\"\n  \
             context = ref:(C)\n  template = ref:(T)\n  \
             sequence = ref:(DecimalNumericSequence)\n}\n\n\
             LabelTemplate \"U\" {\n  pattern = \"U%n\"\n}\n",
        )
        .unwrap();
        let child = dir.join("child.lml");
        let (profile, composed) = load_lml_file_with_imports(child.to_str().unwrap()).unwrap();
        let names: Vec<&str> = profile.instances.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["C", "T", "L", "U"]);
        assert_eq!(profile.instances[2].prop_str("id"), Some("l2"));
        assert_eq!(composed.len(), 2);
        assert!(composed[0].ends_with("base.lml"));
        assert!(composed[1].ends_with("child.lml"));
        // The composed profile equals the flattened LML round trip.
        let flat = profile_to_lml(&profile).unwrap();
        assert_eq!(load_lml(&flat).unwrap(), profile);
    }

    #[test]
    fn an_import_without_a_base_path_is_an_error() {
        let err = load_lml("import \"base.lml\"\n").unwrap_err();
        assert!(err.message().contains("base path"), "{}", err.message());
        let err = load_lml("override LabelStyle \"S\" {\n  name = \"S\"\n}\n").unwrap_err();
        assert!(err.message().contains("no imported base instance"));
    }

    #[test]
    fn import_cycles_and_bad_overrides_are_errors() {
        let dir = scratch_dir("import-errors");
        std::fs::write(dir.join("a.lml"), "import \"b.lml\"\n").unwrap();
        std::fs::write(dir.join("b.lml"), "import \"a.lml\"\n").unwrap();
        let a = dir.join("a.lml");
        let err = load_lml_file(a.to_str().unwrap()).unwrap_err();
        assert!(err.message().contains("import cycle"), "{}", err.message());

        std::fs::write(dir.join("base.lml"), BASE_LML).unwrap();
        // Override of an unknown instance.
        let err = load_lml_with_base(
            "import \"base.lml\"\n\noverride LabelTemplate \"Nope\" {\n  pattern = \"%n\"\n}\n",
            dir.to_str().unwrap(),
        )
        .unwrap_err();
        assert!(
            err.message().contains("override of instance"),
            "{}",
            err.message()
        );
        // Override that changes the instance type.
        let err = load_lml_with_base(
            "import \"base.lml\"\n\noverride LabelStyle \"L\" {\n  name = \"S\"\n}\n",
            dir.to_str().unwrap(),
        )
        .unwrap_err();
        assert!(
            err.message().contains("changes its type"),
            "{}",
            err.message()
        );
        // A duplicate name across files is refused without `override`.
        let err = load_lml_with_base(
            "import \"base.lml\"\n\nLabelStyle \"L\" {\n  name = \"S\"\n}\n",
            dir.to_str().unwrap(),
        )
        .unwrap_err();
        assert!(
            err.message().contains("duplicate instance name"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn a_diamond_import_loads_once() {
        let dir = scratch_dir("import-diamond");
        std::fs::write(dir.join("base.lml"), BASE_LML).unwrap();
        std::fs::write(dir.join("b.lml"), "import \"base.lml\"\n").unwrap();
        std::fs::write(dir.join("c.lml"), "import \"base.lml\"\n").unwrap();
        let profile = load_lml_with_base(
            "import \"b.lml\"\nimport \"c.lml\"\n",
            dir.to_str().unwrap(),
        )
        .unwrap();
        let names: Vec<&str> = profile.instances.iter().map(|i| i.name.as_str()).collect();
        assert_eq!(names, vec!["C", "T", "L"]);
    }

    #[test]
    fn a_missing_import_names_the_path() {
        let dir = scratch_dir("import-missing");
        let err = load_lml_with_base("import \"absent.lml\"\n", dir.to_str().unwrap()).unwrap_err();
        assert!(err.message().contains("absent.lml"), "{}", err.message());
    }

    fn memory_files(entries: &[(&str, &str)]) -> HashMap<String, String> {
        entries
            .iter()
            .map(|(path, source)| (path.to_string(), source.to_string()))
            .collect()
    }

    fn instance_names(profile: &Profile) -> Vec<&str> {
        profile
            .instances
            .iter()
            .map(|instance| instance.name.as_str())
            .collect()
    }

    const OVERRIDE_CHILD_LML: &str = "import \"base.lml\"\n\n\
        override LabelTemplate \"T\" {\n  pattern = \"U%n\"\n}\n\n\
        LabelTemplate \"U\" {\n  pattern = \"U%n\"\n}\n";

    #[test]
    fn an_in_memory_import_composes_like_the_file_loader() {
        let files = memory_files(&[("base.lml", BASE_LML)]);
        let profile = load_lml_with_imports(OVERRIDE_CHILD_LML, ".", &files).unwrap();
        assert_eq!(instance_names(&profile), vec!["C", "T", "L", "U"]);
        assert_eq!(profile.instances[1].prop_str("pattern"), Some("U%n"));

        let dir = scratch_dir("memory-equivalence");
        std::fs::write(dir.join("base.lml"), BASE_LML).unwrap();
        std::fs::write(dir.join("child.lml"), OVERRIDE_CHILD_LML).unwrap();
        let from_files =
            load_lml_file_with_imports(dir.join("child.lml").to_str().unwrap()).unwrap();
        let from_base = load_lml_with_base(OVERRIDE_CHILD_LML, dir.to_str().unwrap()).unwrap();
        assert_eq!(profile, from_files.0);
        assert_eq!(profile, from_base);
        assert_eq!(from_files.1.len(), 2);
        // The composed profile equals the flattened LML round trip.
        let flat = profile_to_lml(&profile).unwrap();
        assert_eq!(load_lml(&flat).unwrap(), profile);
    }

    #[test]
    fn in_memory_imports_resolve_nested_directories() {
        let extra = "import \"../base.lml\"\n\nLabelTemplate \"X\" {\n  pattern = \"X%n\"\n}\n";
        let files = memory_files(&[("base.lml", BASE_LML), ("sub/extra.lml", extra)]);
        let entry = "import \"sub/extra.lml\"\n";
        let profile = load_lml_with_imports(entry, ".", &files).unwrap();
        assert_eq!(instance_names(&profile), vec!["C", "T", "L", "X"]);

        // The same map works with a non-"." base path, whether the keys
        // are relative to the base directory or carry its prefix.
        for keys in [
            memory_files(&[("base.lml", BASE_LML), ("sub/extra.lml", extra)]),
            memory_files(&[
                ("profiles/modules/base.lml", BASE_LML),
                ("profiles/modules/sub/extra.lml", extra),
            ]),
        ] {
            let rooted = load_lml_with_imports(entry, "profiles/modules", &keys).unwrap();
            assert_eq!(rooted, profile);
        }

        // A sibling directory import resolves inside the base directory.
        let sibling = "import \"leaf.lml\"\n";
        let files = memory_files(&[
            (
                "sub/leaf.lml",
                "LabelTemplate \"Leaf\" {\n  pattern = \"%n\"\n}\n",
            ),
            ("sub/child.lml", sibling),
        ]);
        let profile = load_lml_with_imports("import \"sub/child.lml\"\n", ".", &files).unwrap();
        assert_eq!(instance_names(&profile), vec!["Leaf"]);
    }

    #[test]
    fn an_in_memory_diamond_import_loads_once() {
        let files = memory_files(&[
            ("base.lml", BASE_LML),
            ("b.lml", "import \"base.lml\"\n"),
            ("c.lml", "import \"base.lml\"\n"),
        ]);
        let profile =
            load_lml_with_imports("import \"b.lml\"\nimport \"c.lml\"\n", ".", &files).unwrap();
        assert_eq!(instance_names(&profile), vec!["C", "T", "L"]);
    }

    #[test]
    fn in_memory_override_errors_mirror_the_file_loader() {
        let base = memory_files(&[("base.lml", BASE_LML)]);
        // Override of an unknown instance.
        let err = load_lml_with_imports(
            "import \"base.lml\"\n\noverride LabelTemplate \"Nope\" {\n  pattern = \"%n\"\n}\n",
            ".",
            &base,
        )
        .unwrap_err();
        assert!(
            err.message().contains("override of instance"),
            "{}",
            err.message()
        );
        // Override that changes the instance type.
        let err = load_lml_with_imports(
            "import \"base.lml\"\n\noverride LabelStyle \"L\" {\n  name = \"S\"\n}\n",
            ".",
            &base,
        )
        .unwrap_err();
        assert!(
            err.message().contains("changes its type"),
            "{}",
            err.message()
        );
        // A duplicate name across modules is refused without `override`.
        let err = load_lml_with_imports(
            "import \"base.lml\"\n\nLabelStyle \"L\" {\n  name = \"S\"\n}\n",
            ".",
            &base,
        )
        .unwrap_err();
        assert!(
            err.message().contains("duplicate instance name"),
            "{}",
            err.message()
        );
    }

    #[test]
    fn in_memory_modules_reject_cycles_missing_absolute_and_escaping_paths() {
        // A cycle names the chain.
        let cyclic = memory_files(&[
            ("a.lml", "import \"b.lml\"\n"),
            ("b.lml", "import \"a.lml\"\n"),
        ]);
        let err = load_lml_with_imports("import \"a.lml\"\n", ".", &cyclic).unwrap_err();
        assert!(err.message().contains("import cycle"), "{}", err.message());
        assert!(err.message().contains("a.lml"), "{}", err.message());

        // A missing file names the import and the resolved virtual path.
        let err =
            load_lml_with_imports("import \"absent.lml\"\n", ".", &HashMap::new()).unwrap_err();
        assert!(err.message().contains("absent.lml"), "{}", err.message());
        assert!(err.message().contains("import map"), "{}", err.message());

        // An absolute import is refused.
        let base = memory_files(&[("base.lml", BASE_LML)]);
        let err = load_lml_with_imports("import \"/base.lml\"\n", ".", &base).unwrap_err();
        assert!(err.message().contains("absolute"), "{}", err.message());

        // An import escaping the base directory is refused, from the entry
        // source and from an imported module.
        let err = load_lml_with_imports("import \"../base.lml\"\n", ".", &base).unwrap_err();
        assert!(
            err.message().contains("escapes the base directory"),
            "{}",
            err.message()
        );
        // `..` from a subdirectory returns to the base directory, which is
        // still inside it; one more step climbs out and is refused.
        let outside = "import \"../../base.lml\"\n";
        let nested = memory_files(&[("sub/x.lml", outside)]);
        let err = load_lml_with_imports("import \"sub/x.lml\"\n", ".", &nested).unwrap_err();
        assert!(
            err.message().contains("escapes the base directory"),
            "{}",
            err.message()
        );
        let err = load_lml_with_imports(
            "import \"sub/x.lml\"\n",
            "profiles/modules",
            &memory_files(&[("sub/x.lml", "import \"../../base.lml\"\n")]),
        )
        .unwrap_err();
        assert!(
            err.message().contains("escapes the base directory"),
            "{}",
            err.message()
        );

        // The map's own keys must be relative paths inside the base.
        let absolute_key = memory_files(&[("/base.lml", BASE_LML)]);
        assert!(load_lml_with_imports("", ".", &absolute_key).is_err());
        let escaping_key = memory_files(&[("../base.lml", BASE_LML)]);
        assert!(load_lml_with_imports("", ".", &escaping_key).is_err());
        let duplicated = memory_files(&[
            ("base.lml", BASE_LML),
            ("profiles/modules/base.lml", BASE_LML),
        ]);
        let err = load_lml_with_imports("", "profiles/modules", &duplicated).unwrap_err();
        assert!(err.message().contains("duplicates"), "{}", err.message());
        let err = load_lml_with_imports("", "../outside", &base).unwrap_err();
        assert!(err.message().contains("base path"), "{}", err.message());
    }

    #[test]
    fn the_in_memory_loader_matches_the_modules_vector() {
        let dir = format!("{}/vectors/profiles/modules", env!("CARGO_MANIFEST_DIR"));
        let base = std::fs::read_to_string(format!("{dir}/base.lml")).unwrap();
        let child = std::fs::read_to_string(format!("{dir}/child.lml")).unwrap();
        let flat = std::fs::read_to_string(format!("{dir}/child.flat.lml")).unwrap();
        let files = memory_files(&[("base.lml", &base), ("child.lml", &child)]);
        let profile = load_lml_with_imports(&child, ".", &files).unwrap();
        let from_file = load_lml_file(&format!("{dir}/child.lml")).unwrap();
        assert_eq!(profile, from_file);
        assert_eq!(profile, load_lml(&flat).unwrap());
    }
}
