//! kaleidl_ruby — the magnus Ruby extension for the kaleidl engine.
//!
//! A thin FFI shell over the [`kaleidl`] core crate: every behavior
//! (profile loading, tree walking, template rendering, sequence
//! evaluation) comes from the core — this crate only converts between
//! Ruby values and the core's data model, and raises the core's typed
//! errors as `RuntimeError`. It exposes the module
//! `Kaleidl::Native`:
//!
//! - `Kaleidl::Native.load_profile(path)` / `.load_yaml(source)` /
//!   `.load_lml(source)` → a Hash `{ "instances" => [ { "name" => ...,
//!   "type" => ..., "properties" => ... }, ... ] }` — the profile
//!   instance data the resolved style carries.
//! - `Kaleidl::Native::Engine.label(profile_hash, tree_hash,
//!   labels_hash = nil)` → a Hash mapping element id →
//!   `{ "value" =>, "reference" =>, "hierarchical" =>, "sequence_value" =>,
//!   "position" =>, "labeller_id" => }` (nilable fields → nil), where
//!   the tree is `{ "id" =>, "type" =>, "context" =>, "children" => [ ... ] }`.
//! - `Kaleidl::Native.sequence_value(sequence_name_or_spec, position,
//!   lookup_hash = nil)` → the rendered sequence value; a String names
//!   a sequence (resolved through `lookup_hash` — the profile-declared
//!   sequence specs — then the builtin MN 112 registry), a Hash is the
//!   spec itself (`{ "type" =>, "properties" => }`).
//! - `Kaleidl::Native.lookup_sequence(name)` → the builtin MN 112
//!   sequence spec Hash, or nil.
//! - `Kaleidl::Native.version` → the extension's version.

use magnus::{
    function, prelude::*, r_hash::ForEach, scan_args::scan_args,
    try_convert::TryConvert, Error, IntoValue, RArray, RHash, Ruby, Value,
};
use serde_json::Value as Json;
use std::collections::HashMap;

use kaleidl::{
    builtin_sequence, sequence_value as core_sequence_value, Element, Engine, Instance,
    Label, Profile,
};

/// The core's typed errors raise as Ruby `RuntimeError`.
fn engine_error(ruby: &Ruby, message: impl std::fmt::Display) -> Error {
    Error::new(ruby.exception_runtime_error(), format!("kaleidl: {message}"))
}

fn required_field(ruby: &Ruby, hash: RHash, key: &str, what: &str) -> Result<Value, Error> {
    hash.get(key).ok_or_else(|| {
        engine_error(ruby, format!("{what} requires the {key:?} field"))
    })
}

fn string_field(hash: RHash, key: &str) -> Result<String, Error> {
    match hash.get(key) {
        Some(value) if !value.is_nil() => String::try_convert(value),
        _ => Ok(String::new()),
    }
}

fn optional_string_field(hash: RHash, key: &str) -> Result<Option<String>, Error> {
    match hash.get(key) {
        Some(value) if !value.is_nil() => String::try_convert(value).map(Some),
        _ => Ok(None),
    }
}

// serde_json::Value → Ruby. Properties travel through this so profile
// instance data keeps its shape (nested hashes, arrays, numbers).
fn json_to_ruby(ruby: &Ruby, value: &Json) -> Result<Value, Error> {
    Ok(match value {
        Json::Null => ruby.qnil().into_value_with(ruby),
        Json::Bool(b) => b.into_value_with(ruby),
        Json::Number(number) => {
            if let Some(i) = number.as_i64() {
                i.into_value_with(ruby)
            } else if let Some(u) = number.as_u64() {
                (u.min(i64::MAX as u64) as i64).into_value_with(ruby)
            } else {
                number.as_f64().into_value_with(ruby)
            }
        }
        Json::String(s) => s.as_str().into_value_with(ruby),
        Json::Array(items) => {
            let array = ruby.ary_new();
            for item in items {
                array.push(json_to_ruby(ruby, item)?)?;
            }
            array.as_value()
        }
        Json::Object(map) => {
            let out = ruby.hash_new();
            for (key, item) in map {
                out.aset(key.as_str(), json_to_ruby(ruby, item)?)?;
            }
            out.as_value()
        }
    })
}

