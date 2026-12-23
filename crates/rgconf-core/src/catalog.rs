// Copyright 2023--present rgconf developers

use crate::error::Error;
use crate::value::{parse_loose_number, ParamValue, ScalarKind};
use std::collections::{BTreeMap, HashMap};
use std::sync::OnceLock;

const SCHEMA_FILES: &[(&str, &str)] = &[
    ("common.capnp", include_str!("../schema/common.capnp")),
    (
        "convergence.capnp",
        include_str!("../schema/convergence.capnp"),
    ),
    ("optimizer.capnp", include_str!("../schema/optimizer.capnp")),
    ("refine.capnp", include_str!("../schema/refine.capnp")),
    ("band.capnp", include_str!("../schema/band.capnp")),
    ("minmode.capnp", include_str!("../schema/minmode.capnp")),
    ("surrogate.capnp", include_str!("../schema/surrogate.capnp")),
    ("potential.capnp", include_str!("../schema/potential.capnp")),
    ("dynamics.capnp", include_str!("../schema/dynamics.capnp")),
    ("rate.capnp", include_str!("../schema/rate.capnp")),
    (
        "provenance.capnp",
        include_str!("../schema/provenance.capnp"),
    ),
    ("eon.capnp", include_str!("../schema/eon.capnp")),
    ("rgconf.capnp", include_str!("../schema/rgconf.capnp")),
    ("gpridge.capnp", include_str!("../schema/gpridge.capnp")),
    (
        "descriptor.capnp",
        include_str!("../schema/descriptor.capnp"),
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mutability {
    MutableLive,
    BetweenStepsWithHook,
    RestartOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultKind {
    Literal,
    Profile,
    Derived,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bounds {
    pub min_inclusive: Option<f64>,
    pub min_exclusive: Option<f64>,
    pub max_inclusive: Option<f64>,
    pub max_exclusive: Option<f64>,
    pub require_finite: bool,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            min_inclusive: None,
            min_exclusive: None,
            max_inclusive: None,
            max_exclusive: None,
            require_finite: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    pub format: String,
    pub section: String,
    pub key: String,
    pub transform: String,
    pub deprecated: bool,
    pub deprecation_note: String,
}

#[derive(Debug, Clone)]
pub struct ParamSpec {
    pub key: String,
    pub kind: ScalarKind,
    pub default_value: ParamValue,
    /// An optional parameter (`OptFloat64` and its siblings) that is unset unless
    /// something sets it: `default_value` is the zero of its kind, not a value.
    pub unset_by_default: bool,
    pub unit: String,
    pub dimension: String,
    pub mutability: Mutability,
    pub bounds: Bounds,
    pub default_kind: DefaultKind,
    pub resolver_function: String,
    pub deprecated: bool,
    pub deprecation_reason: String,
    pub doc: String,
    pub cli_flags: Vec<String>,
    pub aliases: Vec<Alias>,
    pub source_line: u32,
    pub type_name: String,
}

#[derive(Debug, Clone)]
struct RawField {
    name: String,
    type_name: String,
    default_text: Option<String>,
    mutability: Option<String>,
    meta: BTreeMap<String, MetaValue>,
    doc: String,
    union_arm: bool,
    source_line: u32,
}

#[derive(Debug, Clone)]
enum MetaValue {
    Word(String),
    List(Vec<MetaValue>),
    Group(BTreeMap<String, MetaValue>),
}

#[derive(Debug, Clone)]
struct StructDef {
    fields: Vec<RawField>,
}

#[derive(Debug, Clone)]
struct SchemaModel {
    structs: HashMap<String, StructDef>,
    enums: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct Catalog {
    pub params: Vec<ParamSpec>,
    pub by_key: HashMap<String, usize>,
    /// `(format, section, key)` -> canonical keys.
    pub alias_index: HashMap<(String, String, String), Vec<String>>,
    /// Refine aliases, routed to the active job's handoff owner.
    pub refine_aliases: Vec<(Alias, String)>,
    pub cli_index: HashMap<String, Vec<String>>,
}

impl Catalog {
    pub fn get(&self, key: &str) -> Option<&ParamSpec> {
        self.by_key.get(key).map(|index| &self.params[*index])
    }

    pub fn env_name(canonical: &str) -> String {
        let chars: Vec<char> = canonical.chars().collect();
        let mut out = String::from("RGCONF_");
        for (index, symbol) in chars.iter().enumerate() {
            if *symbol == '.' {
                out.push('_');
                continue;
            }
            if symbol.is_uppercase() {
                let previous = index.checked_sub(1).and_then(|at| chars.get(at)).copied();
                if previous.is_some_and(|item| item.is_ascii_lowercase() || item.is_ascii_digit()) {
                    out.push('_');
                }
            }
            out.push(symbol.to_ascii_uppercase());
        }
        out
    }

    /// Export the entire schema-derived parameter catalog as JSON.
    pub fn to_json(&self) -> serde_json::Value {
        let params: Vec<serde_json::Value> = self
            .params
            .iter()
            .map(|spec| {
                let default_json = match &spec.default_value {
                    ParamValue::Unset => serde_json::Value::Null,
                    ParamValue::Bool(v) => serde_json::Value::from(*v),
                    ParamValue::Int(v) => serde_json::Value::from(*v),
                    ParamValue::Uint(v) => serde_json::Value::from(*v),
                    ParamValue::Float(v) => serde_json::Value::from(*v),
                    ParamValue::Text(v) => serde_json::Value::from(v.as_str()),
                    ParamValue::IntList(v) => serde_json::json!(v),
                    ParamValue::FloatList(v) => serde_json::json!(v),
                    ParamValue::TextList(v) => serde_json::json!(v),
                };
                let (kind_name, enum_values) = match &spec.kind {
                    ScalarKind::Bool => ("bool", None),
                    ScalarKind::Int => ("int", None),
                    ScalarKind::Uint => ("uint", None),
                    ScalarKind::Float => ("float", None),
                    ScalarKind::Text => ("text", None),
                    ScalarKind::Enum(names) => ("enum", Some(names.clone())),
                    ScalarKind::IntList => ("int_list", None),
                    ScalarKind::FloatList => ("float_list", None),
                    ScalarKind::TextList => ("text_list", None),
                };
                let mutability = match spec.mutability {
                    Mutability::MutableLive => "mutableLive",
                    Mutability::BetweenStepsWithHook => "betweenStepsWithHook",
                    Mutability::RestartOnly => "restartOnly",
                };
                let default_kind = match spec.default_kind {
                    DefaultKind::Literal => "literal",
                    DefaultKind::Profile => "profileDependent",
                    DefaultKind::Derived => "resolverDerived",
                };
                let aliases: Vec<serde_json::Value> = spec
                    .aliases
                    .iter()
                    .map(|a| {
                        serde_json::json!({
                            "format": a.format,
                            "section": a.section,
                            "key": a.key,
                            "transform": a.transform,
                            "deprecated": a.deprecated,
                            "deprecationNote": a.deprecation_note,
                        })
                    })
                    .collect();
                serde_json::json!({
                    "key": spec.key,
                    "kind": kind_name,
                    "typeName": spec.type_name,
                    "enumValues": enum_values,
                    "default": default_json,
                    "unsetByDefault": spec.unset_by_default,
                    "defaultKind": default_kind,
                    "resolverFunction": spec.resolver_function,
                    "unit": spec.unit,
                    "dimension": spec.dimension,
                    "mutability": mutability,
                    "bounds": {
                        "minInclusive": spec.bounds.min_inclusive,
                        "minExclusive": spec.bounds.min_exclusive,
                        "maxInclusive": spec.bounds.max_inclusive,
                        "maxExclusive": spec.bounds.max_exclusive,
                        "requireFinite": spec.bounds.require_finite,
                    },
                    "deprecated": spec.deprecated,
                    "deprecationReason": spec.deprecation_reason,
                    "doc": spec.doc,
                    "cliFlags": spec.cli_flags,
                    "envVar": Self::env_name(&spec.key),
                    "aliases": aliases,
                })
            })
            .collect();
        serde_json::json!({
            "schemaVersion": env!("CARGO_PKG_VERSION"),
            "paramCount": params.len(),
            "params": params,
        })
    }
}

pub fn catalog() -> Result<&'static Catalog, Error> {
    static CATALOG: OnceLock<Result<Catalog, String>> = OnceLock::new();
    match CATALOG.get_or_init(|| build_catalog().map_err(|err| err.to_string())) {
        Ok(catalog) => Ok(catalog),
        Err(err) => Err(Error::message(err.clone())),
    }
}

fn build_catalog() -> Result<Catalog, Error> {
    let mut model = SchemaModel {
        structs: HashMap::new(),
        enums: HashMap::new(),
    };
    for (name, text) in SCHEMA_FILES {
        parse_file(text, &mut model)
            .map_err(|err| Error::message(format!("schema {name} did not parse: {err}")))?;
    }
    let mut params = Vec::new();
    let mut stack = Vec::new();
    if !model.structs.contains_key("RgConf") {
        return Err(Error::message("schema is missing RgConf"));
    }
    walk(&model, "RgConf", "", &mut params, &mut stack)?;
    stack.clear();
    if model.structs.contains_key("GpridgeConfig") {
        walk(&model, "GpridgeConfig", "gpridge", &mut params, &mut stack)?;
    }
    stack.clear();
    if model.structs.contains_key("RgDescConfig") {
        walk(&model, "RgDescConfig", "", &mut params, &mut stack)?;
    }
    params.retain(|spec| {
        spec.key != "gpridge.canonical"
            && !spec.key.starts_with("gpridge.canonical.")
            && spec.key != "canonical"
            && !spec.key.starts_with("canonical.")
    });
    let mut by_key = HashMap::new();
    for (index, spec) in params.iter().enumerate() {
        by_key.insert(spec.key.clone(), index);
    }
    let (alias_index, refine_aliases) = index_aliases(&params);
    let mut cli_index: HashMap<String, Vec<String>> = HashMap::new();
    for spec in &params {
        for flag in &spec.cli_flags {
            let bucket = cli_index.entry(flag.clone()).or_default();
            if !bucket.iter().any(|key| key == &spec.key) {
                bucket.push(spec.key.clone());
            }
        }
    }
    Ok(Catalog {
        params,
        by_key,
        alias_index,
        refine_aliases,
        cli_index,
    })
}

type AliasIndex = HashMap<(String, String, String), Vec<String>>;
type RefineIndex = Vec<(Alias, String)>;

fn index_aliases(params: &[ParamSpec]) -> (AliasIndex, RefineIndex) {
    let mut grouped: BTreeMap<(String, String, String), Vec<(String, Alias)>> = BTreeMap::new();
    for spec in params {
        for alias in &spec.aliases {
            grouped
                .entry((
                    alias.format.clone(),
                    alias.section.clone(),
                    alias.key.clone(),
                ))
                .or_default()
                .push((spec.key.clone(), alias.clone()));
        }
    }
    let mut index = HashMap::new();
    let mut refine = Vec::new();
    for ((format, section, key), hits) in grouped {
        if section_owner(&section) == Some("refine") {
            for (path, alias) in hits {
                let suffix = if let Some((_, tail)) = path.rsplit_once(".handoff.") {
                    tail.to_string()
                } else if let Some(tail) = path.rsplit('.').next() {
                    tail.to_string()
                } else {
                    path.clone()
                };
                if refine.iter().any(|(have, have_suffix): &(Alias, String)| {
                    have.format == alias.format
                        && have.section == alias.section
                        && have.key == alias.key
                        && have.transform == alias.transform
                        && have_suffix == &suffix
                }) {
                    continue;
                }
                refine.push((alias, suffix));
            }
            continue;
        }
        let chosen = select_alias_targets(&section, &hits);
        if !chosen.is_empty() {
            index.insert((format, section, key), chosen);
        }
    }
    (index, refine)
}

fn select_alias_targets(section: &str, hits: &[(String, Alias)]) -> Vec<String> {
    if hits.len() == 1 {
        return vec![hits[0].0.clone()];
    }
    if let Some(owner) = section_owner(section) {
        let matched: Vec<String> = hits
            .iter()
            .filter(|(path, _)| path_matches_owner(path, owner))
            .map(|(path, _)| path.clone())
            .collect();
        if !matched.is_empty() {
            return matched;
        }
        if owner != "band" {
            return Vec::new();
        }
    }
    hits.iter()
        .filter(|(path, _)| path.starts_with("band."))
        .map(|(path, _)| path.clone())
        .collect()
}

fn section_owner(section: &str) -> Option<&'static str> {
    let head = match section.split('.').next() {
        Some(item) => item,
        None => section,
    };
    Some(match head {
        "Main" | "main" | "runtime" => "runtime",
        "Structure Comparison" => "structureComparison",
        "Potential" | "RgpotPot" | "PluginPotential" | "oracle" | "LennardJones" | "Morse"
        | "ZBLPot" | "D3Pot" | "D4Pot" | "XTBPot" | "MOPACPot" | "Metatomic" | "cpmd"
        | "potential" => "potential",
        "Optimizer" | "LBFGS" | "FIRE" | "CG" | "QuickMin" | "SD" | "Xtsci" | "optimizer" => {
            "optimizer"
        }
        "Nudged Elastic Band" | "NEB" | "band" => "band",
        "Saddle Search" | "Dimer" | "Lanczos" | "Davidson" | "ARTn" | "GPR Dimer"
        | "saddleSearch" => "saddleSearch",
        "Process Search" => "processSearch",
        "Dynamics" | "Thermostat" | "dynamics" => "dynamics",
        "Hessian" => "hessian",
        "Prefactor" => "prefactor",
        "Instanton" => "instanton",
        "Lineb" | "lineb" => "lineb",
        "gp" | "uncertainty" | "acquisition" | "trust" | "linalg" | "prune" => "surrogate",
        "descriptor" | "soap" => "descriptor",
        "pullback" => "pullback",
        "Debug" | "debug" => "debug",
        "output" => "output",
        "Serve" => "serve",
        "run" => "run",
        "Refine" | "refine" => "refine",
        "con" | "conIo" => "conIo",
        "Parallel Replica" => "parallelReplica",
        "Basin Hopping" => "basinHopping",
        "TAD" => "tad",
        "Replica Exchange" => "replicaExchange",
        "Hyperdynamics" => "hyperdynamics",
        "Paths"
        | "Communicator"
        | "DistributedReplica"
        | "Global Optimization"
        | "Monte Carlo"
        | "Structure Generation"
        | "Recycling"
        | "Job"
        | "BGP"
        | "BMD"
        | "FEHE"
        | "ASE"
        | "VASP"
        | "AMS"
        | "QSC"
        | "CatLearn"
        | "Tersoff"
        | "EDIP"
        | "SW"
        | "EAM"
        | "BOP"
        | "TBPot"
        | "Water"
        | "FeHe"
        | "CuH2"
        | "PyAMFF"
        | "Potential.Extra" => "eonLegacy",
        _ => return None,
    })
}

fn path_matches_owner(path: &str, owner: &str) -> bool {
    match owner {
        "run" => {
            path == "run"
                || path.starts_with("run.")
                || path.starts_with("band.")
                || path.starts_with("runtime.")
                || path.starts_with("conIo.")
                || path.starts_with("gpridge.run.")
        }
        "surrogate" => {
            path == "surrogate"
                || path.starts_with("surrogate.")
                || path.starts_with("surrogateGp.")
                || path.starts_with("uncertainty.")
                || path.starts_with("acquisition.")
                || path.starts_with("trust.")
                || path.starts_with("linearAlgebra.")
                || path.starts_with("runtime.")
                || path.starts_with("gpridge.")
        }
        "output" => {
            path == "output"
                || path.starts_with("output.")
                || path.starts_with("gpridge.output.")
                || path.starts_with("debug.")
        }
        "potential" => path.starts_with("potential.") || path.starts_with("eonLegacy."),
        other => path == other || path.starts_with(&format!("{other}.")),
    }
}

fn walk(
    model: &SchemaModel,
    struct_name: &str,
    prefix: &str,
    out: &mut Vec<ParamSpec>,
    stack: &mut Vec<String>,
) -> Result<(), Error> {
    if stack.iter().any(|seen| seen == struct_name) {
        return Ok(());
    }
    let def = match model.structs.get(struct_name) {
        Some(def) => def.clone(),
        None => return Ok(()),
    };
    stack.push(struct_name.to_string());
    let arms: Vec<&RawField> = def.fields.iter().filter(|field| field.union_arm).collect();
    if !arms.is_empty() {
        let key = join_key(prefix, "arm");
        let names: Vec<String> = arms.iter().map(|field| field.name.clone()).collect();
        let default = names.first().cloned().unwrap_or_default();
        push_spec(
            out,
            key,
            ScalarKind::Enum(names),
            Some(default),
            &RawField {
                name: "arm".into(),
                type_name: "Text".into(),
                default_text: None,
                mutability: Some("restartOnly".into()),
                meta: BTreeMap::new(),
                doc: "Active union arm.".into(),
                union_arm: false,
                source_line: 0,
            },
        );
    }
    for field in &def.fields {
        if field.name == "canonical" && matches!(struct_name, "GpridgeConfig" | "RgDescConfig") {
            continue;
        }
        if field.name == "hydratedArchive" || field.type_name.ends_with("HydratedRunArchive") {
            continue;
        }
        let key = join_key(prefix, &field.name);
        let type_name = unwrap_optional(&field.type_name);
        let local = local_name(type_name);
        if local.ends_with("Patch") || local == "ThirdPartyExtension" {
            continue;
        }
        if local == "CountLimit" || local == "FeatureCount" {
            let default = if local == "CountLimit" {
                "conditionDriven"
            } else {
                "disabled"
            };
            push_spec(out, key, ScalarKind::Text, Some(default.to_string()), field);
            continue;
        }
        if let Some(hit) = resolve_type(model, struct_name, type_name) {
            match hit {
                TypeHit::Enum(names) => {
                    let default = field
                        .default_text
                        .clone()
                        .or_else(|| names.first().cloned());
                    push_spec(out, key, ScalarKind::Enum(names), default, field);
                    continue;
                }
                TypeHit::Struct(qualified) => {
                    let start = out.len();
                    walk(model, &qualified, &key, out, stack)?;
                    if let Some(text) = &field.default_text {
                        apply_struct_default(&mut out[start..], &key, &parse_meta_value(text));
                    }
                    // An alias or CLI flag on a union-valued field names its discriminant.
                    // The walk emits that parameter before the arm payloads.
                    if let Some(arm) = out.get_mut(start) {
                        if arm.key == join_key(&key, "arm") {
                            arm.aliases.extend(aliases_from(&field.meta));
                            arm.cli_flags
                                .extend(string_list_meta(&field.meta, "cliFlags"));
                        }
                    }
                    continue;
                }
            }
        }
        if let Some(kind) = scalar_kind(local) {
            let default = if type_name == field.type_name {
                field.default_text.clone()
            } else {
                field.default_text.as_deref().and_then(wrapped_default)
            };
            push_spec(out, key, kind, default, field);
            continue;
        }
        if local.starts_with("List(") || matches!(local, "Data" | "Void" | "AnyPointer") {
            continue;
        }
        return Err(Error::message(format!(
            "{struct_name}.{}: the type {} is not declared",
            field.name, field.type_name
        )));
    }
    stack.pop();
    Ok(())
}

/// The text of `X` in `(value = X)`, the default of an optional scalar that is
/// set; `None` for one that is unset.
fn wrapped_default(text: &str) -> Option<String> {
    match parse_meta_value(text) {
        MetaValue::Group(mut members) => match members.remove("value")? {
            MetaValue::Word(word) => Some(word),
            MetaValue::List(_) | MetaValue::Group(_) => None,
        },
        MetaValue::Word(_) | MetaValue::List(_) => None,
    }
}

/// Gives the parameters below `key` the default that a field of a struct type
/// declares, such as `(value = (tolerance = 1.0e-10))`: a union member that is
/// named becomes the active arm, and a value that is not named keeps the
/// default of its own declaration.
fn apply_struct_default(rows: &mut [ParamSpec], key: &str, value: &MetaValue) {
    let MetaValue::Group(members) = value else {
        return;
    };
    let arm = join_key(key, "arm");
    for (name, value) in members {
        let below = join_key(key, name);
        for row in rows.iter_mut() {
            if row.key == arm && matches!(&row.kind, ScalarKind::Enum(arms) if arms.contains(name))
            {
                row.default_value = ParamValue::Text(name.clone());
            } else if row.key == below {
                if let MetaValue::Word(word) = value {
                    row.default_value = parse_default(&row.kind, Some(word));
                }
            }
        }
        apply_struct_default(rows, &below, value);
    }
}

fn push_spec(
    out: &mut Vec<ParamSpec>,
    key: String,
    kind: ScalarKind,
    default_text: Option<String>,
    field: &RawField,
) {
    if out.iter().any(|spec| spec.key == key) {
        return;
    }
    let default_value = parse_default(&kind, default_text.as_deref());
    let optional = unwrap_optional(&field.type_name) != field.type_name;
    let mutability = match field.mutability.as_deref() {
        Some("betweenStepsWithHook") => Mutability::BetweenStepsWithHook,
        Some("restartOnly") => Mutability::RestartOnly,
        _ => Mutability::MutableLive,
    };
    let default_kind = match word_meta(&field.meta, "defaultKind").as_deref() {
        Some("profileDependent") => DefaultKind::Profile,
        Some("resolverDerived") => DefaultKind::Derived,
        _ => DefaultKind::Literal,
    };
    let doc = {
        let annotated = word_meta(&field.meta, "doc").unwrap_or_default();
        if annotated.is_empty() {
            field.doc.clone()
        } else {
            annotated
        }
    };
    out.push(ParamSpec {
        key,
        kind,
        default_value,
        unset_by_default: optional && default_text.is_none(),
        unit: word_meta(&field.meta, "unit").unwrap_or_else(|| "none".into()),
        dimension: word_meta(&field.meta, "dimension").unwrap_or_else(|| "dimensionless".into()),
        mutability,
        bounds: bounds_from(&field.meta),
        default_kind,
        resolver_function: word_meta(&field.meta, "resolverFunction").unwrap_or_default(),
        deprecated: bool_meta(&field.meta, "deprecated"),
        deprecation_reason: word_meta(&field.meta, "deprecationReason").unwrap_or_default(),
        doc,
        cli_flags: string_list_meta(&field.meta, "cliFlags"),
        aliases: aliases_from(&field.meta),
        source_line: field.source_line,
        type_name: field.type_name.clone(),
    });
}

fn parse_default(kind: &ScalarKind, text: Option<&str>) -> ParamValue {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return match kind {
            ScalarKind::Bool => ParamValue::Bool(false),
            ScalarKind::Int => ParamValue::Int(0),
            ScalarKind::Uint => ParamValue::Uint(0),
            ScalarKind::Float => ParamValue::Float(0.0),
            ScalarKind::Text | ScalarKind::Enum(_) => ParamValue::Text(String::new()),
            ScalarKind::IntList => ParamValue::IntList(Vec::new()),
            ScalarKind::FloatList => ParamValue::FloatList(Vec::new()),
            ScalarKind::TextList => ParamValue::TextList(Vec::new()),
        };
    };
    let unquoted = unquote(text);
    match kind {
        ScalarKind::Bool => {
            let token = unquoted.to_ascii_lowercase();
            ParamValue::Bool(matches!(token.as_str(), "true" | "yes"))
        }
        ScalarKind::Enum(_) | ScalarKind::Text => ParamValue::Text(unquoted),
        ScalarKind::Int | ScalarKind::Uint | ScalarKind::Float => {
            match parse_loose_number(&unquoted).and_then(|parsed| kind.coerce(&parsed)) {
                Ok(value) => value,
                Err(_) => ParamValue::Text(unquoted),
            }
        }
        ScalarKind::IntList => parse_int_list(&unquoted),
        ScalarKind::FloatList => parse_float_list(&unquoted),
        ScalarKind::TextList => parse_text_list(&unquoted),
    }
}

fn list_elements(text: &str) -> Vec<String> {
    let inner = match text
        .trim()
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        Some(body) => body,
        None => text.trim(),
    };
    split_top(inner, b',')
        .into_iter()
        .map(|item| item.trim().to_string())
        .filter(|item| !item.is_empty())
        .collect()
}

fn parse_int_list(text: &str) -> ParamValue {
    let mut values = Vec::new();
    for item in list_elements(text) {
        if let Ok(number) = unquote(&item).parse::<i64>() {
            values.push(number);
        }
    }
    ParamValue::IntList(values)
}

fn parse_float_list(text: &str) -> ParamValue {
    let mut values = Vec::new();
    for item in list_elements(text) {
        if let Ok(number) = unquote(&item).parse::<f64>() {
            values.push(number);
        }
    }
    ParamValue::FloatList(values)
}

fn parse_text_list(text: &str) -> ParamValue {
    let values = list_elements(text)
        .into_iter()
        .map(|item| unquote(&item))
        .collect();
    ParamValue::TextList(values)
}

fn word_meta(meta: &BTreeMap<String, MetaValue>, key: &str) -> Option<String> {
    match meta.get(key) {
        Some(MetaValue::Word(word)) => Some(unquote(word)),
        _ => None,
    }
}

fn bool_meta(meta: &BTreeMap<String, MetaValue>, key: &str) -> bool {
    matches!(word_meta(meta, key).as_deref(), Some("true"))
}

fn string_list_meta(meta: &BTreeMap<String, MetaValue>, key: &str) -> Vec<String> {
    match meta.get(key) {
        Some(MetaValue::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                MetaValue::Word(word) => Some(unquote(word)),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn aliases_from(meta: &BTreeMap<String, MetaValue>) -> Vec<Alias> {
    let Some(MetaValue::List(items)) = meta.get("aliases") else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let MetaValue::Group(group) = item else {
                return None;
            };
            Some(Alias {
                format: group_word(group, "format"),
                section: group_word(group, "section"),
                key: group_word(group, "key"),
                transform: group_word(group, "transform"),
                deprecated: matches!(group_word(group, "deprecated").as_str(), "true"),
                deprecation_note: group_word(group, "deprecationNote"),
            })
        })
        .filter(|alias| !alias.format.is_empty() && !alias.key.is_empty())
        .collect()
}

fn group_word(group: &BTreeMap<String, MetaValue>, key: &str) -> String {
    match group.get(key) {
        Some(MetaValue::Word(word)) => unquote(word),
        _ => String::new(),
    }
}

fn bounds_from(meta: &BTreeMap<String, MetaValue>) -> Bounds {
    let Some(MetaValue::Group(group)) = meta.get("bounds") else {
        return Bounds::default();
    };
    let mut bounds = Bounds::default();
    if matches!(group_word(group, "hasMinInclusive").as_str(), "true") {
        bounds.min_inclusive = group_word(group, "minInclusive").parse().ok();
    }
    if matches!(group_word(group, "hasMinExclusive").as_str(), "true") {
        bounds.min_exclusive = group_word(group, "minExclusive").parse().ok();
    }
    if matches!(group_word(group, "hasMaxInclusive").as_str(), "true") {
        bounds.max_inclusive = group_word(group, "maxInclusive").parse().ok();
    }
    if matches!(group_word(group, "hasMaxExclusive").as_str(), "true") {
        bounds.max_exclusive = group_word(group, "maxExclusive").parse().ok();
    }
    if matches!(group_word(group, "requireFinite").as_str(), "false") {
        bounds.require_finite = false;
    }
    bounds
}

fn unquote(text: &str) -> String {
    let trimmed = text.trim().trim_end_matches(',');
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        trimmed[1..trimmed.len() - 1].to_string()
    } else {
        trimmed.to_string()
    }
}

fn join_key(prefix: &str, name: &str) -> String {
    if prefix.is_empty() {
        name.to_string()
    } else {
        format!("{prefix}.{name}")
    }
}

fn local_name(type_name: &str) -> &str {
    match type_name.rsplit('.').next() {
        Some(item) => item,
        None => type_name,
    }
}

fn unwrap_optional(type_name: &str) -> &str {
    match local_name(type_name) {
        "OptFloat64" => "Float64",
        "OptInt64" => "Int64",
        "OptUInt64" => "UInt64",
        "OptInt32" => "Int32",
        "OptUInt32" => "UInt32",
        "OptUInt16" => "UInt16",
        "OptUInt8" => "UInt8",
        "OptBool" => "Bool",
        "OptText" => "Text",
        _ => type_name,
    }
}

enum TypeHit {
    Enum(Vec<String>),
    Struct(String),
}

enum Lookup {
    Miss,
    Hit(TypeHit),
    Both,
}

/// Resolve `type_name` from the struct currently being walked.
///
/// Nested declarations live under their enclosing path, so a local name
/// that a struct and an enum share is the one in the nearest scope. A
/// dotted reference selects that path. A leading import alias is only
/// dropped after the complete path misses in every enclosing scope.
/// When one path names both a struct and an enum, the reference stays
/// unresolved.
fn resolve_type(model: &SchemaModel, scope: &str, type_name: &str) -> Option<TypeHit> {
    for base in scope_chain(scope) {
        match lookup_exact(model, &join_scope(base, type_name)) {
            Lookup::Hit(hit) => return Some(hit),
            Lookup::Both => return None,
            Lookup::Miss => {}
        }
    }
    let (_, tail) = type_name.split_once('.')?;
    match lookup_exact(model, tail) {
        Lookup::Hit(hit) => Some(hit),
        Lookup::Both | Lookup::Miss => None,
    }
}

fn scope_chain(scope: &str) -> Vec<&str> {
    let mut chain = Vec::new();
    let mut rest = scope;
    loop {
        chain.push(rest);
        if rest.is_empty() {
            break;
        }
        rest = match rest.rsplit_once('.') {
            Some((parent, _)) => parent,
            None => "",
        };
    }
    chain
}

fn join_scope(base: &str, tail: &str) -> String {
    if base.is_empty() {
        tail.to_string()
    } else if tail.is_empty() {
        base.to_string()
    } else {
        format!("{base}.{tail}")
    }
}

fn qualify(scope: &str, name: &str) -> String {
    join_scope(scope, name)
}

fn lookup_exact(model: &SchemaModel, qualified: &str) -> Lookup {
    let as_struct = model.structs.contains_key(qualified);
    match (as_struct, model.enums.get(qualified)) {
        (true, Some(_)) => Lookup::Both,
        (true, None) => Lookup::Hit(TypeHit::Struct(qualified.to_string())),
        (false, Some(names)) => Lookup::Hit(TypeHit::Enum(names.clone())),
        (false, None) => Lookup::Miss,
    }
}

fn scalar_kind(local: &str) -> Option<ScalarKind> {
    Some(match local {
        "Bool" => ScalarKind::Bool,
        "Int8" | "Int16" | "Int32" | "Int64" => ScalarKind::Int,
        "UInt8" | "UInt16" | "UInt32" | "UInt64" => ScalarKind::Uint,
        "Float32" | "Float64" => ScalarKind::Float,
        "Text" => ScalarKind::Text,
        "List(Int8)" | "List(Int16)" | "List(Int32)" | "List(Int64)" | "List(UInt8)"
        | "List(UInt16)" | "List(UInt32)" => ScalarKind::IntList,
        "List(Float32)" | "List(Float64)" => ScalarKind::FloatList,
        "List(Text)" => ScalarKind::TextList,
        _ => return None,
    })
}

fn parse_file(text: &str, model: &mut SchemaModel) -> Result<(), Error> {
    let bytes = text.as_bytes();
    let mut scan = Scan {
        s: bytes,
        i: 0,
        line: 1,
        pending_doc: String::new(),
    };
    while scan.i < scan.s.len() {
        scan.skip();
        if scan.i >= scan.s.len() {
            break;
        }
        if scan.s[scan.i] == b'@' {
            scan.skip_statement();
            continue;
        }
        let Some(word) = scan.ident() else {
            scan.bump();
            continue;
        };
        if matches!(word.as_str(), "struct" | "enum" | "interface") {
            scan.take_nested_decl(model, "", &word);
        } else {
            scan.skip_statement();
        }
    }
    Ok(())
}

struct Scan<'a> {
    s: &'a [u8],
    i: usize,
    line: u32,
    pending_doc: String,
}

