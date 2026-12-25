// Copyright 2023--present rgconf developers

use crate::catalog::{catalog, join_key, Alias, Catalog, ParamSpec};
use crate::error::Error;
use crate::value::{parse_loose_number, ParamValue};
use serde_json::Value as Json;
use std::collections::BTreeMap;
use std::fmt::Display;
use toml::Value as Toml;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ConfigLayer {
    SchemaDefault,
    CompatibilityProfile,
    UserGlobalToml,
    ProjectToml,
    JobConfigFile,
    EnvironmentVar,
    CliFlag,
    LiveRuntimeEdit,
}

impl ConfigLayer {
    pub fn name(self) -> &'static str {
        match self {
            Self::SchemaDefault => "schemaDefault",
            Self::CompatibilityProfile => "compatibilityProfile",
            Self::UserGlobalToml => "userGlobalToml",
            Self::ProjectToml => "projectToml",
            Self::JobConfigFile => "jobConfigFile",
            Self::EnvironmentVar => "environmentVar",
            Self::CliFlag => "cliFlag",
            Self::LiveRuntimeEdit => "liveRuntimeEdit",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Assignment {
    pub key: String,
    pub value: ParamValue,
    pub origin: String,
    pub line: u32,
    pub column: u32,
    pub via: String,
    pub deprecated: bool,
    pub deprecation_note: String,
    pub refine_suffix: Option<String>,
}

impl Assignment {
    /// An assignment of `value` as it stands, to a key that nothing deprecates.
    fn plain(key: &str, value: ParamValue, origin: &str, line: u32, via: &str) -> Self {
        Self {
            key: key.to_string(),
            value,
            origin: origin.to_string(),
            line,
            column: 1,
            via: via.to_string(),
            deprecated: false,
            deprecation_note: String::new(),
            refine_suffix: None,
        }
    }

    /// An assignment of `value` in the type of the parameter, if it is in its range.
    fn checked(
        spec: &ParamSpec,
        value: &ParamValue,
        origin: &str,
        line: u32,
        via: &str,
    ) -> Result<Self, Error> {
        let value = coerce_for(spec, value, origin, line, via)?;
        Ok(Self {
            deprecated: spec.deprecated,
            deprecation_note: spec.deprecation_reason.clone(),
            ..Self::plain(&spec.key, value, origin, line, via)
        })
    }
}

/// How the text of a configuration is written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextFormat {
    Ini,
    Toml,
    Json,
    /// The LI-NEB and GP sections of a host INI. The host owns the other sections.
    LinebIni,
    /// The same sections as a JSON object that has an object for each of them.
    LinebSections,
}

impl TextFormat {
    /// The assignments in `text`. An empty file has none. A program writes the object of
    /// [`TextFormat::LinebSections`], so an empty text is an error there.
    pub fn parse(self, text: &str, path: &str) -> Result<Vec<Assignment>, Error> {
        match self {
            Self::LinebSections => parse_lineb_sections(text, path),
            _ if text.is_empty() => Ok(Vec::new()),
            Self::Ini => parse_ini(text, path),
            Self::Toml => parse_toml(text, path),
            Self::Json => parse_json(text, path),
            Self::LinebIni => parse_lineb_ini(text, path),
        }
    }
}

pub fn parse_ini(text: &str, path: &str) -> Result<Vec<Assignment>, Error> {
    parse_ini_with_scope(text, path, false)
}

pub fn parse_lineb_ini(text: &str, path: &str) -> Result<Vec<Assignment>, Error> {
    parse_ini_with_scope(text, path, true)
}

fn parse_ini_with_scope(text: &str, path: &str, scoped: bool) -> Result<Vec<Assignment>, Error> {
    let cat = catalog()?;
    let names = scoped.then(|| lineb_names(cat));
    let mut section = String::new();
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line_no = (index + 1) as u32;
        let trimmed = strip_ini_comment(line).trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed[1..trimmed.len() - 1].trim().to_string();
            continue;
        }
        let Some((raw_key, raw_value)) = trimmed.split_once('=') else {
            return Err(Error::located(
                path,
                line_no,
                1,
                trimmed,
                "expected key = value",
            ));
        };
        if raw_value.trim().is_empty() {
            continue;
        }
        let key = raw_key.trim();
        let value = if ini_text_literal(cat, &section, key) {
            ParamValue::Text(scalar_text(raw_value).to_string())
        } else {
            parse_scalar(raw_value)
        };
        let entry = Entry {
            section: &section,
            key,
            value,
            path,
            line: line_no,
        };
        match &names {
            Some(names) => out.extend(lineb_assignment(names, &entry)?),
            None => out.extend(assignments(cat, "ini", &entry)?),
        }
    }
    Ok(out)
}

