// Copyright 2023--present rgconf developers

use crate::catalog::{catalog, Catalog, Mutability, ParamSpec};
use crate::edit::ParamEdit;
use crate::error::Error;
use crate::input::{self, Assignment, ConfigLayer, TextFormat};
use crate::units::gpridge_paper_force_ev_per_angstrom;
use crate::validate;
use crate::value::{ParamValue, ScalarKind};
use std::collections::BTreeMap;

const EON_DEFAULT_FORCE_EV_PER_ANGSTROM: f64 = 0.01;
const GPRIDGE_LEGACY_FORCE_EV_PER_ANGSTROM: f64 = 0.05;
const ASE_DROPIN_FORCE_EV_PER_ANGSTROM: f64 = 0.05;
const EW_K_MIN_FRACTION_OF_SPRING: f64 = 0.1;
const ZOOM_FORMULA_PASSES: usize = 8;
/// eOn `lineb_options_t.opt_tol` / `perp_tol` (feat/fixed-energy-lineb 904ad4f27).
const LINEB_EON_FORCE_TOL_SQRT_EV: f64 = 1e-3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    RgconfCanonical,
    EonLegacyIni,
    EonServerYaml,
    GpridgePaper,
    GpridgeLegacyToml,
    AseDropin,
}

impl Profile {
    pub fn parse(text: &str) -> Result<Self, Error> {
        match text {
            "rgconfCanonical" | "canonical" => Ok(Self::RgconfCanonical),
            "eonLegacyIni" | "eon-legacy-ini" => Ok(Self::EonLegacyIni),
            "eonServerYaml" | "eon-server-yaml" => Ok(Self::EonServerYaml),
            "gpridgePaper" | "gpridge-paper" => Ok(Self::GpridgePaper),
            "gpridgeLegacyToml" | "gpridge-legacy-toml" => Ok(Self::GpridgeLegacyToml),
            "aseDropin" | "ase-dropin" => Ok(Self::AseDropin),
            other => Err(Error::message(format!(
                "unknown compatibility profile `{other}`"
            ))),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::RgconfCanonical => "rgconfCanonical",
            Self::EonLegacyIni => "eonLegacyIni",
            Self::EonServerYaml => "eonServerYaml",
            Self::GpridgePaper => "gpridgePaper",
            Self::GpridgeLegacyToml => "gpridgeLegacyToml",
            Self::AseDropin => "aseDropin",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueStatus {
    DefaultValue,
    ProfileDefault,
    DerivedFromUnset,
    ExplicitlySet,
    LayeredOverride,
    DeprecatedAlias,
    MutatedMidRun,
}

impl ValueStatus {
    pub fn name(self) -> &'static str {
        match self {
            Self::DefaultValue => "defaultValue",
            Self::ProfileDefault => "profileDefault",
            Self::DerivedFromUnset => "derivedFromUnset",
            Self::ExplicitlySet => "explicitlySet",
            Self::LayeredOverride => "layeredOverride",
            Self::DeprecatedAlias => "deprecatedAlias",
            Self::MutatedMidRun => "mutatedMidRun",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ResolvedField {
    pub key: String,
    pub value: ParamValue,
    pub status: ValueStatus,
    pub layer: ConfigLayer,
    pub origin: String,
    pub line: u32,
    pub via: String,
    pub history: Vec<String>,
    /// Every value the field has had, the default first, with where it came from.
    pub layers: Vec<LayerValue>,
    pub doc: String,
    pub unit: String,
    pub mutability: Mutability,
    pub deprecated: bool,
    pub deprecation_note: String,
    pub type_name: String,
}

impl ResolvedField {
    /// Notes the value that the field has now, given by `layer`.
    fn note(&mut self, layer: ConfigLayer, value: &ParamValue) {
        self.history
            .push(format!("{} {} {}", layer.name(), self.via, value));
        self.layers.push(LayerValue {
            layer,
            origin: self.origin.clone(),
            value: value.clone(),
        });
    }
}

/// A value that a layer gave a field.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerValue {
    pub layer: ConfigLayer,
    pub origin: String,
    pub value: ParamValue,
}

#[derive(Debug, Clone)]
pub struct Resolution {
    pub profile: Profile,
    pub fields: BTreeMap<String, ResolvedField>,
    pub edits: Vec<ParamEdit>,
}

impl std::fmt::Display for Resolution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "profile {}", self.profile.name())?;
        for (key, field) in &self.fields {
            write!(f, "\n{key}={} {}", field.value, field.status.name())?;
        }
        Ok(())
    }
}

/// What a program outside of Rust gets of a resolution, as one text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// Lines of `key=value`, as [`Resolution`] displays itself.
    Lines,
    /// [`Resolution::values_json`].
    Values,
    /// [`Resolution::detailed_json`].
    Detailed,
    /// [`Resolution::lineb_values_json`].
    LinebValues,
}