impl Scan<'_> {
    fn bump(&mut self) {
        if self.i < self.s.len() {
            if self.s[self.i] == b'\n' {
                self.line += 1;
            }
            self.i += 1;
        }
    }

    fn skip(&mut self) {
        loop {
            let mut newlines = 0u32;
            while self.i < self.s.len() && self.s[self.i].is_ascii_whitespace() {
                if self.s[self.i] == b'\n' {
                    newlines += 1;
                }
                self.bump();
            }
            if newlines >= 2 {
                self.pending_doc.clear();
            }
            if self.i < self.s.len() && self.s[self.i] == b'#' {
                let text = self.comment();
                add_comment(&mut self.pending_doc, &text);
                continue;
            }
            break;
        }
    }

    /// The text of the comment that starts here, up to the end of its line.
    fn comment(&mut self) -> String {
        self.bump();
        let start = self.i;
        while self.i < self.s.len() && self.s[self.i] != b'\n' {
            self.bump();
        }
        String::from_utf8_lossy(&self.s[start..self.i])
            .trim()
            .to_string()
    }

    /// Adds to `doc` the comment behind a field, on the line where the field
    /// ends, and the lines below it that start in the same column.
    fn trailing_comment(&mut self, doc: &mut String) {
        let mut column = None;
        let mut at = self.i;
        loop {
            while matches!(self.s.get(at), Some(b' ' | b'\t')) {
                at += 1;
            }
            if self.s.get(at) != Some(&b'#') {
                return;
            }
            let line = self.s[..at].iter().rposition(|byte| *byte == b'\n');
            let here = line.map_or(at, |newline| at - newline - 1);
            if *column.get_or_insert(here) != here {
                return;
            }
            while self.i < at {
                self.bump();
            }
            let text = self.comment();
            add_comment(doc, &text);
            at = self.i + 1;
        }
    }

    fn ident(&mut self) -> Option<String> {
        self.skip();
        if self.i >= self.s.len() || !is_ident_start(self.s[self.i]) {
            return None;
        }
        let start = self.i;
        self.bump();
        while self.i < self.s.len() && is_ident_cont(self.s[self.i]) {
            self.bump();
        }
        Some(String::from_utf8_lossy(&self.s[start..self.i]).into_owned())
    }

    fn eat(&mut self, expected: u8) -> bool {
        self.skip();
        if self.i < self.s.len() && self.s[self.i] == expected {
            self.bump();
            true
        } else {
            false
        }
    }

    fn skip_statement(&mut self) {
        let mut depth = 0i32;
        let mut in_string = false;
        while self.i < self.s.len() {
            let byte = self.s[self.i];
            if in_string {
                if byte == b'\\' {
                    self.bump();
                    self.bump();
                    continue;
                }
                if byte == b'"' {
                    in_string = false;
                }
                self.bump();
                continue;
            }
            if byte == b'"' {
                in_string = true;
                self.bump();
                continue;
            }
            if byte == b'#' {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.bump();
                }
                continue;
            }
            if byte == b'{' || byte == b'(' || byte == b'[' {
                depth += 1;
            } else if byte == b'}' || byte == b')' || byte == b']' {
                if depth == 0 {
                    return;
                }
                depth -= 1;
            } else if byte == b';' && depth == 0 {
                self.bump();
                return;
            }
            self.bump();
        }
    }

    fn skip_balanced_body(&mut self) {
        let mut depth = 1i32;
        let mut in_string = false;
        while self.i < self.s.len() && depth > 0 {
            let byte = self.s[self.i];
            if in_string {
                if byte == b'\\' {
                    self.bump();
                    self.bump();
                    continue;
                }
                if byte == b'"' {
                    in_string = false;
                }
                self.bump();
                continue;
            }
            if byte == b'"' {
                in_string = true;
                self.bump();
                continue;
            }
            if byte == b'#' {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.bump();
                }
                continue;
            }
            if byte == b'{' {
                depth += 1;
            } else if byte == b'}' {
                depth -= 1;
            }
            self.bump();
        }
    }

    fn parse_enum_names(&mut self) -> Vec<String> {
        let mut names = Vec::new();
        loop {
            self.skip();
            if self.i >= self.s.len() || self.s[self.i] == b'}' {
                self.eat(b'}');
                break;
            }
            if let Some(name) = self.ident() {
                names.push(name);
                self.skip_statement();
            } else {
                self.bump();
            }
        }
        names
    }

    fn take_nested_decl(&mut self, model: &mut SchemaModel, scope: &str, keyword: &str) {
        let Some(name) = self.ident() else {
            return;
        };
        if self.eat(b'@') {
            // An explicit type id, `@0x` and sixteen digits.
            while self.i < self.s.len() && self.s[self.i].is_ascii_alphanumeric() {
                self.bump();
            }
        }
        if !self.eat(b'{') {
            return;
        }
        // What stands above the declaration is not about its first field.
        self.pending_doc.clear();
        let qualified = qualify(scope, &name);
        match keyword {
            "struct" => {
                let fields = self.parse_struct_fields(model, &qualified);
                model.structs.insert(qualified, StructDef { fields });
            }
            "enum" => {
                let names = self.parse_enum_names();
                model.enums.insert(qualified, names);
            }
            "interface" => self.skip_balanced_body(),
            _ => {}
        }
        self.pending_doc.clear();
    }

    fn parse_struct_fields(&mut self, model: &mut SchemaModel, scope: &str) -> Vec<RawField> {
        let mut fields = Vec::new();
        loop {
            self.skip();
            if self.i >= self.s.len() {
                break;
            }
            if self.s[self.i] == b'}' {
                self.bump();
                break;
            }
            let Some(word) = self.ident() else {
                self.bump();
                continue;
            };
            if matches!(word.as_str(), "struct" | "enum" | "interface") && !self.next_is(b'@') {
                self.take_nested_decl(model, scope, &word);
                continue;
            }
            if word == "union" {
                if self.eat(b'{') {
                    self.pending_doc.clear();
                    fields.extend(self.parse_union_fields(model, scope));
                }
                continue;
            }
            if let Some(field) = self.parse_field(model, scope, word, false) {
                fields.push(field);
            }
        }
        fields
    }

    fn parse_union_fields(&mut self, model: &mut SchemaModel, scope: &str) -> Vec<RawField> {
        let mut fields = Vec::new();
        loop {
            self.skip();
            if self.i >= self.s.len() || self.s[self.i] == b'}' {
                self.eat(b'}');
                break;
            }
            let Some(name) = self.ident() else {
                self.bump();
                continue;
            };
            if matches!(name.as_str(), "struct" | "enum" | "interface") && !self.next_is(b'@') {
                self.take_nested_decl(model, scope, &name);
                continue;
            }
            if let Some(field) = self.parse_field(model, scope, name, true) {
                fields.push(field);
            }
        }
        fields
    }

    fn parse_field(
        &mut self,
        model: &mut SchemaModel,
        scope: &str,
        name: String,
        union_arm: bool,
    ) -> Option<RawField> {
        let doc = self.pending_doc.clone();
        self.pending_doc.clear();
        let numbered = self.eat(b'@');
        while numbered && self.i < self.s.len() && self.s[self.i].is_ascii_digit() {
            self.bump();
        }
        if !self.eat(b':') {
            self.skip_statement();
            return None;
        }
        let source_line = self.line;
        let type_name = self.parse_type()?;
        if matches!(type_name.as_str(), "union" | "group") && self.eat(b'{') {
            // The members stand under the name of the field, as those of a
            // struct declared for it would.
            let qualified = qualify(scope, &name);
            let fields = if type_name == "union" {
                self.parse_union_fields(model, &qualified)
            } else {
                self.parse_struct_fields(model, &qualified)
            };
            model
                .structs
                .insert(qualified.clone(), StructDef { fields });
            self.pending_doc.clear();
            return Some(RawField {
                name,
                type_name: qualified,
                default_text: None,
                mutability: None,
                meta: BTreeMap::new(),
                doc,
                union_arm,
                source_line,
            });
        }
        if !numbered {
            self.skip_statement();
            return None;
        }
        let tail = self.read_tail();
        let (default_text, annotation) = split_tail(&tail);
        let (mutability, meta) = parse_annotations(&annotation);
        let mut field = RawField {
            name,
            type_name,
            default_text,
            mutability,
            meta,
            doc,
            union_arm,
            source_line: self.line,
        };
        // A comment inside the statement is about nothing that follows it.
        self.pending_doc.clear();
        self.trailing_comment(&mut field.doc);
        Some(field)
    }

    fn next_is(&mut self, expected: u8) -> bool {
        self.skip();
        self.i < self.s.len() && self.s[self.i] == expected
    }

    fn parse_type(&mut self) -> Option<String> {
        self.skip();
        let start = self.i;
        let _ = self.ident()?;
        while self.i < self.s.len() && self.s[self.i] == b'.' {
            self.bump();
            if self.ident().is_none() {
                break;
            }
        }
        let mut end = self.i;
        self.skip();
        if self.i < self.s.len() && self.s[self.i] == b'(' {
            let mut depth = 0i32;
            while self.i < self.s.len() {
                if self.s[self.i] == b'(' {
                    depth += 1;
                } else if self.s[self.i] == b')' {
                    depth -= 1;
                }
                self.bump();
                if depth == 0 {
                    break;
                }
            }
            end = self.i;
        }
        Some(
            String::from_utf8_lossy(&self.s[start..end])
                .into_owned()
                .replace(char::is_whitespace, ""),
        )
    }

    fn read_tail(&mut self) -> String {
        let mut out = Vec::new();
        let mut depth = 0i32;
        let mut in_string = false;
        while self.i < self.s.len() {
            let byte = self.s[self.i];
            if in_string {
                if byte == b'\\' {
                    out.push(byte);
                    self.bump();
                    if self.i < self.s.len() {
                        out.push(self.s[self.i]);
                        self.bump();
                    }
                    continue;
                }
                if byte == b'"' {
                    in_string = false;
                }
                out.push(byte);
                self.bump();
                continue;
            }
            if byte == b'"' {
                in_string = true;
                out.push(byte);
                self.bump();
                continue;
            }
            if byte == b'#' {
                while self.i < self.s.len() && self.s[self.i] != b'\n' {
                    self.bump();
                }
                if self.i < self.s.len() && self.s[self.i] == b'\n' {
                    out.push(b'\n');
                    self.bump();
                }
                continue;
            }
            if byte == b'{' || byte == b'(' || byte == b'[' {
                depth += 1;
            } else if byte == b'}' || byte == b')' || byte == b']' {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            } else if byte == b';' && depth == 0 {
                self.bump();
                return String::from_utf8_lossy(&out).into_owned();
            }
            out.push(byte);
            self.bump();
        }
        String::from_utf8_lossy(&out).into_owned()
    }
}