/// Resolve the LI-NEB and GP portions of a sectioned eOn document. The host
/// owns all other sections. INIReader supplies lowercase names and string
/// values, while native JSON documents retain their scalar types.
pub fn parse_lineb_sections(text: &str, path: &str) -> Result<Vec<Assignment>, Error> {
    let cat = catalog()?;
    let document: serde_json::Map<String, Json> =
        serde_json::from_str(text).map_err(|err| json_error(path, &err))?;
    let names = lineb_names(cat);
    let mut out = Vec::new();
    for (section, fields) in document {
        let Some(fields) = fields.as_object() else {
            if is_lineb_section(&section) {
                return Err(Error::located(
                    path,
                    1,
                    1,
                    &section,
                    "expected a section object",
                ));
            }
            continue;
        };
        for (key, value) in fields {
            let entry = Entry {
                section: &section,
                key,
                value: scalar(value),
                path,
                line: 1,
            };
            out.extend(lineb_assignment(&names, &entry)?);
        }
    }
    Ok(out)
}

const LINEB_GROUPS: &[&str] = &[
    "lineb",
    "surrogateGp",
    "acquisition",
    "trust",
    "uncertainty",
];
type LinebNames<'a> = BTreeMap<(String, String), (&'a ParamSpec, Option<&'a Alias>)>;

fn is_lineb_section(section: &str) -> bool {
    LINEB_GROUPS
        .iter()
        .any(|group| section.eq_ignore_ascii_case(group))
}

pub(crate) fn is_lineb_field(name: &str) -> bool {
    name == "gpridge.bandExtensions.maxInnerIterations"
        || name
            .split_once('.')
            .is_some_and(|(group, _)| LINEB_GROUPS.contains(&group))
}

fn lineb_names(cat: &Catalog) -> LinebNames<'_> {
    let mut names = BTreeMap::new();
    for spec in &cat.params {
        let Some((group, key)) = spec.key.split_once('.') else {
            continue;
        };
        if !is_lineb_field(&spec.key) {
            continue;
        }
        names.insert(
            (group.to_ascii_lowercase(), key.to_ascii_lowercase()),
            (spec, None),
        );
        for alias in &spec.aliases {
            if alias.format == "ini" {
                names.insert(
                    (
                        alias.section.to_ascii_lowercase(),
                        alias.key.to_ascii_lowercase(),
                    ),
                    (spec, Some(alias)),
                );
            }
        }
    }
    names
}

/// What a value gives to the LI-NEB and GP parameters. The host owns the other sections.
fn lineb_assignment(names: &LinebNames, entry: &Entry) -> Result<Option<Assignment>, Error> {
    let name = (
        entry.section.to_ascii_lowercase(),
        entry.key.to_ascii_lowercase(),
    );
    match names.get(&name) {
        Some(&(spec, alias)) => entry.assigned(spec, alias),
        None if is_lineb_section(entry.section) => {
            Err(unknown(entry.path, entry.line, entry.name()))
        }
        None => Ok(None),
    }
}

/// How a message names a key of a section.
fn named(section: &str, key: &str) -> String {
    format!("[{section}] {key}")
}

fn unknown(path: &str, line: u32, name: impl Into<String>) -> Error {
    Error::located(path, line, 1, name, "unknown parameter")
}

pub fn parse_toml(text: &str, path: &str) -> Result<Vec<Assignment>, Error> {
    let cat = catalog()?;
    let parsed: Toml = toml::from_str(text).map_err(|err| {
        let line = match err.span() {
            Some(span) => line_of_offset(text, span.start),
            None => 1,
        };
        Error::located(path, line, 1, "", err.to_string())
    })?;
    let mut out = Vec::new();
    walk(&parsed, "", text, path, cat, &mut out)?;
    Ok(out)
}

/// Where and why a text cannot be read as JSON.
fn json_error(path: &str, err: &serde_json::Error) -> Error {
    Error::located(
        path,
        err.line() as u32,
        err.column() as u32,
        "",
        err.to_string(),
    )
}

pub fn parse_json(text: &str, path: &str) -> Result<Vec<Assignment>, Error> {
    let cat = catalog()?;
    let parsed: Json = serde_json::from_str(text).map_err(|err| json_error(path, &err))?;
    let mut out = Vec::new();
    walk(&parsed, "", text, path, cat, &mut out)?;
    Ok(out)
}

pub fn parse_env_pairs<'a, I>(pairs: I) -> Result<Vec<Assignment>, Error>
where
    I: IntoIterator<Item = (&'a str, &'a str)>,
{
    let cat = catalog()?;
    let wanted: BTreeMap<String, &ParamSpec> = cat
        .params
        .iter()
        .map(|spec| (Catalog::env_name(&spec.key), spec))
        .collect();
    let mut out = Vec::new();
    for (name, raw) in pairs {
        if let Some(spec) = wanted.get(name) {
            let origin = format!("ENV:{name}");
            out.push(Assignment::checked(
                spec,
                &parse_scalar(raw),
                &origin,
                1,
                name,
            )?);
        }
    }
    Ok(out)
}