// Ruby → serde_json::Value, with exact type checks (Ruby truthiness
// would turn any non-nil value into `true`).
fn ruby_to_json(ruby: &Ruby, value: Value) -> Result<Json, Error> {
    if value.is_nil() {
        return Ok(Json::Null);
    }
    if value.is_kind_of(ruby.class_true_class()) {
        return Ok(Json::Bool(true));
    }
    if value.is_kind_of(ruby.class_false_class()) {
        return Ok(Json::Bool(false));
    }
    if value.is_kind_of(ruby.class_integer()) {
        let n: i64 = TryConvert::try_convert(value)?;
        return Ok(Json::Number(n.into()));
    }
    if value.is_kind_of(ruby.class_float()) {
        let f: f64 = TryConvert::try_convert(value)?;
        return serde_json::Number::from_f64(f)
            .map(Json::Number)
            .ok_or_else(|| engine_error(ruby, "float is not representable as JSON"));
    }
    if value.is_kind_of(ruby.class_string()) {
        return Ok(Json::String(String::try_convert(value)?));
    }
    if let Ok(array) = RArray::try_convert(value) {
        let mut items = Vec::with_capacity(array.len());
        for index in 0..array.len() {
            let item: Value = array.entry(index as isize)?;
            items.push(ruby_to_json(ruby, item)?);
        }
        return Ok(Json::Array(items));
    }
    if let Ok(hash) = RHash::try_convert(value) {
        return hash_to_json(ruby, hash);
    }
    Err(engine_error(
        ruby,
        "value is not representable as JSON profile data",
    ))
}

fn hash_to_json(ruby: &Ruby, hash: RHash) -> Result<Json, Error> {
    let mut map = serde_json::Map::new();
    hash.foreach(|key: Value, value: Value| -> Result<ForEach, Error> {
        let key: String = String::try_convert(key)?;
        map.insert(key, ruby_to_json(ruby, value)?);
        Ok(ForEach::Continue)
    })?;
    Ok(Json::Object(map))
}

fn profile_to_hash(ruby: &Ruby, profile: &Profile) -> Result<RHash, Error> {
    let instances = ruby.ary_new();
    for instance in &profile.instances {
        let entry = ruby.hash_new();
        entry.aset("name", instance.name.as_str())?;
        entry.aset("type", instance.instance_type.as_str())?;
        entry.aset("properties", json_to_ruby(ruby, &instance.properties)?)?;
        instances.push(entry)?;
    }
    let out = ruby.hash_new();
    out.aset("instances", instances)?;
    Ok(out)
}

fn instance_from_hash(ruby: &Ruby, hash: RHash, what: &str) -> Result<Instance, Error> {
    Ok(Instance {
        name: string_field(hash, "name")?,
        instance_type: required_field(ruby, hash, "type", what)
            .and_then(String::try_convert)?,
        properties: match hash.get("properties") {
            Some(value) if !value.is_nil() => ruby_to_json(ruby, value)?,
            _ => Json::Null,
        },
    })
}

fn profile_from_hash(ruby: &Ruby, hash: RHash) -> Result<Profile, Error> {
    let instances = required_field(ruby, hash, "instances", "profile hash")?;
    let array = RArray::try_convert(instances)
        .map_err(|_| engine_error(ruby, "profile hash \"instances\" must be an Array"))?;
    let mut list = Vec::new();
    for index in 0..array.len() {
        let value: Value = array.entry(index as isize)?;
        let entry =
            RHash::try_convert(value).map_err(|_| {
                engine_error(ruby, "profile instance entries must be Hashes")
            })?;
        list.push(instance_from_hash(ruby, entry, "profile instance")?);
    }
    Ok(Profile { instances: list })
}