fn add_comment(doc: &mut String, text: &str) {
    if !doc.is_empty() && !text.is_empty() {
        doc.push(' ');
    }
    doc.push_str(text);
}

fn is_ident_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_'
}

fn is_ident_cont(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn split_tail(tail: &str) -> (Option<String>, String) {
    let trimmed = tail.trim();
    if let Some(rest) = trimmed.strip_prefix('=') {
        let (default, annotation) = take_balanced_value(rest.trim_start());
        (
            Some(default.trim().trim_end_matches(',').to_string()),
            annotation,
        )
    } else {
        (None, trimmed.to_string())
    }
}

fn take_balanced_value(text: &str) -> (String, String) {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
            index += 1;
            continue;
        }
        if byte == b'(' || byte == b'[' || byte == b'{' {
            depth += 1;
        } else if byte == b')' || byte == b']' || byte == b'}' {
            depth -= 1;
        } else if byte == b'$' && depth == 0 {
            return (text[..index].to_string(), text[index..].to_string());
        }
        index += 1;
    }
    (text.to_string(), String::new())
}

fn parse_annotations(text: &str) -> (Option<String>, BTreeMap<String, MetaValue>) {
    let mut mutability = None;
    let mut meta = BTreeMap::new();
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'$' {
            break;
        }
        index += 1;
        let start = index;
        while index < bytes.len()
            && (bytes[index].is_ascii_alphanumeric()
                || bytes[index] == b'_'
                || bytes[index] == b'.')
        {
            index += 1;
        }
        let name = String::from_utf8_lossy(&bytes[start..index]).into_owned();
        while index < bytes.len() && bytes[index].is_ascii_whitespace() {
            index += 1;
        }
        if index >= bytes.len() || bytes[index] != b'(' {
            continue;
        }
        let (body, next) = take_group(&text[index..]);
        index = text.len() - text[index..].len() + next;
        let local = match name.rsplit('.').next() {
            Some(item) => item,
            None => name.as_str(),
        };
        if local == "mutability" {
            mutability = Some(body.trim().to_string());
        } else if local == "meta" {
            meta = parse_group(&body);
        }
    }
    (mutability, meta)
}