/// Reads `KEY=VALUE` as it stands on a command line. `via` is the word that it belongs
/// to there.
pub fn parse_pair(text: &str, via: &str) -> Result<(String, ParamValue), Error> {
    let Some((key, raw)) = text.split_once('=') else {
        return Err(Error::located("CLI", 1, 1, via, "expected key=value"));
    };
    Ok((key.to_string(), parse_scalar(raw)))
}

pub fn parse_cli(args: &[String]) -> Result<Vec<Assignment>, Error> {
    let cat = catalog()?;
    let mut out = Vec::new();
    let mut index = 0;
    while index < args.len() {
        let arg = &args[index];
        if arg == "--set" {
            let pair = args.get(index + 1).map_or("", String::as_str);
            let (key, value) = parse_pair(pair, arg)?;
            out.push(assign_canonical(cat, &key, value, "CLI:--set")?);
            index += 2;
            continue;
        }
        if arg == "--profile"
            || arg == "--config"
            || arg == "--ini"
            || arg == "--toml"
            || arg == "--repro"
            || arg == "--trusted"
            || arg == "--lock"
            || arg == "--sbom"
        {
            index += 2;
            continue;
        }
        if let Some(keys) = cat.cli_index.get(arg) {
            let (raw, consumed) = if args
                .get(index + 1)
                .is_some_and(|next| !next.starts_with("--"))
            {
                (args[index + 1].clone(), 2)
            } else {
                ("true".to_string(), 1)
            };
            let parsed = parse_scalar(&raw);
            for key in keys {
                let Some(spec) = cat.get(key) else {
                    continue;
                };
                let transformed = apply_flag_transform(spec, arg, parsed.clone())?;
                if matches!(transformed, ParamValue::Unset) {
                    continue;
                }
                let origin = format!("CLI:{arg}");
                out.push(Assignment::checked(spec, &transformed, &origin, 1, arg)?);
            }
            index += consumed;
            continue;
        }
        if arg.starts_with("--") {
            return Err(Error::located("CLI", 1, 1, arg, "unknown flag"));
        }
        index += 1;
    }
    Ok(out)
}

/// A value in a configuration text, with its section, its key and its place there.
struct Entry<'a> {
    section: &'a str,
    key: &'a str,
    value: ParamValue,
    path: &'a str,
    line: u32,
}

impl Entry<'_> {
    fn name(&self) -> String {
        named(self.section, self.key)
    }

    fn origin(&self) -> String {
        format!("{}:{}", self.path, self.line)
    }

    /// What it gives to a parameter, which the text can call by an `alias`. Nothing if
    /// the value means that the parameter stays unset.
    fn assigned(
        &self,
        spec: &ParamSpec,
        alias: Option<&Alias>,
    ) -> Result<Option<Assignment>, Error> {
        let mut value = self.value.clone();
        if let Some(alias) = alias {
            value = apply_named_transform(alias, value, self.path, self.line, self.key)?;
        }
        if value == ParamValue::Unset {
            return Ok(None);
        }
        let mut hit = Assignment::checked(spec, &value, &self.origin(), self.line, self.key)?;
        hit.via = self.name();
        if let Some(alias) = alias {
            hit.deprecated |= alias.deprecated;
            if !alias.deprecation_note.is_empty() {
                hit.deprecation_note.clone_from(&alias.deprecation_note);
            }
        }
        Ok(Some(hit))
    }
}

/// What a value gives to the parameters that its name in this format stands for.
fn assignments(cat: &Catalog, format: &str, entry: &Entry) -> Result<Vec<Assignment>, Error> {
    let &Entry {
        section, key, line, ..
    } = entry;
    let (origin, via) = (entry.origin(), entry.name());
    let formats: &[&str] = if format == "json" {
        &["json", "toml", "ini", "yaml"]
    } else {
        &[format]
    };
    for &format in formats {
        if let Some(hit) = indexed_alias(cat, format, section, key) {
            let hits = hit.targets.iter().map(|target| {
                let spec = cat
                    .get(target)
                    .ok_or_else(|| Error::message(format!("missing spec {target}")))?;
                let alias = spec.aliases.iter().find(|item| {
                    item.format == format && item.section == hit.section && item.key == hit.key
                });
                entry.assigned(spec, alias)
            });
            return hits.filter_map(Result::transpose).collect();
        }
        if let Some(suffix) = indexed_refine(cat, format, section, key) {
            let pending = format!("refine.pending.{suffix}");
            return Ok(vec![Assignment {
                refine_suffix: Some(suffix.clone()),
                ..Assignment::plain(&pending, entry.value.clone(), &origin, line, &via)
            }]);
        }
    }
    let canonical = join_key(section, key);
    let value = entry.value.clone();
    let hit = if cat.get(&canonical).is_some() {
        assign_at(cat, &canonical, value, &origin, line, &via)?
    } else if let Some(extension) = extension_key(section, key) {
        Assignment::plain(&extension, value, &origin, line, &via)
    } else {
        return Err(unknown(entry.path, line, via));
    };
    Ok(vec![hit])
}