impl Resolution {
    /// The resolution as the text that `view` names.
    pub fn show(&self, view: View) -> String {
        match view {
            View::Lines => self.to_string(),
            View::Values => self.values_json().to_string(),
            View::Detailed => self.detailed_json().to_string(),
            View::LinebValues => self.lineb_values_json().to_string(),
        }
    }

    /// Canonical parameters with their resolved scalar and list types.
    pub fn values_json(&self) -> serde_json::Value {
        self.selected_values_json(|_| true)
    }

    /// Canonical parameters with resolved value, provenance status, layer, origin, and mutability.
    pub fn detailed_json(&self) -> serde_json::Value {
        let fields: serde_json::Map<String, serde_json::Value> = self
            .fields
            .iter()
            .map(|(key, field)| {
                let detail = serde_json::json!({
                    "value": field.value.to_json(),
                    "status": field.status.name(),
                    "layer": field.layer.name(),
                    "origin": field.origin,
                    "via": field.via,
                    "unit": field.unit,
                    "mutability": field.mutability.name(),
                });
                (key.clone(), detail)
            })
            .collect();
        serde_json::json!({
            "profile": self.profile.name(),
            "fields": fields,
        })
    }

    /// Typed settings shared by LI-NEB hosts and standalone searches.
    pub fn lineb_values_json(&self) -> serde_json::Value {
        self.selected_values_json(input::is_lineb_field)
    }

    fn selected_values_json(&self, keep: impl Fn(&str) -> bool) -> serde_json::Value {
        self.fields
            .iter()
            .filter(|(key, _)| keep(key))
            .map(|(key, field)| (key.clone(), field.value.to_json()))
            .collect::<serde_json::Map<_, _>>()
            .into()
    }

    pub fn get(&self, key: &str) -> Option<&ResolvedField> {
        self.fields.get(key)
    }

    pub fn require(&self, key: &str) -> Result<&ResolvedField, Error> {
        self.fields
            .get(key)
            .ok_or_else(|| Error::message(format!("unknown parameter `{key}`")))
    }
}

#[derive(Debug, Clone)]
pub struct Resolver {
    profile: Profile,
    layers: BTreeMap<ConfigLayer, Vec<Assignment>>,
}

impl Resolver {
    pub fn new(profile: Profile) -> Self {
        Self {
            profile,
            layers: BTreeMap::new(),
        }
    }

    pub fn profile(&self) -> Profile {
        self.profile
    }

    pub fn merge_ini(&mut self, layer: ConfigLayer, text: &str, path: &str) -> Result<(), Error> {
        self.absorb(layer, input::parse_ini(text, path)?)
    }

    pub fn merge_toml(&mut self, layer: ConfigLayer, text: &str, path: &str) -> Result<(), Error> {
        self.absorb(layer, input::parse_toml(text, path)?)
    }

    pub fn merge_json(&mut self, layer: ConfigLayer, text: &str, path: &str) -> Result<(), Error> {
        self.absorb(layer, input::parse_json(text, path)?)
    }

    pub fn merge_env<'a, I>(&mut self, pairs: I) -> Result<(), Error>
    where
        I: IntoIterator<Item = (&'a str, &'a str)>,
    {
        self.absorb(ConfigLayer::EnvironmentVar, input::parse_env_pairs(pairs)?)
    }

