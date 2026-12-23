// Copyright 2023--present rgconf developers

//! Records of `provenance.capnp`, written from the types of this crate.

use super::{named, put_value};
use crate::catalog::{Catalog, Mutability};
use crate::common_capnp::{CanonicalUnit, MutabilityTier};
use crate::edit::{EditAction, EditOrigin};
use crate::error::Error;
use crate::input::ConfigLayer;
use crate::provenance::tiles_error;
use crate::provenance_capnp::{
    self as wire, resolved_param, rfc9162_checkpoint_note, rfc9162_consistency_proof,
    StateTransitionAction,
};
use crate::redact::{is_secret_key, REDACTED};
use crate::resolve::{hidden_by, is_user, value_or_unset, Resolution, ResolvedField, ValueStatus};
use crate::value::ParamValue;
use capnp::data_list;
use rfc9162_tiles::{Checkpoint, Hash, Note, Verifier};

/// The value of a parameter as a record has it: of a secret only that it is set.
pub(crate) fn shown(key: &str, value: ParamValue) -> ParamValue {
    if is_secret_key(key) && value != ParamValue::Unset {
        ParamValue::Text(REDACTED.to_string())
    } else {
        value
    }
}

/// The part of the configuration that a parameter belongs to.
pub(crate) fn component(key: &str) -> &str {
    key.split_once('.').map_or(key, |(first, _)| first)
}

pub(crate) fn tier(mutability: Mutability) -> MutabilityTier {
    match mutability {
        Mutability::MutableLive => MutabilityTier::MutableLive,
        Mutability::BetweenStepsWithHook => MutabilityTier::BetweenStepsWithHook,
        Mutability::RestartOnly => MutabilityTier::RestartOnly,
    }
}

pub(crate) fn wire_origin(origin: EditOrigin) -> capnp::Result<wire::EditOrigin> {
    match origin {
        EditOrigin::LiveCall => Ok(wire::EditOrigin::UserLibraryCall),
        other => named(other.name()),
    }
}

/// What a program did, in the terms of the schema, which has one name for clearing
/// the L-BFGS history whatever the reason was. Every action appears once.
pub(crate) fn transitions(actions: &[EditAction]) -> Vec<StateTransitionAction> {
    use StateTransitionAction as Wire;
    let mut out = Vec::new();
    for action in actions {
        let wire = match action {
            EditAction::None => continue,
            EditAction::ResetLbfgsHistory
            | EditAction::ResetLbfgsAfterPotential
            | EditAction::ResetLbfgsAfterCell => Wire::ResetLbfgsHistory,
            EditAction::RebuildPreconditioner => Wire::RebuildPreconditioner,
            EditAction::RecomputeClimbingImage => Wire::RecomputeClimbingImage,
            EditAction::RedistributeBandImages => Wire::RedistributeBandImages,
            EditAction::ReinitializeThermostatRng => Wire::ReinitializeThermostatRng,
            EditAction::ReopenPotential => Wire::ReopenPotentialSession,
            EditAction::ClearForceCache => Wire::ClearForceCache,
            EditAction::ReseedDimerRotation => Wire::ReseedDimerRotation,
            EditAction::ClearEndpointCache => Wire::ClearEndpointEnergyCache,
        };
        if !out.contains(&wire) {
            out.push(wire);
        }
    }
    out
}