fn element_from_hash(ruby: &Ruby, hash: RHash) -> Result<Element, Error> {
    let children = match hash.get("children") {
        Some(value) if !value.is_nil() => RArray::try_convert(value)
            .map_err(|_| engine_error(ruby, "element \"children\" must be an Array"))?,
        _ => return Ok(Element {
            id: string_field(hash, "id")?,
            etype: string_field(hash, "type")?,
            context: optional_string_field(hash, "context")?,
            definition: optional_string_field(hash, "definition")?,
            children: Vec::new(),
        }),
    };
    let mut parsed = Vec::with_capacity(children.len());
    for index in 0..children.len() {
        let value: Value = children.entry(index as isize)?;
        let child = RHash::try_convert(value)
            .map_err(|_| engine_error(ruby, "element children must be Hashes"))?;
        parsed.push(element_from_hash(ruby, child)?);
    }
    Ok(Element {
        id: string_field(hash, "id")?,
        etype: string_field(hash, "type")?,
        context: optional_string_field(hash, "context")?,
        definition: optional_string_field(hash, "definition")?,
        children: parsed,
    })
}

fn label_to_hash(ruby: &Ruby, label: &Label) -> Result<RHash, Error> {
    let out = ruby.hash_new();
    out.aset("value", label.value.as_str())?;
    out.aset("reference", label.reference.as_str())?;
    out.aset("hierarchical", label.hierarchical.as_deref())?;
    out.aset("sequence_value", label.sequence_value.as_deref())?;
    out.aset("position", label.position)?;
    out.aset("labeller_id", label.labeller_id.as_deref())?;
    Ok(out)
}

// A sequence spec JSON (`{ "type": ..., "properties": ... }` — as
// carried in the profile hash) back into the core's Instance model.
fn sequence_spec_to_instance(ruby: &Ruby, spec: &Json) -> Result<Instance, Error> {
    let object = spec.as_object().ok_or_else(|| {
        engine_error(ruby, "sequence spec must be a Hash")
    })?;
    let instance_type = object
        .get("type")
        .and_then(Json::as_str)
        .ok_or_else(|| engine_error(ruby, "sequence spec requires a \"type\""))?;
    Ok(Instance {
        name: object
            .get("name")
            .and_then(Json::as_str)
            .unwrap_or_default()
            .to_string(),
        instance_type: instance_type.to_string(),
        properties: object
            .get("properties")
            .cloned()
            .unwrap_or(Json::Null),
    })
}

// Resolve a sequence by name: the lookup map (the profile-declared
// sequence specs) first, then the builtin MN 112 registry.
fn resolve_sequence(
    ruby: &Ruby,
    name: &str,
    lookup: Option<&HashMap<String, Json>>,
) -> Result<Instance, Error> {
    if let Some(map) = lookup {
        if let Some(spec) = map.get(name) {
            return sequence_spec_to_instance(ruby, spec);
        }
    }
    builtin_sequence(name).ok_or_else(|| {
        engine_error(ruby, format!("undefined sequence: {name:?}"))
    })
}

// The lookup hash (sequence name → spec Hash) into the JSON map the
// base-sequence resolver consults.
fn lookup_map_from_ruby(
    ruby: &Ruby,
    lookup: Option<RHash>,
) -> Result<Option<HashMap<String, Json>>, Error> {
    match lookup {
        None => Ok(None),
        Some(hash) => {
            let mut map = HashMap::new();
            hash.foreach(|key: Value, value: Value| -> Result<ForEach, Error> {
                let key: String = String::try_convert(key)?;
                map.insert(key, ruby_to_json(ruby, value)?);
                Ok(ForEach::Continue)
            })?;
            Ok(Some(map))
        }
    }
}

pub fn load_profile(ruby: &Ruby, path: String) -> Result<RHash, Error> {
    let profile = kaleidl::load_profile(&path).map_err(|err| engine_error(ruby, err))?;
    profile_to_hash(ruby, &profile)
}

pub fn load_yaml(ruby: &Ruby, source: String) -> Result<RHash, Error> {
    let profile = kaleidl::load_yaml(&source).map_err(|err| engine_error(ruby, err))?;
    profile_to_hash(ruby, &profile)
}