fn assign_canonical(
    cat: &Catalog,
    key: &str,
    value: ParamValue,
    origin: &str,
) -> Result<Assignment, Error> {
    if cat.get(key).is_some() || is_extension_key(key) {
        return assign_at(cat, key, value, origin, 1, key);
    }
    Err(unknown("CLI", 1, key))
}

/// The assignment of a value to a canonical key, with the checks and the messages
/// that the value gets in a file. `path` and `line` say where it stands. `Unset`
/// has no type to check. [`crate::apply_change`] takes the assignments.
pub fn assign_key(
    key: &str,
    value: ParamValue,
    path: &str,
    line: u32,
) -> Result<Assignment, Error> {
    let cat = catalog()?;
    let via = match key.rsplit_once('.') {
        Some((section, name)) => named(section, name),
        None => named("", key),
    };
    let known = cat.get(key).is_some() || is_extension_key(key);
    if !known {
        return Err(unknown(path, line, via));
    }
    let origin = format!("{path}:{line}");
    if value == ParamValue::Unset {
        return Ok(Assignment::plain(key, value, &origin, line, &via));
    }
    assign_at(cat, key, value, &origin, line, &via)
}

/// The assignment that [`crate::apply_edit`] makes for `origin`.
pub(crate) fn assign_edit(key: &str, value: ParamValue, origin: &str) -> Result<Assignment, Error> {
    let path = format!("edit:{origin}");
    let value = match catalog()?.get(key) {
        Some(spec) if value != ParamValue::Unset => coerce_for(spec, &value, &path, 0, key)?,
        _ => value,
    };
    let via = format!("ParamEdit {origin}");
    Ok(Assignment::plain(key, value, &path, 0, &via))
}

fn assign_at(
    cat: &Catalog,
    key: &str,
    value: ParamValue,
    origin: &str,
    line: u32,
    via: &str,
) -> Result<Assignment, Error> {
    match cat.get(key) {
        Some(spec) => Assignment::checked(spec, &value, origin, line, via),
        None if is_extension_key(key) => Ok(Assignment::plain(key, value, origin, line, via)),
        None => Err(unknown(origin, line, key)),
    }
}

fn extension_key(section: &str, key: &str) -> Option<String> {
    if section == "ext" {
        let mut parts = key.splitn(2, '.');
        let namespace = match parts.next() {
            Some(item) => item,
            None => "",
        };
        let name = match parts.next() {
            Some(item) => item,
            None => "",
        };
        if !namespace.is_empty() && !name.is_empty() {
            return Some(format!("ext.{namespace}.{name}"));
        }
    }
    if let Some(rest) = section.strip_prefix("ext.") {
        if !rest.is_empty() && !key.is_empty() && !key.contains('.') {
            return Some(format!("ext.{rest}.{key}"));
        }
    }
    None
}

pub(crate) fn is_extension_key(key: &str) -> bool {
    let mut parts = key.split('.');
    parts.next() == Some("ext")
        && parts.next().is_some_and(|ns| !ns.is_empty())
        && parts.next().is_some_and(|name| !name.is_empty())
        && parts.next().is_none()
}

pub fn apply_named_transform(
    alias: &Alias,
    value: ParamValue,
    path: &str,
    line: u32,
    key: &str,
) -> Result<ParamValue, Error> {
    apply_transform(&alias.transform, value)
        .map_err(|err| Error::located(path, line, 1, key, err.to_string()))
}

fn apply_flag_transform(
    spec: &crate::catalog::ParamSpec,
    flag: &str,
    value: ParamValue,
) -> Result<ParamValue, Error> {
    let explicit = match flag {
        "--idpp" => Some("bool_to_path_init_idpp"),
        "--sidpp" => Some("bool_to_path_init_sidpp"),
        "--geometric-spring" => Some("bool_to_geometric_spring"),
        "--spring-constant-min" | "--accept-tau-relative" => Some("negative_as_unset"),
        "--potential" => Some("eon_potential_selection"),
        "--nimages" => Some("total_from_intermediate_plus_2"),
        _ => None,
    };
    if let Some(name) = explicit {
        return apply_transform(name, value);
    }
    let mut transforms: Vec<&str> = spec
        .aliases
        .iter()
        .filter(|alias| !alias.transform.is_empty())
        .map(|alias| alias.transform.as_str())
        .collect();
    transforms.sort_unstable();
    transforms.dedup();
    if transforms.len() == 1 {
        apply_transform(transforms[0], value)
    } else {
        Ok(value)
    }
}