/// Writes a parameter of a run and where its value comes from. A parameter at its
/// schema default has nothing to tell beyond that.
pub(crate) fn put_resolved(
    mut to: resolved_param::Builder<'_>,
    cat: &Catalog,
    run: &Resolution,
    field: &ResolvedField,
) -> Result<(), Error> {
    let key = field.key.as_str();
    let spec = cat.get(key);
    let unset_by_default = spec.is_some_and(|spec| spec.unset_by_default);
    to.set_canonical_key(key);
    to.set_component(component(key));
    put_value(
        to.reborrow().init_value(),
        &shown(key, value_or_unset(cat, field)),
    )?;
    to.set_mutability(tier(field.mutability));
    to.set_status(named(field.status.name())?);
    to.set_winning_layer(named(field.layer.name())?);
    if let Some(spec) = spec {
        let unit = named(&spec.unit)?;
        to.set_dimension(named(&spec.dimension)?);
        to.set_unit(unit);
        to.set_unit_symbol(symbol(unit));
        if !unset_by_default {
            put_value(to.reborrow().init_default_value(), &spec.default_value)?;
        }
        if let Some(alias) = spec.aliases.iter().find(|alias| alias.format == "ini") {
            to.set_legacy_section(&alias.section);
            to.set_legacy_key(&alias.key);
        }
    }
    if field.status == ValueStatus::DefaultValue {
        return Ok(());
    }
    to.set_winning_origin(&field.origin);
    let mut layers = to.reborrow().init_layer_history(field.layers.len() as u32);
    for (index, given) in (0..).zip(&field.layers) {
        let nothing = unset_by_default && given.layer == ConfigLayer::SchemaDefault;
        let value = if nothing {
            ParamValue::Unset
        } else {
            shown(key, given.value.clone())
        };
        let mut item = layers.reborrow().get(index);
        item.set_layer(named(given.layer.name())?);
        item.set_source_origin(&given.origin);
        put_value(item.init_raw_value(), &value)?;
    }
    if is_user(field.status) {
        if let Some(arm) = hidden_by(cat, &run.fields, key) {
            let selected = &run.require(&arm)?.value;
            to.set_status(wire::ValueStatus::SilentlyBypassed);
            to.set_bypass_warning(format!("`{arm}` is `{selected}`, so nothing reads this"));
        }
    }
    Ok(())
}

/// Writes a checkpoint with the keys that signed it. The head repeats what the note
/// signs.
pub(crate) fn put_note(
    mut to: rfc9162_checkpoint_note::Builder<'_>,
    note: &Note,
    keys: &[Verifier],
) -> Result<(), Error> {
    let tree = Checkpoint::parse(&note.text).map_err(tiles_error)?;
    let mut head = to.reborrow().init_head();
    head.set_origin(&tree.origin);
    head.set_size(tree.size);
    head.set_root(&tree.root);
    head.set_root_hex(rfc9162::hex(&tree.root));
    to.set_note_text(note.to_text());
    let lines: Vec<String> = keys.iter().map(Verifier::to_text).collect();
    to.set_verifier_key_lines(lines.as_slice())?;
    Ok(())
}

pub(crate) fn put_consistency(
    mut to: rfc9162_consistency_proof::Builder<'_>,
    old: &Checkpoint,
    new: &Checkpoint,
    path: &[Hash],
) {
    to.set_old_size(old.size);
    to.set_old_root_hex(rfc9162::hex(&old.root));
    to.set_new_size(new.size);
    to.set_new_root_hex(rfc9162::hex(&new.root));
    put_hashes(to.init_path(path.len() as u32), path);
}

pub(crate) fn put_hashes(mut to: data_list::Builder<'_>, hashes: &[Hash]) {
    for (index, hash) in (0..).zip(hashes) {
        to.set(index, hash);
    }
}

