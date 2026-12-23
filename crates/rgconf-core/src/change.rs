// Copyright 2023--present rgconf developers

//! Changes of several parameters at once while a program runs.
//!
//! The parameters of a run depend on each other: some follow from others by a
//! formula, and rules hold between them. A change is therefore a set of
//! assignments. It is applied as a whole, or the resolution stays as it was.

use crate::catalog::{catalog, Mutability};
use crate::edit::{actions_for, EditAction, EditOrigin, ParamEdit};
use crate::error::Error;
use crate::input::{is_extension_key, Assignment};
use crate::resolve::{contradiction, value_or_unset, Resolution, ResolvedField, Resolver};
use crate::value::ParamValue;

/// One parameter that has another value after a change.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Edit {
    pub key: String,
    pub previous: ParamValue,
    pub next: ParamValue,
    pub origin: EditOrigin,
    /// What the program has to do before its next step.
    pub actions: Vec<EditAction>,
    /// Where the value comes from, for a value that was not assigned: it follows from
    /// one that was, or it is what the parameter has when nothing sets it.
    pub derived_from: Option<String>,
}

impl Edit {
    /// The edit with its values as text.
    pub fn record(&self) -> ParamEdit {
        ParamEdit {
            key: self.key.clone(),
            previous: self.previous.to_string(),
            next: self.next.to_string(),
            origin: self.origin,
            actions: self.actions.clone(),
        }
    }
}

/// Applies assignments together, or none of them. The result has the assigned
/// parameters in their order, and behind them every parameter whose value follows
/// from one of them and is another one now. Replaying it over the values before the
/// change therefore gives the values after it.
///
/// [`crate::input::assign_key`] makes an assignment. One of [`ParamValue::Unset`]
/// takes a parameter back to its default, or to the value that follows from the
/// others. The assigned parameters are added to `resolution.edits`.
pub fn apply_change(
    resolution: &mut Resolution,
    assignments: &[Assignment],
    origin: EditOrigin,
) -> Result<Vec<Edit>, Error> {
    let live = origin != EditOrigin::CheckpointRestart;
    for (index, hit) in assignments.iter().enumerate() {
        let mutability = match resolution.fields.get(&hit.key) {
            Some(field) => field.mutability,
            None if is_extension_key(&hit.key) => Mutability::MutableLive,
            None => return Err(Error::message(format!("unknown parameter `{}`", hit.key))),
        };
        if live && mutability == Mutability::RestartOnly {
            return Err(Error::message(format!(
                "`{}` is restartOnly and cannot change during a live run",
                hit.key
            )));
        }
        for first in &assignments[..index] {
            if first.key == hit.key && !first.value.agrees(&hit.value) {
                return Err(contradiction(
                    &hit.key,
                    (&first.value, &first.via),
                    (&hit.value, &hit.via),
                ));
            }
        }
    }
    let cat = catalog()?;
    let value_of = |field: Option<&ResolvedField>| {
        field.map_or(ParamValue::Unset, |field| value_or_unset(cat, field))
    };
    let before = Resolver::apply_assignments(resolution, assignments)?;
    let edit_of = |key: &str, derived_from: Option<String>| {
        let after = resolution.fields.get(key);
        // A third-party key that is gone could be changed at any time.
        let mutability = after.map_or(Mutability::MutableLive, |field| field.mutability);
        Edit {
            key: key.to_string(),
            previous: value_of(before.get(key)),
            next: value_of(after),
            origin,
            actions: actions_for(key, mutability),
            derived_from,
        }
    };
    let mut edits: Vec<Edit> = Vec::with_capacity(assignments.len());
    for hit in assignments {
        if !edits.iter().any(|edit| edit.key == hit.key) {
            let unset = hit.value == ParamValue::Unset;
            let field = resolution.fields.get(&hit.key).filter(|_| unset);
            edits.push(edit_of(&hit.key, field.map(|field| field.origin.clone())));
        }
    }
    let assigned = edits.len();
    for (key, field) in &resolution.fields {
        let same = value_of(before.get(key)) == value_or_unset(cat, field);
        if same || edits[..assigned].iter().any(|edit| edit.key == *key) {
            continue;
        }
        if live && field.mutability == Mutability::RestartOnly {
            let refusal = Error::message(format!(
                "`{key}` is restartOnly and would change too during a live run ({})",
                field.origin
            ));
            resolution.fields = before;
            return Err(refusal);
        }
        edits.push(edit_of(key, Some(field.origin.clone())));
    }
    resolution
        .edits
        .extend(edits[..assigned].iter().map(Edit::record));
    Ok(edits)
}