/// A flag in place of a name: `on` for true and `off` for false, or no value at all
/// where `off` is missing. A text is the name itself. `what` begins the refusal of
/// every other value.
fn flag_name(
    value: ParamValue,
    on: &str,
    off: Option<&str>,
    what: &str,
) -> Result<ParamValue, Error> {
    let name = |name: &str| ParamValue::Text(name.to_string());
    match value {
        ParamValue::Bool(true) => Ok(name(on)),
        ParamValue::Bool(false) => Ok(off.map_or(ParamValue::Unset, name)),
        ParamValue::Text(text) => Ok(ParamValue::Text(text)),
        other => Err(Error::message(format!("{what}, not {other}"))),
    }
}

pub fn apply_transform(name: &str, value: ParamValue) -> Result<ParamValue, Error> {
    if name.is_empty() {
        return Ok(value);
    }
    if name == "total_from_intermediate_plus_2" {
        let base = match &value {
            ParamValue::Int(number) => *number,
            ParamValue::Uint(number) => i64::try_from(*number)
                .map_err(|_| Error::message(format!("image count {number} is too large")))?,
            ParamValue::Float(number) => {
                if !number.is_finite() {
                    return Err(Error::message("image count must be finite"));
                }
                let whole = number.round();
                if (number - whole).abs() > crate::value::VALUE_AGREEMENT_ABS_TOLERANCE {
                    return Err(Error::message(format!(
                        "image count {number} is not an integer"
                    )));
                }
                whole as i64
            }
            ParamValue::Text(text) => {
                let parsed = parse_loose_number(text)?;
                return apply_transform(name, parsed);
            }
            other => return Err(Error::message(format!("image count cannot be {other}"))),
        };
        if base < 0 {
            return Err(Error::message(format!(
                "negative value `{base}` is not valid for an unsigned count"
            )));
        }
        let count = u64::try_from(base).map_err(|_| Error::message("image count does not fit"))?;
        return Ok(ParamValue::Uint(count + 2));
    }
    if name == "eon_potential_selection" {
        return eon_potential_selection(value);
    }
    let kind = "spring kind flag must be boolean or a spring kind";
    let flag = match name {
        "bool_to_spring_energy_weighted" => Some(("energyWeighted", Some("uniform"), kind)),
        "bool_to_spring_onsager" => Some(("onsagerMachlup", Some("uniform"), kind)),
        "bool_to_geometric_spring" => Some((
            "geometric",
            Some("uniform"),
            "geometric_spring must be boolean or spring kind",
        )),
        "bool_to_path_init_idpp" => {
            Some(("idpp", None, "idpp must be boolean or path init method"))
        }
        "bool_to_path_init_sidpp" => {
            Some(("sidpp", None, "sidpp must be boolean or path init method"))
        }
        "bool_to_torch_determinism" => Some((
            "deterministic",
            Some("fast"),
            "torch_determinism_strict must be boolean or determinism mode",
        )),
        _ => None,
    };
    if let Some((on, off, what)) = flag {
        return flag_name(value, on, off, what);
    }
    if name == "all_as_empty_int_list" {
        return match value {
            ParamValue::Text(text) if text.eq_ignore_ascii_case("all") => {
                Ok(ParamValue::IntList(Vec::new()))
            }
            other => Ok(other),
        };
    }
    if name == "negative_as_unset" {
        if value.is_negative_number() {
            return Ok(ParamValue::Unset);
        }
        return Ok(value);
    }
    if name == "bool_to_mmf_mode" {
        return match mmf_enabled(&value) {
            Some(true) => Ok(ParamValue::Text("inlinePeakImage".into())),
            Some(false) => Ok(ParamValue::Text("disabled".into())),
            None => Ok(value),
        };
    }
    if name == "auto_as_unset" {
        return match value {
            ParamValue::Text(text) if text.trim().eq_ignore_ascii_case("auto") => {
                Ok(ParamValue::Unset)
            }
            other => Ok(other),
        };
    }
    Err(Error::message(format!("unknown value transform `{name}`")))
}