/// The unit as it is written behind a number.
fn symbol(unit: CanonicalUnit) -> &'static str {
    use CanonicalUnit as U;
    match unit {
        U::None => "",
        U::Angstrom => "Å",
        U::Bohr => "a0",
        U::Nanometer => "nm",
        U::Ev => "eV",
        U::Hartree => "Eh",
        U::Rydberg => "Ry",
        U::KjPerMol => "kJ/mol",
        U::KcalPerMol => "kcal/mol",
        U::Femtosecond => "fs",
        U::Picosecond => "ps",
        U::Second => "s",
        U::EonTimeUnit => "Å √(u/eV)",
        U::AtomicTimeUnit => "ħ/Eh",
        U::EvPerAngstrom => "eV/Å",
        U::HartreePerBohr => "Eh/a0",
        U::EvPerAngstrom2 => "eV/Å²",
        U::HartreePerBohr2 => "Eh/a0²",
        U::EvPerAngstrom3 => "eV/Å³",
        U::HartreePerBohr3 => "Eh/a0³",
        U::Gpa => "GPa",
        U::Radian => "rad",
        U::Degree => "°",
        U::Amu => "u",
        U::ElectronMass => "me",
        U::Kelvin => "K",
        U::ElementaryCharge => "e",
        U::InvCm => "cm⁻¹",
        U::Debye => "D",
        U::AtomicDipoleAu => "e a0",
        U::AtomicQuadrupoleAu => "e a0²",
        U::AtomicPolarizabilityAu => "e² a0²/Eh",
        U::EvPerKelvin => "eV/K",
        U::InvFemtosecond => "fs⁻¹",
        U::InvPicosecond => "ps⁻¹",
        U::InvSecond => "s⁻¹",
        U::Megabyte => "MB",
        U::Gigabyte => "GB",
        U::SqrtEv => "√eV",
        U::InvSqrtEv => "1/√eV",
    }
}

#[cfg(test)]
mod tests {
    use super::{named, put_resolved, symbol, transitions, wire_origin};
    use crate::catalog::catalog;
    use crate::common_capnp::{CanonicalUnit, DimensionKind};
    use crate::edit::{EditAction, EditOrigin};
    use crate::input::ConfigLayer;
    use crate::provenance_capnp::{self as wire, resolved_param, StateTransitionAction};
    use crate::resolve::{Profile, Resolution, Resolver};
    use crate::value::ParamValue;
    use crate::wire::{take_value, text};
    use capnp::message::Builder;
    use std::collections::BTreeSet;

    fn resolution(job: &str) -> Resolution {
        let mut resolver = Resolver::new(Profile::RgconfCanonical);
        resolver
            .merge_toml(ConfigLayer::JobConfigFile, job, "job.toml")
            .expect("job");
        resolver.resolve().expect("resolution")
    }