#[cfg(test)]
mod tests {
    use super::{apply_change, Edit};
    use crate::catalog::Mutability;
    use crate::edit::{EditAction, EditOrigin};
    use crate::input::{assign_key, Assignment, ConfigLayer};
    use crate::resolve::{Profile, Resolution, Resolver, ValueStatus};
    use crate::value::ParamValue;

    const MOVE: &str = "optimizer.maxAtomMoveAngstrom";
    const OFFSET: &str = "processSearch.minimizationOffsetAngstrom";
    const TOLERANCE: &str = "optimizer.convergence.forceToleranceEvPerAngstrom";

    fn resolution(text: &str) -> Resolution {
        let mut resolver = Resolver::new(Profile::RgconfCanonical);
        resolver
            .merge_toml(ConfigLayer::JobConfigFile, text, "job.toml")
            .expect("job file");
        resolver.resolve().expect("resolution")
    }

    fn assign(pairs: &[(&str, ParamValue)]) -> Vec<Assignment> {
        let mut line = 0;
        pairs
            .iter()
            .map(|(key, value)| {
                line += 1;
                assign_key(key, value.clone(), "patch", line).expect(key)
            })
            .collect()
    }

    fn values(edits: &[Edit]) -> Vec<(&str, String, String, bool)> {
        edits
            .iter()
            .map(|edit| {
                let (old, new) = (edit.previous.to_string(), edit.next.to_string());
                (edit.key.as_str(), old, new, edit.derived_from.is_some())
            })
            .collect()
    }

    #[test]
    fn a_value_that_follows_from_an_assigned_one_is_part_of_the_change() {
        let mut run = resolution("[optimizer]\nmaxAtomMoveAngstrom = 0.2\n");
        assert_eq!(run.fields[OFFSET].value, ParamValue::Float(0.2));
        let change = assign(&[
            (TOLERANCE, ParamValue::Float(0.02)),
            (MOVE, ParamValue::Text("0.05".into())),
        ]);
        let edits = apply_change(&mut run, &change, EditOrigin::RpcControl).expect("change");
        assert_eq!(
            values(&edits),
            [
                (TOLERANCE, "0.01".into(), "0.02".into(), false),
                (MOVE, "0.2".into(), "0.05".into(), false),
                (OFFSET, "0.2".into(), "0.05".into(), true),
            ]
        );
        assert_eq!(
            edits[2].derived_from.as_deref(),
            Some("derived:optimizer.maxAtomMoveAngstrom")
        );
        assert_eq!(edits[1].next, ParamValue::Float(0.05));
        assert_eq!(run.fields[MOVE].status, ValueStatus::MutatedMidRun);
        assert_eq!(run.fields[OFFSET].status, ValueStatus::DerivedFromUnset);
        let logged: Vec<_> = run.edits.iter().map(|edit| edit.key.as_str()).collect();
        assert_eq!(logged, [TOLERANCE, MOVE]);
    }

    #[test]
    fn a_refused_assignment_leaves_nothing_of_the_others() {
        let mut run = resolution("[optimizer]\nmaxAtomMoveAngstrom = 0.2\n");
        let before = format!("{run}");
        for (pairs, message) in [
            (
                vec![
                    (TOLERANCE, ParamValue::Float(0.02)),
                    (MOVE, ParamValue::Float(-1.0)),
                ],
                "patch:2:1: optimizer.maxAtomMoveAngstrom: value -1 is not above the exclusive minimum 0",
            ),
            (
                vec![
                    (TOLERANCE, ParamValue::Float(0.02)),
                    ("runtime.job", ParamValue::Text("saddleSearch".into())),
                ],
                "`runtime.job` is restartOnly and cannot change during a live run",
            ),
            (
                vec![
                    (MOVE, ParamValue::Float(0.1)),
                    (MOVE, ParamValue::Float(0.3)),
                ],
                "contradictory values for `optimizer.maxAtomMoveAngstrom`: `0.1` from \
                 [optimizer] maxAtomMoveAngstrom and `0.3` from [optimizer] maxAtomMoveAngstrom",
            ),
        ] {
            let change = assign(&pairs);
            let refusal = apply_change(&mut run, &change, EditOrigin::RpcControl)
                .expect_err(message)
                .to_string();
            assert_eq!(refusal, message);
            assert_eq!(format!("{run}"), before);
            assert!(run.edits.is_empty());
        }
    }