pub fn load_lml(ruby: &Ruby, source: String) -> Result<RHash, Error> {
    let profile = kaleidl::load_lml(&source).map_err(|err| engine_error(ruby, err))?;
    profile_to_hash(ruby, &profile)
}

pub fn label(
    ruby: &Ruby,
    profile: RHash,
    tree: RHash,
    labels: Option<RHash>,
) -> Result<RHash, Error> {
    let profile = profile_from_hash(ruby, profile)?;
    let tree = element_from_hash(ruby, tree)?;
    let labels_map: HashMap<String, String> = match labels {
        None => HashMap::new(),
        Some(hash) => hash.to_hash_map().map_err(|err| engine_error(ruby, err))?,
    };
    let mut engine =
        Engine::new(profile, labels_map).map_err(|err| engine_error(ruby, err))?;
    engine
        .label(&tree)
        .map_err(|err| engine_error(ruby, err))?;
    let out = ruby.hash_new();
    for (id, label) in engine.result().labels_by_element_id() {
        out.aset(id.as_str(), label_to_hash(ruby, label)?)?;
    }
    Ok(out)
}

// `Engine.label(profile_hash, tree_hash, labels_hash = nil)` — Ruby
// arity with the optional labels dictionary.
fn label_scan_args(ruby: &Ruby, args: &[Value]) -> Result<RHash, Error> {
    let args =
        scan_args::<(RHash, RHash), (Option<RHash>,), (), (), (), ()>(args)?;
    let (profile, tree) = args.required;
    let (labels,) = args.optional;
    label(ruby, profile, tree, labels)
}

pub fn sequence_value(
    ruby: &Ruby,
    sequence: Value,
    position: usize,
    lookup: Option<RHash>,
) -> Result<String, Error> {
    let lookup_map = lookup_map_from_ruby(ruby, lookup)?;
    let instance = match String::try_convert(sequence) {
        Ok(name) => resolve_sequence(ruby, &name, lookup_map.as_ref())?,
        Err(_) => {
            let spec_hash = RHash::try_convert(sequence)
                .map_err(|_| {
                    engine_error(
                        ruby,
                        "sequence must be a name String or a spec Hash",
                    )
                })?;
            let spec = hash_to_json(ruby, spec_hash)?;
            sequence_spec_to_instance(ruby, &spec)?
        }
    };
    let lookup_fn = |name: &str| -> Option<Instance> {
        lookup_map
            .as_ref()
            .and_then(|map| map.get(name))
            .and_then(|spec| sequence_spec_to_instance(ruby, spec).ok())
            .or_else(|| builtin_sequence(name))
    };
    core_sequence_value(&instance, position, Some(&lookup_fn))
        .map_err(|err| engine_error(ruby, err))
}

pub fn lookup_sequence(ruby: &Ruby, name: String) -> Result<Option<RHash>, Error> {
    match builtin_sequence(&name) {
        None => Ok(None),
        Some(instance) => {
            let out = ruby.hash_new();
            out.aset("name", instance.name.as_str())?;
            out.aset("type", instance.instance_type.as_str())?;
            out.aset("properties", json_to_ruby(ruby, &instance.properties)?)?;
            Ok(Some(out))
        }
    }
}

pub fn version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

/// Registers the `Kaleidl::Native` module (called by Ruby when the
/// extension loads; the gem's `lib/kaleidl.rb` requires the built
/// cdylib).
#[magnus::init]
pub fn init(ruby: &Ruby) -> Result<(), Error> {
    let kaleidl_module = ruby.define_module("Kaleidl")?;
    let native = kaleidl_module.define_module("Native")?;

    native.define_module_function("load_profile", function!(load_profile, 1))?;
    native.define_module_function("load_yaml", function!(load_yaml, 1))?;
    native.define_module_function("load_lml", function!(load_lml, 1))?;
    native.define_module_function("sequence_value", function!(sequence_value, 3))?;
    native.define_module_function("lookup_sequence", function!(lookup_sequence, 1))?;
    native.define_module_function("version", function!(version, 0))?;

    let engine = native.define_module("Engine")?;
    engine.define_module_function("label", function!(label_scan_args, -1))?;

    Ok(())
}