fn mmf_enabled(value: &ParamValue) -> Option<bool> {
    match value {
        ParamValue::Bool(bit) => Some(*bit),
        ParamValue::Int(0) | ParamValue::Uint(0) => Some(false),
        ParamValue::Int(1) | ParamValue::Uint(1) => Some(true),
        ParamValue::Float(number) if number.is_finite() && *number == 0.0 => Some(false),
        ParamValue::Float(number) if number.is_finite() && *number == 1.0 => Some(true),
        ParamValue::Text(text) => match text.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => Some(true),
            "0" | "false" | "no" | "off" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

/// Map an eOn `[Potential] potential` / `[RgpotPot] backend` / `[oracle] potential`
/// token onto the potential union arm.
fn eon_potential_selection(value: ParamValue) -> Result<ParamValue, Error> {
    let ParamValue::Text(text) = value else {
        return Err(Error::message(format!(
            "potential selection must be a name, not {value}"
        )));
    };
    let folded = text.trim().to_ascii_lowercase();
    let arm = match folded.as_str() {
        "morse_pt" => "morse",
        "ext_pot" => "external",
        "nwchemc" => "nwchem",
        "cpmdc" | "opencpmd" => "cpmd",
        "lammpc" => "lammps",
        "orcac" => "orca",
        "qmcpackc" => "qmcpack",
        "mopacc" => "mopac",
        "eam_al" | "eam" | "eam_table" => "eamTable",
        "lj_cluster" => "lj",
        "muller_brown" => "mullerBrown",
        _ => return Ok(ParamValue::Text(text)),
    };
    Ok(ParamValue::Text(arm.to_string()))
}

fn coerce_for(
    spec: &crate::catalog::ParamSpec,
    value: &ParamValue,
    origin: &str,
    line: u32,
    via: &str,
) -> Result<ParamValue, Error> {
    if spec.key == "gpridge.bandExtensions.maxInnerIterations" {
        let value = value.to_string();
        if value == "conditionDriven" {
            return Ok(ParamValue::Text(value));
        }
        return value
            .parse::<u32>()
            .map(|cap| ParamValue::Uint(cap.into()))
            .map_err(|_| {
                Error::located(
                    origin_path(origin),
                    line,
                    1,
                    via,
                    "expected conditionDriven or a nonnegative 32-bit proposal iteration limit",
                )
            });
    }
    if matches!(spec.kind, crate::value::ScalarKind::Uint) && value.is_negative_number() {
        return Err(Error::located(
            origin_path(origin),
            line,
            1,
            via,
            format!("negative value `{value}` is not valid for an unsigned count"),
        ));
    }
    spec.kind
        .coerce(value)
        .map_err(|err| Error::located(origin_path(origin), line, 1, via, err.to_string()))
}

/// The path in an origin such as `job.toml:4`.
pub(crate) fn origin_path(origin: &str) -> &str {
    match origin.rsplit_once(':') {
        Some((path, tail)) if tail.chars().all(|ch| ch.is_ascii_digit()) => path,
        _ => origin,
    }
}

fn strip_ini_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_single = false;
    let mut in_double = false;
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'"' if !in_single => in_double = !in_double,
            b'\'' if !in_double => in_single = !in_single,
            b'#' | b';' if !in_single && !in_double => return &line[..index],
            _ => {}
        }
    }
    line
}

fn scalar_text(raw: &str) -> &str {
    let trimmed = raw.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return &trimmed[1..trimmed.len() - 1];
        }
    }
    trimmed
}

struct IndexedAlias<'a> {
    targets: &'a Vec<String>,
    section: &'a str,
    key: &'a str,
}

fn indexed_alias<'a>(
    cat: &'a Catalog,
    format: &str,
    section: &str,
    key: &str,
) -> Option<IndexedAlias<'a>> {
    let exact = (format.to_string(), section.to_string(), key.to_string());
    if let Some((index_key, targets)) = cat.alias_index.get_key_value(&exact) {
        return Some(IndexedAlias {
            targets,
            section: index_key.1.as_str(),
            key: index_key.2.as_str(),
        });
    }
    if format != "ini" {
        return None;
    }
    let mut best: Option<IndexedAlias<'a>> = None;
    for (index_key, targets) in &cat.alias_index {
        if index_key.0 == "ini"
            && index_key.1.eq_ignore_ascii_case(section)
            && index_key.2.eq_ignore_ascii_case(key)
        {
            let candidate = IndexedAlias {
                targets,
                section: index_key.1.as_str(),
                key: index_key.2.as_str(),
            };
            let take = match &best {
                None => true,
                Some(prev) => (candidate.section, candidate.key) < (prev.section, prev.key),
            };
            if take {
                best = Some(candidate);
            }
        }
    }
    best
}

fn indexed_refine<'a>(
    cat: &'a Catalog,
    format: &str,
    section: &str,
    key: &str,
) -> Option<&'a String> {
    if let Some((_, suffix)) = cat
        .refine_aliases
        .iter()
        .find(|(alias, _)| alias.format == format && alias.section == section && alias.key == key)
    {
        return Some(suffix);
    }
    if format != "ini" {
        return None;
    }
    cat.refine_aliases
        .iter()
        .find(|(alias, _)| {
            alias.format == "ini"
                && alias.section.eq_ignore_ascii_case(section)
                && alias.key.eq_ignore_ascii_case(key)
        })
        .map(|(_, suffix)| suffix)
}

/// Text fields keep the literal token. `parse_scalar` would turn `0005` into
/// a number and `yes` into a bool, which corrupts paths and identifiers.
fn ini_text_literal(cat: &Catalog, section: &str, key: &str) -> bool {
    let aliased =
        { indexed_alias(cat, "ini", section, key).and_then(|hit| hit.targets.first().cloned()) };
    let spec = aliased
        .as_deref()
        .and_then(|target| cat.get(target))
        .or_else(|| cat.get(&format!("{section}.{key}")));
    spec.is_some_and(|spec| matches!(spec.kind, crate::value::ScalarKind::Text))
}