    #[test]
    fn a_restart_only_value_does_not_follow_a_live_change() {
        let mut run = resolution("[optimizer]\nmaxAtomMoveAngstrom = 0.2\n");
        let offset = run.fields.get_mut(OFFSET).expect(OFFSET);
        offset.mutability = Mutability::RestartOnly;
        let change = assign(&[(MOVE, ParamValue::Float(0.05))]);
        let refusal = apply_change(&mut run, &change, EditOrigin::LiveCall).expect_err("live");
        assert_eq!(
            refusal.to_string(),
            "`processSearch.minimizationOffsetAngstrom` is restartOnly and would change too \
             during a live run (derived:optimizer.maxAtomMoveAngstrom)"
        );
        assert_eq!(run.fields[MOVE].value, ParamValue::Float(0.2));
        let edits =
            apply_change(&mut run, &change, EditOrigin::CheckpointRestart).expect("restart");
        assert_eq!(edits.len(), 2);
    }

    #[test]
    fn unset_takes_a_parameter_back_to_what_it_would_be() {
        let mut run = resolution(
            "[optimizer]\nmaxAtomMoveAngstrom = 0.2\n\
             [processSearch]\nminimizationOffsetAngstrom = 0.7\n",
        );
        let change = assign(&[(OFFSET, ParamValue::Unset), (TOLERANCE, ParamValue::Unset)]);
        let edits = apply_change(&mut run, &change, EditOrigin::RpcControl).expect("unset");
        assert_eq!(
            values(&edits),
            [
                (OFFSET, "0.7".into(), "0.2".into(), true),
                (TOLERANCE, "0.01".into(), "0.01".into(), true),
            ]
        );
        let sources: Vec<_> = edits
            .iter()
            .map(|edit| edit.derived_from.as_deref())
            .collect();
        assert_eq!(
            sources,
            [
                Some("derived:optimizer.maxAtomMoveAngstrom"),
                Some(run.fields[TOLERANCE].origin.as_str()),
            ]
        );
        assert_eq!(run.fields[OFFSET].status, ValueStatus::DerivedFromUnset);
        assert_eq!(run.fields[TOLERANCE].status, ValueStatus::ProfileDefault);
    }

    #[test]
    fn an_optional_parameter_without_a_value_is_unset_and_not_zero() {
        let mut run = resolution("");
        let key = "uncertainty.acceptTauRelative";
        assert_eq!(run.fields[key].status, ValueStatus::DefaultValue);
        let set = assign(&[(key, ParamValue::Float(0.25))]);
        let edits = apply_change(&mut run, &set, EditOrigin::RpcControl).expect("set");
        assert_eq!(edits[0].previous, ParamValue::Unset);
        assert_eq!(edits[0].next, ParamValue::Float(0.25));
        let clear = assign(&[(key, ParamValue::Unset)]);
        let edits = apply_change(&mut run, &clear, EditOrigin::RpcControl).expect("clear");
        assert_eq!(edits[0].previous, ParamValue::Float(0.25));
        assert_eq!(edits[0].next, ParamValue::Unset);
        assert_eq!(edits[0].record().next, "unset");
    }

    #[test]
    fn a_third_party_key_can_appear_and_go() {
        let mut run = resolution("");
        let key = "ext.acme.alpha";
        let set = assign(&[(key, ParamValue::Float(1.5))]);
        let edits = apply_change(&mut run, &set, EditOrigin::RpcControl).expect("set");
        assert_eq!(values(&edits), [(key, "unset".into(), "1.5".into(), false)]);
        assert_eq!(run.fields[key].status, ValueStatus::MutatedMidRun);
        let clear = assign(&[(key, ParamValue::Unset)]);
        let edits = apply_change(&mut run, &clear, EditOrigin::RpcControl).expect("clear");
        assert_eq!(values(&edits), [(key, "1.5".into(), "unset".into(), false)]);
        assert!(!run.fields.contains_key(key));
    }

    #[test]
    fn the_program_learns_what_to_do_before_its_next_step() {
        let mut run = resolution("");
        let change = assign(&[
            ("band.spring.constantEvPerAngstrom2", ParamValue::Int(3)),
            (MOVE, ParamValue::Float(0.05)),
        ]);
        let edits = apply_change(&mut run, &change, EditOrigin::RpcControl).expect("change");
        assert_eq!(edits[0].actions, [EditAction::RecomputeClimbingImage]);
        assert_eq!(edits[0].next, ParamValue::Float(3.0));
        assert_eq!(edits[1].actions, [EditAction::None]);
    }
}