    pub fn merge_args(&mut self, args: &[String]) -> Result<(), Error> {
        self.absorb(ConfigLayer::CliFlag, input::parse_cli(args)?)
    }

    pub fn merge_assignments(
        &mut self,
        layer: ConfigLayer,
        hits: Vec<Assignment>,
    ) -> Result<(), Error> {
        self.absorb(layer, hits)
    }

    fn absorb(&mut self, layer: ConfigLayer, incoming: Vec<Assignment>) -> Result<(), Error> {
        let profile = self.profile;
        let bucket = self.layers.entry(layer).or_default();
        for item in incoming {
            if let Some(pos) = bucket.iter().position(|have| have.key == item.key) {
                let previous = &bucket[pos];
                if !previous.value.agrees(&item.value) {
                    if let Some(next_wins) =
                        legacy_toml_precedence(profile, &item.key, &previous.via, &item.via)
                    {
                        if next_wins {
                            bucket[pos] = item;
                        }
                        continue;
                    }
                    return Err(contradiction(
                        &item.key,
                        (&previous.value, &previous.via),
                        (&item.value, &item.via),
                    ));
                }
            }
            bucket.push(item);
        }
        Ok(())
    }

    pub fn apply_assignment(resolution: &mut Resolution, hit: &Assignment) -> Result<(), Error> {
        Self::apply_assignments(resolution, std::slice::from_ref(hit)).map(|_| ())
    }

    /// Applies live edits together. Gives the fields as they were before.
    pub(crate) fn apply_assignments(
        resolution: &mut Resolution,
        hits: &[Assignment],
    ) -> Result<BTreeMap<String, ResolvedField>, Error> {
        let backup = resolution.fields.clone();
        // Live edits must refresh derived fields before validation, then restore
        // every field if the new state is rejected.
        let applied = hits
            .iter()
            .try_for_each(|hit| apply_live(&mut resolution.fields, hit))
            .and_then(|()| apply_formulas(&mut resolution.fields, resolution.profile))
            .and_then(|()| validate::validate_for_profile(&resolution.fields, resolution.profile));
        if let Err(err) = applied {
            resolution.fields = backup;
            return Err(err);
        }
        Ok(backup)
    }

    pub fn resolve(&self) -> Result<Resolution, Error> {
        let cat = catalog()?;
        let mut fields = BTreeMap::new();
        for spec in &cat.params {
            fields.insert(spec.key.clone(), field_from_spec(spec));
        }
        for (layer, hits) in &self.layers {
            for hit in hits {
                if hit.refine_suffix.is_some() {
                    continue;
                }
                apply_user(&mut fields, *layer, hit)?;
            }
        }
        apply_refine(&mut fields, &self.layers, self.profile)?;
        apply_formulas(&mut fields, self.profile)?;
        validate::validate_for_profile(&fields, self.profile)?;
        Ok(Resolution {
            profile: self.profile,
            fields,
            edits: Vec::new(),
        })
    }
}

/// Resolves the configuration file of a job below the flags of its command line. The
/// bindings for C and Python offer nothing else for a text, and `path` names the file
/// in their messages.
pub fn resolve_text(
    profile: &str,
    format: TextFormat,
    text: &str,
    path: &str,
    args: &[String],
) -> Result<Resolution, Error> {
    let mut resolver = Resolver::new(Profile::parse(profile)?);
    resolver.merge_assignments(ConfigLayer::JobConfigFile, format.parse(text, path)?)?;
    resolver.merge_args(args)?;
    resolver.resolve()
}

/// The parameters of the profile with this name, before a file or a flag changes them.
pub fn profile_defaults(profile: &str) -> Result<Resolution, Error> {
    Resolver::new(Profile::parse(profile)?).resolve()
}