fn parse_scalar(raw: &str) -> ParamValue {
    let trimmed = scalar_text(raw);
    match trimmed.to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" => return ParamValue::Bool(true),
        "false" | "no" | "off" => return ParamValue::Bool(false),
        _ => {}
    }
    if let Ok(value) = parse_loose_number(trimmed) {
        return value;
    }
    ParamValue::Text(trimmed.to_string())
}

/// A value of a document that nests tables, as TOML and JSON do.
trait Node: Display + Sized {
    const FORMAT: &'static str;

    /// The members of a table, or nothing for another value.
    fn members(&self) -> Option<impl Iterator<Item = (&String, &Self)>>;

    /// The items of an array, or nothing for another value.
    fn items(&self) -> Option<&[Self]>;

    /// A truth value, a number or a text, or nothing for another value.
    fn leaf(&self) -> Option<ParamValue>;
}

impl Node for Toml {
    const FORMAT: &'static str = "toml";

    fn members(&self) -> Option<impl Iterator<Item = (&String, &Self)>> {
        self.as_table().map(|table| table.iter())
    }

    fn items(&self) -> Option<&[Self]> {
        self.as_array().map(Vec::as_slice)
    }

    fn leaf(&self) -> Option<ParamValue> {
        Some(match self {
            Self::Boolean(bit) => ParamValue::Bool(*bit),
            Self::Integer(number) => ParamValue::Int(*number),
            Self::Float(number) => ParamValue::Float(*number),
            Self::String(text) => ParamValue::Text(text.clone()),
            Self::Datetime(_) | Self::Array(_) | Self::Table(_) => return None,
        })
    }
}

impl Node for Json {
    const FORMAT: &'static str = "json";

    fn members(&self) -> Option<impl Iterator<Item = (&String, &Self)>> {
        self.as_object().map(|map| map.iter())
    }

    fn items(&self) -> Option<&[Self]> {
        self.as_array().map(Vec::as_slice)
    }

    fn leaf(&self) -> Option<ParamValue> {
        Some(match self {
            Self::Bool(bit) => ParamValue::Bool(*bit),
            Self::Number(number) => match number.as_i64() {
                Some(integer) => ParamValue::Int(integer),
                None => ParamValue::Float(number.as_f64()?),
            },
            Self::String(text) => ParamValue::Text(text.clone()),
            Self::Null | Self::Array(_) | Self::Object(_) => return None,
        })
    }
}

/// Collects the assignments of a document. The names of nested tables make the section.
fn walk<N: Node>(
    node: &N,
    section: &str,
    text: &str,
    path: &str,
    cat: &Catalog,
    out: &mut Vec<Assignment>,
) -> Result<(), Error> {
    for (key, child) in node.members().into_iter().flatten() {
        if child.members().is_some() {
            walk(child, &join_key(section, key), text, path, cat, out)?;
        } else {
            let entry = Entry {
                section,
                key,
                value: scalar(child),
                path,
                line: line_of_key(text, key),
            };
            out.extend(assignments(cat, N::FORMAT, &entry)?);
        }
    }
    Ok(())
}

/// The value of a parameter. What has no type of its own keeps the text of the document.
fn scalar<N: Node>(node: &N) -> ParamValue {
    node.leaf()
        .or_else(|| node.items().and_then(list))
        .unwrap_or_else(|| ParamValue::Text(node.to_string()))
}

/// The items as one list, if all of them are whole numbers, numbers or texts.
fn list<N: Node>(items: &[N]) -> Option<ParamValue> {
    let leaves: Vec<ParamValue> = items.iter().map(N::leaf).collect::<Option<_>>()?;
    let whole = leaves.iter().map(|leaf| match leaf {
        ParamValue::Int(number) => Some(*number),
        _ => None,
    });
    if let Some(numbers) = whole.collect() {
        return Some(ParamValue::IntList(numbers));
    }
    let real = leaves.iter().map(|leaf| match leaf {
        ParamValue::Int(number) => Some(*number as f64),
        ParamValue::Float(number) => Some(*number),
        _ => None,
    });
    if let Some(numbers) = real.collect() {
        return Some(ParamValue::FloatList(numbers));
    }
    let texts = leaves.into_iter().map(|leaf| match leaf {
        ParamValue::Text(text) => Some(text),
        _ => None,
    });
    texts.collect::<Option<_>>().map(ParamValue::TextList)
}

fn line_of_key(text: &str, key: &str) -> u32 {
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix(key) {
            let rest = rest.trim_start();
            if rest.starts_with('=') || rest.starts_with(':') {
                return (index + 1) as u32;
            }
        }
    }
    1
}

fn line_of_offset(text: &str, offset: usize) -> u32 {
    text[..offset.min(text.len())]
        .bytes()
        .filter(|byte| *byte == b'\n')
        .count() as u32
        + 1
}

#[cfg(test)]
mod tests {
    use super::{parse_ini, parse_json, parse_toml};
    use crate::value::ParamValue;