    /// The record of a parameter, for a look at its fields.
    fn record<T>(
        run: &Resolution,
        key: &str,
        look: impl FnOnce(resolved_param::Reader<'_>) -> T,
    ) -> T {
        let mut message = Builder::new_default();
        let cat = catalog().expect("catalog");
        put_resolved(message.init_root(), cat, run, &run.fields[key]).expect("record");
        look(message.get_root_as_reader().expect("root"))
    }

    #[test]
    fn a_record_says_where_the_value_comes_from() {
        let run = resolution("[optimizer.convergence]\nforceToleranceEvPerAngstrom = 0.05\n");
        let key = "optimizer.convergence.forceToleranceEvPerAngstrom";
        record(&run, key, |found| {
            assert_eq!(text(found.get_canonical_key()).unwrap(), key);
            assert_eq!(text(found.get_component()).unwrap(), "optimizer");
            let value = take_value(found.get_value().unwrap()).unwrap();
            assert_eq!(value, ParamValue::Float(0.05));
            assert_eq!(found.get_unit(), Ok(CanonicalUnit::EvPerAngstrom));
            assert_eq!(text(found.get_unit_symbol()).unwrap(), "eV/Å");
            assert_eq!(found.get_dimension(), Ok(DimensionKind::Force));
            assert_eq!(found.get_status(), Ok(wire::ValueStatus::ExplicitlySet));
            assert_eq!(
                found.get_winning_layer(),
                Ok(wire::ConfigLayer::JobConfigFile)
            );
            assert_eq!(text(found.get_winning_origin()).unwrap(), "job.toml:2");
            assert_eq!(text(found.get_legacy_section()).unwrap(), "Optimizer");
            let layers: Vec<_> = found
                .get_layer_history()
                .unwrap()
                .iter()
                .map(|item| item.get_layer().unwrap())
                .collect();
            assert_eq!(layers.first(), Some(&wire::ConfigLayer::SchemaDefault));
            assert_eq!(layers.last(), Some(&wire::ConfigLayer::JobConfigFile));
        });
    }

    #[test]
    fn a_default_and_an_optional_without_a_value_say_so() {
        let run = resolution("");
        record(&run, "uncertainty.acceptTauRelative", |found| {
            assert_eq!(found.get_status(), Ok(wire::ValueStatus::DefaultValue));
            for value in [found.get_value(), found.get_default_value()] {
                assert_eq!(take_value(value.unwrap()).unwrap(), ParamValue::Unset);
            }
            assert_eq!(text(found.get_winning_origin()).unwrap(), "schema");
            assert!(!found.has_layer_history());
        });
    }

    #[test]
    fn a_value_that_a_union_hides_is_marked() {
        let run = resolution("[potential.gpr.model]\ntrainingPath = \"rows.npz\"\n");
        record(&run, "potential.gpr.model.trainingPath", |found| {
            assert_eq!(found.get_status(), Ok(wire::ValueStatus::SilentlyBypassed));
            let warning = text(found.get_bypass_warning()).unwrap();
            assert!(warning.starts_with("`potential.arm` is `"), "{warning}");
        });
    }

    #[test]
    fn the_value_of_a_secret_is_in_no_part_of_its_record() {
        let run = resolution("[ext.acme]\napiKey = \"hunter2\"\n");
        record(&run, "ext.acme.apiKey", |found| {
            let shown = ParamValue::Text("redacted".into());
            assert_eq!(take_value(found.get_value().unwrap()).unwrap(), shown);
            assert!(!format!("{found:?}").contains("hunter2"));
        });
    }

    #[test]
    fn the_schema_has_every_name_of_the_catalog_and_of_the_edits() {
        for spec in &catalog().expect("catalog").params {
            assert!(named::<CanonicalUnit>(&spec.unit).is_ok(), "{}", spec.key);
            let dimension = named::<DimensionKind>(&spec.dimension);
            assert!(dimension.is_ok(), "{}", spec.key);
        }
        let origins = [
            EditOrigin::LiveCall,
            EditOrigin::CheckpointRestart,
            EditOrigin::PythonApi,
            EditOrigin::RpcControl,
            EditOrigin::BetweenStepHook,
            EditOrigin::RefineHandoff,
            EditOrigin::ClimbingImageArm,
            EditOrigin::ZoomRedistribute,
            EditOrigin::OciNebEnter,
            EditOrigin::OciNebExit,
            EditOrigin::SaddlePushOff,
            EditOrigin::TrustRadiusAdapt,
        ];
        let names: BTreeSet<u16> = origins
            .iter()
            .map(|origin| wire_origin(*origin).expect("origin") as u16)
            .collect();
        assert_eq!(names.len(), origins.len());
    }

    #[test]
    fn an_action_appears_once_whatever_the_reasons_for_it_are() {
        let actions = [
            EditAction::ReopenPotential,
            EditAction::ClearForceCache,
            EditAction::ResetLbfgsAfterPotential,
            EditAction::ResetLbfgsHistory,
        ];
        assert_eq!(
            transitions(&actions),
            [
                StateTransitionAction::ReopenPotentialSession,
                StateTransitionAction::ClearForceCache,
                StateTransitionAction::ResetLbfgsHistory,
            ]
        );
        assert!(transitions(&[EditAction::None]).is_empty());
    }

    #[test]
    fn two_units_never_share_a_symbol() {
        let units = (0..).map_while(|number| CanonicalUnit::try_from(number).ok());
        let symbols: Vec<&str> = units.map(symbol).collect();
        assert_eq!(symbols.len(), 40);
        let distinct: BTreeSet<&str> = symbols.iter().copied().collect();
        assert_eq!(distinct.len(), symbols.len());
    }
}