fn legacy_toml_precedence(
    profile: Profile,
    key: &str,
    prev_via: &str,
    next_via: &str,
) -> Option<bool> {
    if profile != Profile::GpridgeLegacyToml {
        return None;
    }
    if matches!(
        key,
        "band.convergence.maxIterations"
            | "band.optimizer.convergence.maxIterations"
            | "band.convergence.forceToleranceEvPerAngstrom"
            | "band.optimizer.convergence.forceToleranceEvPerAngstrom"
    ) {
        let prev_run = prev_via.starts_with("[run]");
        let next_run = next_via.starts_with("[run]");
        if next_run && !prev_run {
            return Some(true);
        }
        if prev_run && !next_run {
            return Some(false);
        }
    }
    if key == "band.pathInit.method" {
        let prev_sidpp = prev_via.contains("sidpp");
        let next_sidpp = next_via.contains("sidpp");
        let prev_idpp = prev_via.contains("idpp") && !prev_sidpp;
        let next_idpp = next_via.contains("idpp") && !next_sidpp;
        if next_sidpp && prev_idpp {
            return Some(true);
        }
        if prev_sidpp && next_idpp {
            return Some(false);
        }
    }
    None
}

fn field_from_spec(spec: &ParamSpec) -> ResolvedField {
    ResolvedField {
        key: spec.key.clone(),
        value: spec.default_value.clone(),
        status: ValueStatus::DefaultValue,
        layer: ConfigLayer::SchemaDefault,
        origin: format!("schema:{}", spec.source_line),
        line: spec.source_line,
        via: "schema default".to_string(),
        history: vec![format!("schemaDefault schema {}", spec.default_value)],
        layers: vec![LayerValue {
            layer: ConfigLayer::SchemaDefault,
            origin: format!("schema:{}", spec.source_line),
            value: spec.default_value.clone(),
        }],
        doc: spec.doc.clone(),
        unit: spec.unit.clone(),
        mutability: spec.mutability,
        deprecated: spec.deprecated,
        deprecation_note: spec.deprecation_reason.clone(),
        type_name: spec.type_name.clone(),
    }
}

/// The refusal of a second value for one parameter: each value with where it stands.
pub(crate) fn contradiction(
    key: &str,
    first: (&ParamValue, &str),
    second: (&ParamValue, &str),
) -> Error {
    Error::message(format!(
        "contradictory values for `{key}`: `{}` from {} and `{}` from {}",
        first.0, first.1, second.0, second.1
    ))
}

/// Applies one edit of a run. `Unset` takes the field back to its default, from
/// where the formulas find its value again.
fn apply_live(fields: &mut BTreeMap<String, ResolvedField>, hit: &Assignment) -> Result<(), Error> {
    let layer = ConfigLayer::LiveRuntimeEdit;
    if hit.value != ParamValue::Unset {
        apply_user(fields, layer, hit)?;
        if let Some(field) = fields.get_mut(&hit.key) {
            field.status = ValueStatus::MutatedMidRun;
        }
        return Ok(());
    }
    let (Some(field), Some(spec)) = (fields.get_mut(&hit.key), catalog()?.get(&hit.key)) else {
        fields.remove(&hit.key);
        return Ok(());
    };
    let (history, layers) = (
        std::mem::take(&mut field.history),
        std::mem::take(&mut field.layers),
    );
    *field = field_from_spec(spec);
    field.history = history;
    field.layers = layers;
    field
        .history
        .push(format!("{} {} unset", layer.name(), hit.via));
    field.layers.push(LayerValue {
        layer,
        origin: hit.origin.clone(),
        value: ParamValue::Unset,
    });
    Ok(())
}