    fn ini(text: &str) -> Vec<(String, ParamValue)> {
        parse_ini(text, "client.ini")
            .expect("ini")
            .into_iter()
            .map(|item| (item.key, item.value))
            .collect()
    }

    fn has(rows: &[(String, ParamValue)], key: &str, value: ParamValue) -> bool {
        rows.iter()
            .any(|(got_key, got_value)| got_key == key && got_value == &value)
    }

    #[test]
    fn debug_movie_keys_and_bool_spellings() {
        let rows = ini("\
[Debug]
write_movies = yes
write_movies_interval = 5
keep_all_result_files = 0
register_extra_results = no
use_mean_time = 1
");
        assert!(has(&rows, "debug.writeMovies", ParamValue::Bool(true)));
        assert!(has(&rows, "debug.writeMoviesInterval", ParamValue::Uint(5)));
        assert!(has(
            &rows,
            "debug.keepAllResultFiles",
            ParamValue::Bool(false)
        ));
        assert!(has(
            &rows,
            "debug.registerExtraResults",
            ParamValue::Bool(false)
        ));
        assert!(has(&rows, "debug.useMeanTime", ParamValue::Bool(true)));
    }

    #[test]
    fn ini_comments_case_quotes_and_empty_values() {
        let rows = ini("\
[debug] # folded section
Write_Movies = true ; trailing
write_movies_interval =
[Prefactor]
configuration = \"reactant # kept\"
");
        assert!(has(&rows, "debug.writeMovies", ParamValue::Bool(true)));
        assert!(!rows
            .iter()
            .any(|(key, _)| key == "debug.writeMoviesInterval"));
        assert!(has(
            &rows,
            "prefactor.configurationKind",
            ParamValue::Text("reactant # kept".into())
        ));
        let empty = ini("[Prefactor]\nconfiguration = \"\"\n");
        assert!(has(
            &empty,
            "prefactor.configurationKind",
            ParamValue::Text(String::new())
        ));
    }

    #[test]
    fn representative_eon_sections_resolve() {
        let rows = ini("\
[TAD]
low_temperature = 250
confidence = 0.01
[Basin Hopping]
target_ratio = 0.4
steps = 3
[Nudged Elastic Band]
energy_weighted = true
onsager_machlup = false
solid_state = 1
minimize_endpoints = 0
[Hessian]
phva_atoms = All
[Saddle Search]
max_iterations = 12
");
        assert!(has(&rows, "tad.lowTemperatureK", ParamValue::Float(250.0)));
        assert!(has(&rows, "tad.deltaConfidence", ParamValue::Float(0.01)));
        assert!(has(
            &rows,
            "basinHopping.targetAcceptRatio",
            ParamValue::Float(0.4)
        ));
        assert!(has(&rows, "basinHopping.steps", ParamValue::Uint(3)));
        assert!(has(
            &rows,
            "band.spring.kind",
            ParamValue::Text("energyWeighted".into())
        ));
        assert!(has(
            &rows,
            "band.spring.kind",
            ParamValue::Text("uniform".into())
        ));
        assert!(has(
            &rows,
            "band.solidState.enabled",
            ParamValue::Bool(true)
        ));
        assert!(has(
            &rows,
            "band.minimizeEndpoints",
            ParamValue::Bool(false)
        ));
        assert!(has(
            &rows,
            "hessian.atomList",
            ParamValue::IntList(Vec::new())
        ));
        assert!(has(
            &rows,
            "saddleSearch.convergence.maxIterations",
            ParamValue::Uint(12)
        ));
    }

    #[test]
    fn duplicate_ini_keys_stay_in_order() {
        let rows = ini("[Debug]\nwrite_movies = false\nwrite_movies = true\n");
        let values: Vec<_> = rows
            .iter()
            .filter(|(key, _)| key == "debug.writeMovies")
            .map(|(_, value)| value.clone())
            .collect();
        assert_eq!(
            values,
            vec![ParamValue::Bool(false), ParamValue::Bool(true)]
        );
    }

    #[test]
    fn toml_and_json_strings_stay_literal() {
        let toml_rows = parse_toml(
            "[run]\nreactant = \"yes\"\nproduct = \"0005\"\n",
            "job.toml",
        )
        .expect("toml");
        assert!(toml_rows.iter().any(|item| {
            item.key == "conIo.reactantPath" && item.value == ParamValue::Text("yes".into())
        }));
        assert!(toml_rows.iter().any(|item| {
            item.key == "conIo.productPath" && item.value == ParamValue::Text("0005".into())
        }));
        let json_rows = parse_json(
            "{\"run\":{\"reactant\":\"true\",\"product\":\"0005\"}}",
            "job.json",
        )
        .expect("json");
        assert!(json_rows.iter().any(|item| {
            item.key == "conIo.reactantPath" && item.value == ParamValue::Text("true".into())
        }));
        assert!(json_rows.iter().any(|item| {
            item.key == "conIo.productPath" && item.value == ParamValue::Text("0005".into())
        }));
    }
}