fn take_group(text: &str) -> (String, usize) {
    let bytes = text.as_bytes();
    if bytes.first() != Some(&b'(') {
        return (String::new(), 0);
    }
    let mut depth = 0i32;
    let mut in_string = false;
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
        } else if byte == b'(' {
            depth += 1;
        } else if byte == b')' {
            depth -= 1;
            if depth == 0 {
                return (text[1..index].to_string(), index + 1);
            }
        }
        index += 1;
    }
    (text.to_string(), text.len())
}

fn parse_group(text: &str) -> BTreeMap<String, MetaValue> {
    let mut map = BTreeMap::new();
    for piece in split_top(text, b',') {
        let Some((key, value)) = piece.split_once('=') else {
            continue;
        };
        map.insert(key.trim().to_string(), parse_meta_value(value.trim()));
    }
    map
}

fn parse_meta_value(text: &str) -> MetaValue {
    if let Some(inner) = text
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
    {
        return MetaValue::Group(parse_group(inner));
    }
    if let Some(inner) = text
        .strip_prefix('[')
        .and_then(|rest| rest.strip_suffix(']'))
    {
        let items = split_top(inner, b',')
            .into_iter()
            .filter(|piece| !piece.trim().is_empty())
            .map(|piece| parse_meta_value(piece.trim()))
            .collect();
        return MetaValue::List(items);
    }
    MetaValue::Word(text.trim().trim_end_matches(',').to_string())
}