fn apply_user(
    fields: &mut BTreeMap<String, ResolvedField>,
    layer: ConfigLayer,
    hit: &Assignment,
) -> Result<(), Error> {
    if !fields.contains_key(&hit.key) {
        if !hit.key.starts_with("ext.") {
            return Err(Error::message(format!("unknown parameter `{}`", hit.key)));
        }
        fields.insert(hit.key.clone(), extension_field(hit));
    }
    let field = fields
        .get_mut(&hit.key)
        .ok_or_else(|| Error::message(format!("missing field {}", hit.key)))?;
    // Refine aliases are applied after direct assignments. A later, lower
    // layer must not clobber a value a higher layer already won.
    if is_user(field.status) && layer < field.layer {
        return Ok(());
    }
    if field.layer == layer && is_user(field.status) && layer != ConfigLayer::LiveRuntimeEdit {
        if !field.value.agrees(&hit.value) {
            return Err(contradiction(
                &hit.key,
                (&field.value, &field.via),
                (&hit.value, &hit.via),
            ));
        }
        field
            .history
            .push(format!("{} {} {}", layer.name(), hit.via, hit.value));
        field.layers.push(LayerValue {
            layer,
            origin: hit.origin.clone(),
            value: hit.value.clone(),
        });
        field.via = format!("{}, {}", field.via, hit.via);
        if hit.deprecated {
            field.status = ValueStatus::DeprecatedAlias;
            field.deprecated = true;
            field.deprecation_note = hit.deprecation_note.clone();
        }
        return Ok(());
    }
    let had_user = is_user(field.status);
    field.value = hit.value.clone();
    field.layer = layer;
    field.origin = hit.origin.clone();
    field.line = hit.line;
    field.via = hit.via.clone();
    field.status = if hit.deprecated {
        ValueStatus::DeprecatedAlias
    } else if had_user {
        ValueStatus::LayeredOverride
    } else {
        ValueStatus::ExplicitlySet
    };
    if hit.deprecated {
        field.deprecated = true;
        if !hit.deprecation_note.is_empty() {
            field.deprecation_note = hit.deprecation_note.clone();
        }
    }
    field.note(layer, &hit.value);
    Ok(())
}

fn extension_field(hit: &Assignment) -> ResolvedField {
    ResolvedField {
        key: hit.key.clone(),
        value: hit.value.clone(),
        status: ValueStatus::DefaultValue,
        layer: ConfigLayer::SchemaDefault,
        origin: hit.origin.clone(),
        line: hit.line,
        via: hit.via.clone(),
        history: Vec::new(),
        layers: Vec::new(),
        doc: "third party extension".to_string(),
        unit: String::new(),
        mutability: Mutability::MutableLive,
        deprecated: false,
        deprecation_note: String::new(),
        type_name: "extension".to_string(),
    }
}

fn apply_refine(
    fields: &mut BTreeMap<String, ResolvedField>,
    layers: &BTreeMap<ConfigLayer, Vec<Assignment>>,
    profile: Profile,
) -> Result<(), Error> {
    let job = effective_job(fields, profile);
    let prefix = handoff_prefix(&job);
    for (layer, hits) in layers {
        for hit in hits {
            let Some(suffix) = &hit.refine_suffix else {
                continue;
            };
            if suffix == "secondaryMethod" && hit.value.to_string() == "none" {
                let mut disabled = hit.clone();
                disabled.key = format!("{prefix}.enabled");
                disabled.value = ParamValue::Bool(false);
                disabled.refine_suffix = None;
                apply_user(fields, *layer, &disabled)?;
                continue;
            }
            let mut routed = hit.clone();
            routed.key = format!("{prefix}.{suffix}");
            routed.refine_suffix = None;
            apply_user(fields, *layer, &routed)?;
            if suffix == "secondaryMethod" {
                let enabled_key = format!("{prefix}.enabled");
                if fields
                    .get(&enabled_key)
                    .is_some_and(|field| !is_user(field.status))
                {
                    let mut enabled = hit.clone();
                    enabled.key = enabled_key;
                    enabled.value = ParamValue::Bool(true);
                    enabled.refine_suffix = None;
                    enabled.via = format!("{} (enables handoff)", hit.via);
                    apply_user(fields, *layer, &enabled)?;
                }
            }
        }
    }
    Ok(())
}

