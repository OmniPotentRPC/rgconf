// Copyright 2023--present rgconf developers

use crate::catalog::Mutability;
use crate::change::{apply_change, Edit};
use crate::error::Error;
use crate::input;
use crate::resolve::{profile_defaults, Resolution};
use crate::value::ParamValue;

/// Who changes a parameter of a run. Every origin but `CheckpointRestart` is a
/// change during the run, which a `restartOnly` parameter refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum EditOrigin {
    /// [`apply_edit`] called by the running program.
    LiveCall,
    /// A restart from a checkpoint with other parameters.
    CheckpointRestart,
    /// A setter of the Python interface of the running program.
    PythonApi,
    /// `RuntimeControl.applyPatch` over the socket of the run.
    RpcControl,
    /// A hook that the program calls between two steps.
    BetweenStepHook,
    /// The switch from the first to the second optimizer.
    RefineHandoff,
    /// The climbing image that starts to climb.
    ClimbingImageArm,
    /// The band that is redistributed onto the window around its peak.
    ZoomRedistribute,
    /// The start of a minimum-mode phase of a band.
    OciNebEnter,
    /// The end of a minimum-mode phase of a band.
    OciNebExit,
    /// The push off a saddle point of a higher order.
    SaddlePushOff,
    /// The controller of a trust radius.
    TrustRadiusAdapt,
}

impl EditOrigin {
    pub fn name(self) -> &'static str {
        match self {
            Self::LiveCall => "liveCall",
            Self::CheckpointRestart => "checkpointRestart",
            Self::PythonApi => "userPythonApi",
            Self::RpcControl => "userRpcControl",
            Self::BetweenStepHook => "betweenStepHook",
            Self::RefineHandoff => "internalRefineHandoff",
            Self::ClimbingImageArm => "internalClimbingImageArm",
            Self::ZoomRedistribute => "internalZoomRedistribute",
            Self::OciNebEnter => "internalOciNebEnter",
            Self::OciNebExit => "internalOciNebExit",
            Self::SaddlePushOff => "internalSaddlePushOff",
            Self::TrustRadiusAdapt => "internalTrustRadiusAdapt",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditAction {
    None,
    ResetLbfgsHistory,
    RebuildPreconditioner,
    RecomputeClimbingImage,
    RedistributeBandImages,
    ReinitializeThermostatRng,
    ReopenPotential,
    ClearForceCache,
    ResetLbfgsAfterPotential,
    ReseedDimerRotation,
    ClearEndpointCache,
    ResetLbfgsAfterCell,
}

impl EditAction {
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::ResetLbfgsHistory => "resetLbfgsHistory",
            Self::RebuildPreconditioner => "rebuildPreconditioner",
            Self::RecomputeClimbingImage => "recomputeClimbingImage",
            Self::RedistributeBandImages => "redistributeBandImages",
            Self::ReinitializeThermostatRng => "reinitializeThermostatRng",
            Self::ReopenPotential => "reopenPotential",
            Self::ClearForceCache => "clearForceCache",
            Self::ResetLbfgsAfterPotential => "resetLbfgsAfterPotential",
            Self::ReseedDimerRotation => "reseedDimerRotation",
            Self::ClearEndpointCache => "clearEndpointCache",
            Self::ResetLbfgsAfterCell => "resetLbfgsAfterCell",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParamEdit {
    pub key: String,
    pub previous: String,
    pub next: String,
    pub origin: EditOrigin,
    pub actions: Vec<EditAction>,
}

/// Gives one parameter another value during a run or at a restart. The value goes
/// through the type and range checks of a value in a file. See [`apply_change`] for
/// several parameters at once and for the values that follow from them.
pub fn apply_edit(
    resolution: &mut Resolution,
    key: &str,
    value: ParamValue,
    origin: EditOrigin,
) -> Result<ParamEdit, Error> {
    resolution.require(key)?;
    let assignment = input::assign_edit(key, value, origin.name())?;
    let edits = apply_change(resolution, &[assignment], origin)?;
    edits
        .first()
        .map(Edit::record)
        .ok_or_else(|| Error::message(format!("missing field {key}")))
}

/// Tries one edit on the defaults of the profile with this name. The bindings for C and
/// Python offer it. The answer is the parameter, its new value and the names of the actions
/// that the change needs, with blanks between the three.
pub fn edit_defaults(
    profile: &str,
    key: &str,
    value: &str,
    origin: EditOrigin,
) -> Result<String, Error> {
    let value = ParamValue::Text(value.to_string());
    let edit = apply_edit(&mut profile_defaults(profile)?, key, value, origin)?;
    let actions: Vec<&str> = edit.actions.iter().map(|action| action.name()).collect();
    Ok(format!("{} {} {}", edit.key, edit.next, actions.join(",")))
}

pub(crate) fn actions_for(key: &str, mutability: Mutability) -> Vec<EditAction> {
    if mutability == Mutability::MutableLive {
        return vec![EditAction::None];
    }
    let mut actions = Vec::new();
    if key.contains("optimizer.method") || key.contains("lbfgs") {
        actions.push(EditAction::ResetLbfgsHistory);
    }
    if key.contains("preconditioner") || key.contains("neighbor") {
        actions.push(EditAction::RebuildPreconditioner);
    }
    if key.contains("spring")
        || key.contains("tangent")
        || key.contains("projection")
        || key.contains("climbing")
        || key.ends_with("forceNorm")
    {
        actions.push(EditAction::RecomputeClimbingImage);
    }
    if key.ends_with("imageCount") || key.contains("zoom") {
        actions.push(EditAction::RedistributeBandImages);
    }
    if key.contains("thermostat") {
        actions.push(EditAction::ReinitializeThermostatRng);
    }
    if key.starts_with("potential.") {
        actions.push(EditAction::ReopenPotential);
        actions.push(EditAction::ClearForceCache);
        actions.push(EditAction::ResetLbfgsAfterPotential);
    }
    if key.contains("dimer") || key.contains("estimator") {
        actions.push(EditAction::ReseedDimerRotation);
    }
    if key.contains("cell") || key.contains("solidState") {
        actions.push(EditAction::ClearEndpointCache);
        actions.push(EditAction::ResetLbfgsAfterCell);
    }
    if actions.is_empty() {
        actions.push(EditAction::None);
    }
    actions
}