fn split_top(text: &str, separator: u8) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut depth = 0i32;
    let mut in_string = false;
    let mut start = 0;
    let mut parts = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if in_string {
            if byte == b'\\' {
                index += 2;
                continue;
            }
            if byte == b'"' {
                in_string = false;
            }
            index += 1;
            continue;
        }
        if byte == b'"' {
            in_string = true;
        } else if byte == b'(' || byte == b'[' || byte == b'{' {
            depth += 1;
        } else if byte == b')' || byte == b']' || byte == b'}' {
            depth -= 1;
        } else if byte == separator && depth == 0 {
            parts.push(text[start..index].to_string());
            start = index + 1;
        }
        index += 1;
    }
    if start < text.len() {
        parts.push(text[start..].to_string());
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::{parse_file, walk, SchemaModel};
    use crate::value::{ParamValue, ScalarKind};
    use std::collections::HashMap;

    fn specs(schema: &str, root: &str) -> Vec<super::ParamSpec> {
        let mut model = SchemaModel {
            structs: HashMap::new(),
            enums: HashMap::new(),
        };
        parse_file(schema, &mut model).expect("schema parses");
        let mut out = Vec::new();
        let mut stack = Vec::new();
        walk(&model, root, "", &mut out, &mut stack).expect("walk");
        out
    }

    fn spec<'a>(rows: &'a [super::ParamSpec], key: &str) -> &'a super::ParamSpec {
        rows.iter()
            .find(|row| row.key == key)
            .unwrap_or_else(|| panic!("missing {key}"))
    }

    #[test]
    fn shared_struct_and_enum_names_follow_scope_and_path() {
        let rows = specs(
            r#"
            struct Tone {
              hz @0 :Float64 = 440.0;
            }
            enum Mode {
              fast @0;
              safe @1;
            }
            struct Holder {
              own @0 :Mode;
              struct Mode {
                enabled @0 :Bool = true;
              }
            }
            struct Mixer {
              tone @0 :Tone;
              enum Tone {
                low @0;
                high @1;
              }
            }
            struct Root {
              holder @0 :Holder;
              mixer @1 :Mixer;
              picked @2 :Mode;
              plain @3 :Tone;
              viaPath @4 :Holder.Mode;
            }
            "#,
            "Root",
        );
        let own = spec(&rows, "holder.own.enabled");
        assert_eq!(own.kind, ScalarKind::Bool);
        assert_eq!(own.default_value, ParamValue::Bool(true));
        assert!(rows.iter().all(|row| row.key != "holder.own"));

        let tone = spec(&rows, "mixer.tone");
        assert_eq!(
            tone.kind,
            ScalarKind::Enum(vec!["low".into(), "high".into()])
        );
        assert_eq!(tone.default_value, ParamValue::Text("low".into()));
        assert!(rows.iter().all(|row| row.key != "mixer.tone.hz"));

        let picked = spec(&rows, "picked");
        assert_eq!(
            picked.kind,
            ScalarKind::Enum(vec!["fast".into(), "safe".into()])
        );
        assert_eq!(picked.default_value, ParamValue::Text("fast".into()));

        let plain = spec(&rows, "plain.hz");
        assert_eq!(plain.kind, ScalarKind::Float);
        assert_eq!(plain.default_value, ParamValue::Float(440.0));

        let via_path = spec(&rows, "viaPath.enabled");
        assert_eq!(via_path.kind, ScalarKind::Bool);
        assert_eq!(via_path.default_value, ParamValue::Bool(true));
    }

    #[test]
    fn dotted_references_resolve_before_local_tail_names() {
        let rows = specs(
            r#"
            enum Mode {
              imported @0;
              fallback @1;
            }
            struct Outer {
              struct Inner {
                struct Leaf {
                  selected @0 :Bool = true;
                }
              }
              struct Holder {
                struct Leaf {
                  wrong @0 :Text;
                }
                enum Mode {
                  local @0;
                }
                sibling @0 :Inner.Leaf;
                imported @1 :Common.Mode;
              }
              holder @0 :Holder;
            }
            "#,
            "Outer",
        );

        let sibling = spec(&rows, "holder.sibling.selected");
        assert_eq!(sibling.kind, ScalarKind::Bool);
        assert_eq!(sibling.default_value, ParamValue::Bool(true));
        assert!(rows.iter().all(|row| row.key != "holder.sibling.wrong"));

        let imported = spec(&rows, "holder.imported");
        assert_eq!(
            imported.kind,
            ScalarKind::Enum(vec!["imported".into(), "fallback".into()])
        );
        assert_eq!(imported.default_value, ParamValue::Text("imported".into()));
    }

    #[test]
    fn keyword_named_fields_are_parsed_by_context() {
        let rows = specs(
            r#"
            struct Root {
              struct @0 :Bool = true;
              enum @1 :Int32 = 7;
              interface @2 :Text = "field";
            }
            "#,
            "Root",
        );

        assert_eq!(spec(&rows, "struct").default_value, ParamValue::Bool(true));
        assert_eq!(spec(&rows, "enum").default_value, ParamValue::Int(7));
        assert_eq!(
            spec(&rows, "interface").default_value,
            ParamValue::Text("field".into())
        );

        let cpmd = specs(include_str!("../schema/potential.capnp"), "CPMDCpmdSection");
        assert_eq!(
            spec(&cpmd, "interface").default_value,
            ParamValue::Bool(false)
        );
    }

    #[test]
    fn recursive_struct_cycles_are_bounded() {
        let rows = specs(
            r#"
            struct A {
              value @0 :Bool = true;
              next @1 :B;
            }
            struct B {
              count @0 :Int32 = 2;
              next @1 :A;
            }
            struct Root {
              cycle @0 :A;
            }
            "#,
            "Root",
        );

        assert_eq!(
            spec(&rows, "cycle.value").default_value,
            ParamValue::Bool(true)
        );
        assert_eq!(
            spec(&rows, "cycle.next.count").default_value,
            ParamValue::Int(2)
        );
        assert_eq!(rows.len(), 2);
    }

    #[test]
    fn a_comment_is_about_the_field_below_it_or_before_it() {
        let rows = specs(
            r##"
            # About the root.
            struct Root {
              # Above the first.
              first @0 :Bool;  # Behind the first.
              second @1 :Text = "a # b";  # Behind the second, which goes on
                                          # in the same column.
              # Above the third.
              third @2 :Int32;
              fourth @3 :Int32;

              # A heading with nothing below it.

              fifth @4 :Float64  # Inside the statement.
                = 1.0;
              sixth @5 :Bool;
              # About the union.
              union {
                left @6 :Int32;
                right @7 :Int32;  # Behind the right one.
              }
              # About the nested structure.
              struct Nested {
                inner @0 :Bool;
              }
              nested @8 :Nested;
              last @9 :Bool; }  # Behind the root.
            "##,
            "Root",
        );
        let docs: Vec<(&str, &str)> = rows
            .iter()
            .filter(|row| row.key != "arm")
            .map(|row| (row.key.as_str(), row.doc.as_str()))
            .collect();
        assert_eq!(
            docs,
            [
                ("first", "Above the first. Behind the first."),
                (
                    "second",
                    "Behind the second, which goes on in the same column."
                ),
                ("third", "Above the third."),
                ("fourth", ""),
                ("fifth", ""),
                ("sixth", ""),
                ("left", ""),
                ("right", "Behind the right one."),
                ("nested.inner", ""),
                ("last", ""),
            ]
        );
    }

    #[test]
    fn named_unions_and_groups_are_walked_under_their_name() {
        let rows = specs(
            r##"
            struct Planes {
              count @0 :UInt16 = 9;
            }
            struct Root {
              before @0 :Bool;
              # Where the planes stand.
              placement :union {
                unset @1 :Void;
                # At equal spacing.
                fixed @2 :Planes;
                width @3 :Float64 = 0.5;  # Behind the width.
              }
              after @4 :Int32 = 3;
              box :group {
                low @5 :Float64 = -1.0;
                high @6 :Float64 = 1.0;
              }
              union {
                round :group {
                  radius @7 :Float64 = 2.0;
                }
                flat @8 :Void;
              }
              last @9 :Bool = true;
            }
            "##,
            "Root",
        );
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(
            keys,
            [
                "arm",
                "before",
                "placement.arm",
                "placement.fixed.count",
                "placement.width",
                "after",
                "box.low",
                "box.high",
                "round.radius",
                "last",
            ]
        );
        let names = |key: &str| match &spec(&rows, key).kind {
            ScalarKind::Enum(names) => names.clone(),
            other => panic!("{key}: {other:?}"),
        };
        assert_eq!(names("arm"), ["round", "flat"]);
        assert_eq!(names("placement.arm"), ["unset", "fixed", "width"]);
        let arm = spec(&rows, "placement.arm");
        assert_eq!(arm.default_value, ParamValue::Text("unset".into()));
        assert_eq!(arm.mutability, super::Mutability::RestartOnly);
        assert_eq!(
            spec(&rows, "placement.fixed.count").default_value,
            ParamValue::Uint(9)
        );
        assert_eq!(spec(&rows, "placement.width").doc, "Behind the width.");
        assert_eq!(spec(&rows, "after").doc, "");
        assert_eq!(spec(&rows, "after").default_value, ParamValue::Int(3));
        assert_eq!(
            spec(&rows, "round.radius").default_value,
            ParamValue::Float(2.0)
        );
        assert_eq!(spec(&rows, "last").default_value, ParamValue::Bool(true));
    }

    #[test]
    fn a_declaration_may_carry_its_type_id_and_has_to_exist() {
        let rows = specs(
            r#"
            enum Speed @0xbc2e5aded06814e2 {
              slow @0;
              fast @1;
            }
            struct Inner @0xcfdd35b9d8a69138 {
              struct Deep @0xc46a87d8a8f2372f { on @0 :Bool = true; }
              speed @0 :Speed = fast;
              deep @1 :Deep;
            }
            struct Root @0xf419e22856337d49 {
              inner @0 :Inner;
              count @1 :Int32 = 4;
            }
            "#,
            "Root",
        );
        let keys: Vec<&str> = rows.iter().map(|row| row.key.as_str()).collect();
        assert_eq!(keys, ["inner.speed", "inner.deep.on", "count"]);
        assert_eq!(
            spec(&rows, "inner.speed").default_value,
            ParamValue::Text("fast".into())
        );

        let mut model = SchemaModel {
            structs: HashMap::new(),
            enums: HashMap::new(),
        };
        parse_file("struct Root { inner @0 :Common.Missing; }", &mut model).expect("schema parses");
        let refused = walk(&model, "Root", "", &mut Vec::new(), &mut Vec::new());
        assert_eq!(
            refused.expect_err("an undeclared type").to_string(),
            "Root.inner: the type Common.Missing is not declared"
        );
    }

    #[test]
    fn the_default_of_a_struct_field_is_the_default_of_what_it_holds() {
        let rows = specs(
            r#"
            struct OptFloat64 { union { unset @0 :Void; value @1 :Float64; } }
            struct Reference {
              step @0 :Float64 = 1.0e-4;
              tolerance @1 :Float64 = 1.0e-8;
            }
            struct OptReference { union { unset @0 :Void; value @1 :Reference; } }
            struct Basin {
              width @0 :Float64 = 8.0;
              control @1 :OptReference = (value = (tolerance = 1.0e-10));
            }
            struct OptBasin { union { unset @0 :Void; value @1 :Basin; } }
            struct Root {
              basin @0 :OptBasin = (value = ());
              plain @1 :OptReference;
              jump @2 :OptFloat64 = (value = 0.4);
              free @3 :OptFloat64;
            }
            "#,
            "Root",
        );
        let found: Vec<(&str, &ParamValue)> = rows
            .iter()
            .map(|row| (row.key.as_str(), &row.default_value))
            .collect();
        let text = |word: &str| ParamValue::Text(word.into());
        assert_eq!(
            found,
            [
                ("basin.arm", &text("value")),
                ("basin.value.width", &ParamValue::Float(8.0)),
                ("basin.value.control.arm", &text("value")),
                ("basin.value.control.value.step", &ParamValue::Float(1.0e-4)),
                (
                    "basin.value.control.value.tolerance",
                    &ParamValue::Float(1.0e-10)
                ),
                ("plain.arm", &text("unset")),
                ("plain.value.step", &ParamValue::Float(1.0e-4)),
                ("plain.value.tolerance", &ParamValue::Float(1.0e-8)),
                ("jump", &ParamValue::Float(0.4)),
                ("free", &ParamValue::Float(0.0)),
            ]
        );
        let unset: Vec<&str> = rows
            .iter()
            .filter(|row| row.unset_by_default)
            .map(|row| row.key.as_str())
            .collect();
        assert_eq!(unset, ["free"]);
    }

    #[test]
    fn the_rate_methods_have_their_union_members_in_the_catalog() {
        let cat = super::catalog().expect("catalog");
        for (arm, names, default) in [
            (
                "pafi.estimator.arm",
                vec![
                    "unset",
                    "cartesianProjectedGradient",
                    "massWeightedMultiplier",
                ],
                "unset",
            ),
            (
                "pafi.estimator.massWeightedMultiplier.placement.arm",
                vec!["fixed", "adaptive"],
                "fixed",
            ),
            (
                "bennettChandler.driver.arm",
                vec!["unset", "surface", "engine", "recorded"],
                "unset",
            ),
            (
                "ohTst.sampler.arm",
                vec!["unset", "analyticLangevin", "lammps"],
                "unset",
            ),
            ("ohTst.basin.arm", vec!["unset", "value"], "value"),
            (
                "ohTst.basin.value.control.arm",
                vec!["unset", "value"],
                "value",
            ),
            (
                "ohTst.optimizer.metric.arm",
                vec!["blocks", "harmonic"],
                "blocks",
            ),
            (
                "hyperplaneTi.operation.arm",
                vec!["unset", "fixed", "restricted"],
                "unset",
            ),
            (
                "hyperplaneTi.observable.arm",
                vec!["builtin", "named"],
                "builtin",
            ),
        ] {
            let spec = cat.get(arm).unwrap_or_else(|| panic!("missing {arm}"));
            let names: Vec<String> = names.into_iter().map(String::from).collect();
            assert_eq!(spec.kind, ScalarKind::Enum(names), "{arm}");
            assert_eq!(
                spec.default_value,
                ParamValue::Text(default.into()),
                "{arm}"
            );
        }
        for (key, value) in [
            ("ohTst.optimizer.translate", ParamValue::Bool(true)),
            ("ohTst.optimizer.maxIterations", ParamValue::Uint(100)),
            ("hyperplaneTi.nodes", ParamValue::Uint(8)),
            (
                "ohTst.basin.value.control.value.tolerance",
                ParamValue::Float(1.0e-10),
            ),
            (
                "pafi.estimator.cartesianProjectedGradient.maxJump",
                ParamValue::Float(0.4),
            ),
        ] {
            let spec = cat.get(key).unwrap_or_else(|| panic!("missing {key}"));
            assert_eq!(spec.default_value, value, "{key}");
        }
    }

    #[test]
    fn schema_comments_are_the_docs_of_their_own_fields() {
        let cat = super::catalog().expect("catalog");
        for (key, doc) in [
            (
                "potential.common.spinMultiplicity",
                "2S+1; 0 = unset (backend default).",
            ),
            (
                "potential.common.vanDerWaalsS6",
                "Global dispersion scaling s6; 0 = engine default. \
                 Lowers to dft:vdw (NWChem) / vdwParams.s6 (CPMD).",
            ),
            (
                "potential.common.hasCharge",
                "@brief Mark CommonMethodSpec.charge as explicit, including zero.",
            ),
            (
                "serve.controlPort",
                "Has to be 0: Prov.RuntimeControl is served on controlUnixSocket, \
                 where the user of a caller is known.",
            ),
            (
                "serve.controlUnixSocket",
                "Absolute path of the Unix socket for Prov.RuntimeControl; empty means \
                 that the run cannot be steered.",
            ),
        ] {
            assert_eq!(cat.get(key).expect(key).doc, doc, "{key}");
        }
    }

    #[test]
    fn nested_schema_leaves_have_specs() {
        let cat = super::catalog().expect("catalog");
        let kind = cat
            .get("potential.common.smearing.kind")
            .expect("smearing.kind");
        assert_eq!(
            kind.kind,
            ScalarKind::Enum(vec![
                "none".into(),
                "fermi".into(),
                "gaussian".into(),
                "methfesselPaxton".into()
            ])
        );
        assert_eq!(kind.default_value, ParamValue::Text("none".into()));
        let width = cat
            .get("potential.common.smearing.widthEv")
            .expect("smearing.widthEv");
        assert_eq!(width.kind, ScalarKind::Float);
        assert_eq!(width.default_value, ParamValue::Float(0.0));
        let torch = cat
            .get("potential.metatomic.torchDeterminism")
            .expect("torchDeterminism");
        assert_eq!(
            torch.kind,
            ScalarKind::Enum(vec!["fast".into(), "deterministic".into()])
        );
        assert_eq!(torch.default_value, ParamValue::Text("fast".into()));
        let oracle = cat
            .get("potential.gpr.oracle.metatomic.torchDeterminism")
            .expect("oracle torchDeterminism");
        assert_eq!(oracle.kind, torch.kind);
        assert_eq!(oracle.default_value, torch.default_value);
    }

    #[test]
    fn env_name_includes_rgconf_underscore_prefix() {
        assert_eq!(
            super::Catalog::env_name("band.imageCount"),
            "RGCONF_BAND_IMAGE_COUNT"
        );
        assert_eq!(
            super::Catalog::env_name("potential.widthEv"),
            "RGCONF_POTENTIAL_WIDTH_EV"
        );
    }

    #[test]
    fn inline_comment_before_annotation_and_enum_annotation_are_parsed() {
        let rows = specs(
            r#"
            enum Mode {
              fast @0 $meta(doc = "quick");
              exact @1;
            }
            struct Root {
              step @0 :Float64 = 0.1 # angstrom with $sign
                $mutability(restartOnly);
              mode @1 :Mode = fast;
            }
            "#,
            "Root",
        );
        let step = spec(&rows, "step");
        assert_eq!(step.default_value, ParamValue::Float(0.1));
        assert_eq!(step.mutability, super::Mutability::RestartOnly);
        let mode = spec(&rows, "mode");
        assert_eq!(
            mode.kind,
            ScalarKind::Enum(vec!["fast".into(), "exact".into()])
        );
    }
}