fn apply_formulas(
    fields: &mut BTreeMap<String, ResolvedField>,
    profile: Profile,
) -> Result<(), Error> {
    let cat = catalog()?;
    let keys: Vec<String> = fields.keys().cloned().collect();
    for _ in 0..ZOOM_FORMULA_PASSES {
        let mut changed = false;
        for key in &keys {
            let user = fields.get(key).is_some_and(|field| is_user(field.status));
            if user {
                continue;
            }
            let function = cat
                .get(key)
                .map(|spec| spec.resolver_function.clone())
                .unwrap_or_else(String::new);
            if let Some((value, status, origin)) = formula(key, &function, fields, profile) {
                let field = fields
                    .get_mut(key)
                    .ok_or_else(|| Error::message(format!("missing {key}")))?;
                if field.value.agrees(&value) && field.status == status && field.origin == origin {
                    continue;
                }
                field.value = value;
                field.status = status;
                field.layer = if status == ValueStatus::ProfileDefault {
                    ConfigLayer::CompatibilityProfile
                } else {
                    ConfigLayer::SchemaDefault
                };
                field.origin = origin.clone();
                field.via = origin;
                let (layer, value) = (field.layer, field.value.clone());
                field.note(layer, &value);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    Ok(())
}

fn formula(
    key: &str,
    function: &str,
    fields: &BTreeMap<String, ResolvedField>,
    profile: Profile,
) -> Option<(ParamValue, ValueStatus, String)> {
    match function {
        "resolve_force_norm_from_profile" => Some((
            ParamValue::Text(profile_norm(profile, key).to_string()),
            ValueStatus::ProfileDefault,
            format!("profile:{}", profile.name()),
        )),
        "resolve_force_tolerance_from_profile" => profile_force(profile, key, fields),
        "resolve_band_image_count_from_profile" if key == "band.imageCount" => {
            let count = match profile {
                Profile::GpridgePaper | Profile::GpridgeLegacyToml => 10,
                _ => 5,
            };
            Some((
                ParamValue::Uint(count),
                ValueStatus::ProfileDefault,
                format!("profile:{}", profile.name()),
            ))
        }
        "resolve_job_kind_from_profile" => {
            let job = if profile == Profile::EonServerYaml {
                "akmcProcessSearch"
            } else {
                "minimization"
            };
            Some((
                ParamValue::Text(job.to_string()),
                ValueStatus::ProfileDefault,
                format!("profile:{}", profile.name()),
            ))
        }
        "resolve_gp_model_profile" => {
            let model = if profile == Profile::GpridgeLegacyToml {
                "extended"
            } else {
                "gprdZbl"
            };
            Some((
                ParamValue::Text(model.to_string()),
                ValueStatus::ProfileDefault,
                format!("profile:{}", profile.name()),
            ))
        }
        "resolve_zoom_trigger_from_band_tolerance" => {
            let force = number_of(fields, "band.convergence.forceToleranceEvPerAngstrom")?;
            let multiplier = number_of(fields, "band.zoom.triggerForceMultiplier")?;
            Some((
                ParamValue::Float(multiplier * force),
                ValueStatus::DerivedFromUnset,
                "derived:resolve_zoom_trigger_from_band_tolerance".to_string(),
            ))
        }
        "resolve_ew_k_min_or_tenth_ceiling" => {
            let sibling = sibling_key(key, "ewKMinEvPerAngstrom2", "constantEvPerAngstrom2")?;
            let constant = number_of(fields, &sibling)?;
            Some((
                ParamValue::Float(EW_K_MIN_FRACTION_OF_SPRING * constant),
                ValueStatus::DerivedFromUnset,
                "derived:resolve_ew_k_min_or_tenth_ceiling".to_string(),
            ))
        }
        // eOn lineb_options_t opt_tol / perp_tol defaults (ParametersOptions.h).
        "resolve_lineb_opt_tol_eon_default" => Some((
            ParamValue::Float(LINEB_EON_FORCE_TOL_SQRT_EV),
            ValueStatus::DerivedFromUnset,
            "derived:eon.lineb_options_t.opt_tol".to_string(),
        )),
        "resolve_lineb_perp_tol_eon_default" => Some((
            ParamValue::Float(LINEB_EON_FORCE_TOL_SQRT_EV),
            ValueStatus::DerivedFromUnset,
            "derived:eon.lineb_options_t.perp_tol".to_string(),
        )),
        "resolve_ci_converged_only_from_profile" => {
            if matches!(profile, Profile::GpridgePaper | Profile::GpridgeLegacyToml) {
                Some((
                    ParamValue::Bool(true),
                    ValueStatus::ProfileDefault,
                    format!("profile:{}", profile.name()),
                ))
            } else {
                None
            }
        }
        "resolve_sidpp_alpha_from_profile" => {
            if matches!(profile, Profile::GpridgePaper | Profile::GpridgeLegacyToml) {
                Some((
                    ParamValue::Float(0.33),
                    ValueStatus::ProfileDefault,
                    format!("profile:{}", profile.name()),
                ))
            } else {
                None
            }
        }
        "resolve_max_iterations_from_profile" => {
            if matches!(profile, Profile::GpridgePaper | Profile::GpridgeLegacyToml)
                && key.starts_with("band.")
            {
                Some((
                    ParamValue::Uint(200),
                    ValueStatus::ProfileDefault,
                    format!("profile:{}", profile.name()),
                ))
            } else {
                None
            }
        }
        "resolve_max_move_from_profile" => {
            if matches!(profile, Profile::GpridgePaper | Profile::GpridgeLegacyToml)
                && key.starts_with("band.")
            {
                Some((
                    ParamValue::Float(0.1),
                    ValueStatus::ProfileDefault,
                    format!("profile:{}", profile.name()),
                ))
            } else {
                None
            }
        }
        "resolve_opt_method_from_profile" => {
            if matches!(profile, Profile::EonLegacyIni | Profile::EonServerYaml) {
                Some((
                    ParamValue::Text("cg".to_string()),
                    ValueStatus::ProfileDefault,
                    format!("profile:{}", profile.name()),
                ))
            } else {
                None
            }
        }
        "resolve_opt_backend_from_profile" => {
            if matches!(profile, Profile::EonLegacyIni | Profile::EonServerYaml) {
                Some((
                    ParamValue::Text("eonLegacy".to_string()),
                    ValueStatus::ProfileDefault,
                    format!("profile:{}", profile.name()),
                ))
            } else {
                None
            }
        }
        "resolve_hyperparameter_workflow_from_profile" => {
            if profile == Profile::GpridgeLegacyToml {
                Some((
                    ParamValue::Text("scg".to_string()),
                    ValueStatus::ProfileDefault,
                    format!("profile:{}", profile.name()),
                ))
            } else {
                None
            }
        }
        "resolve_minimization_offset_from_max_move" => {
            let max_move = number_of(fields, "optimizer.maxAtomMoveAngstrom")?;
            Some((
                ParamValue::Float(max_move),
                ValueStatus::DerivedFromUnset,
                "derived:optimizer.maxAtomMoveAngstrom".to_string(),
            ))
        }
        "resolve_metatomic_uncertainty_from_profile" => {
            if profile == Profile::GpridgeLegacyToml {
                Some((
                    ParamValue::Float(1.0),
                    ValueStatus::ProfileDefault,
                    format!("profile:{}", profile.name()),
                ))
            } else {
                None
            }
        }
        _ if key == "potential.plugin.pluginName" && profile == Profile::EonLegacyIni => {
            let arm = fields.get("potential.arm")?;
            if arm.value == ParamValue::Text("plugin".into())
                && via_lists(&arm.via, "[Potential] potential")
            {
                Some((
                    ParamValue::Text("nwchemc".into()),
                    ValueStatus::ProfileDefault,
                    "profile:eonLegacyIni".into(),
                ))
            } else {
                None
            }
        }
        _ if key == "potential.arm" => {
            let arm = if profile == Profile::EonServerYaml {
                "external"
            } else {
                "lj"
            };
            Some((
                ParamValue::Text(arm.to_string()),
                ValueStatus::ProfileDefault,
                format!("profile:{}", profile.name()),
            ))
        }
        _ => None,
    }
}

fn profile_force(
    profile: Profile,
    key: &str,
    fields: &BTreeMap<String, ResolvedField>,
) -> Option<(ParamValue, ValueStatus, String)> {
    if !key.ends_with("forceToleranceEvPerAngstrom")
        && !key.ends_with("forceThresholdEvPerAngstrom")
    {
        return None;
    }
    if key.starts_with("band.") && profile == Profile::EonLegacyIni {
        let inherited = fields
            .get("optimizer.convergence.forceToleranceEvPerAngstrom")?
            .value
            .clone();
        return Some((
            inherited,
            ValueStatus::DerivedFromUnset,
            "derived:optimizer.convergence.forceToleranceEvPerAngstrom".to_string(),
        ));
    }
    let value = match profile {
        Profile::GpridgePaper if key.starts_with("band.") => gpridge_paper_force_ev_per_angstrom(),
        Profile::GpridgeLegacyToml if key.starts_with("band.") => {
            GPRIDGE_LEGACY_FORCE_EV_PER_ANGSTROM
        }
        Profile::AseDropin if key.starts_with("band.") => ASE_DROPIN_FORCE_EV_PER_ANGSTROM,
        _ => EON_DEFAULT_FORCE_EV_PER_ANGSTROM,
    };
    Some((
        ParamValue::Float(value),
        ValueStatus::ProfileDefault,
        format!("profile:{}", profile.name()),
    ))
}

fn profile_norm(profile: Profile, key: &str) -> &'static str {
    let optimizer = key.starts_with("optimizer.");
    match profile {
        Profile::EonLegacyIni | Profile::EonServerYaml if optimizer => "l2Euclidean",
        _ => "maxAtomL2",
    }
}

fn effective_job(fields: &BTreeMap<String, ResolvedField>, profile: Profile) -> String {
    if let Some(field) = fields.get("runtime.job") {
        if is_user(field.status) {
            return field.value.to_string();
        }
    }
    if profile == Profile::EonServerYaml {
        "akmcProcessSearch".to_string()
    } else {
        "minimization".to_string()
    }
}

pub fn handoff_prefix(job: &str) -> &'static str {
    match job {
        "nudgedElasticBand" => "band.refine.handoff",
        "saddleSearch" => "saddleSearch.refine.handoff",
        _ => "optimizer.handoff",
    }
}

fn number_of(fields: &BTreeMap<String, ResolvedField>, key: &str) -> Option<f64> {
    match fields.get(key)?.value {
        ParamValue::Float(number) => Some(number),
        ParamValue::Int(number) => Some(number as f64),
        ParamValue::Uint(number) => Some(number as f64),
        _ => None,
    }
}

fn via_lists(via: &str, token: &str) -> bool {
    via.split(',').any(|part| part.trim() == token)
}

fn sibling_key(key: &str, from: &str, to: &str) -> Option<String> {
    let (head, tail) = key.rsplit_once('.')?;
    if tail != from {
        return None;
    }
    Some(format!("{head}.{to}"))
}

/// Whether every union on the way to `key` has the member selected that the key
/// lies in. A parameter of another member is not part of the configuration.
pub(crate) fn is_selected(
    cat: &Catalog,
    fields: &BTreeMap<String, ResolvedField>,
    key: &str,
) -> bool {
    hidden_by(cat, fields, key).is_none()
}

/// The key of the outermost union on the way to `key` that has another member
/// selected than the one that the key lies in.
pub(crate) fn hidden_by(
    cat: &Catalog,
    fields: &BTreeMap<String, ResolvedField>,
    key: &str,
) -> Option<String> {
    key.match_indices('.').find_map(|(at, _)| {
        let arm = format!("{}.arm", &key[..at]);
        let member = key[at + 1..].split('.').next();
        let Some(ScalarKind::Enum(names)) = cat.get(&arm).map(|spec| &spec.kind) else {
            return None;
        };
        let selected = fields.get(&arm)?.value.to_string();
        names
            .iter()
            .any(|name| Some(name.as_str()) == member && *name != selected)
            .then_some(arm)
    })
}

/// The value of a field, or [`ParamValue::Unset`] for an optional parameter that
/// nothing gave a value: `value` is then only the zero of its kind.
pub(crate) fn value_or_unset(cat: &Catalog, field: &ResolvedField) -> ParamValue {
    let unset = field.status == ValueStatus::DefaultValue
        && cat
            .get(&field.key)
            .is_some_and(|spec| spec.unset_by_default);
    if unset {
        ParamValue::Unset
    } else {
        field.value.clone()
    }
}

pub fn is_user(status: ValueStatus) -> bool {
    matches!(
        status,
        ValueStatus::ExplicitlySet
            | ValueStatus::LayeredOverride
            | ValueStatus::DeprecatedAlias
            | ValueStatus::MutatedMidRun
    )
}
