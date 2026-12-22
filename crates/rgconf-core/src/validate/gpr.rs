// Copyright 2023--present rgconf developers

//! Rules between the fields of `potential.gpr`, as `potential.capnp` states
//! them on `GprParams` and `GprModelParams`.

use super::{as_number, located};
use crate::catalog::Catalog;
use crate::error::Error;
use crate::resolve::{is_user, ResolvedField};
use std::collections::BTreeMap;

const GPR: &str = "potential.gpr.";
const ORACLE: &str = "potential.gpr.oracle.";
const MODEL: &str = "potential.gpr.model.";

/// Read by the learning surrogate only.
const LEARNING: [&str; 5] = [
    "sigmaLoFactor",
    "sigmaHiFactor",
    "certifyBelowForce",
    "refitTrainingRevisions",
    "enginePath",
];

/// Part of a fit, and fixed by a trained state.
const FIT: [&str; 13] = [
    "process",
    "fitObjective",
    "priorMean",
    "likelihoodNoiseVariance",
    "maxIterations",
    "functionTolerance",
    "solutionTolerance",
    "studentTShape",
    "studentTScale",
    "frozenActivationRadius",
    "rffFeatures",
    "rffForceToleranceFraction",
    "useRigidNullDeflation",
];

pub(super) fn check(
    fields: &BTreeMap<String, ResolvedField>,
    catalog: &Catalog,
) -> Result<(), Error> {
    let Some(arm) = fields.get("potential.arm") else {
        return Ok(());
    };
    if arm.value.to_string() != "gpr" {
        return Ok(());
    }
    let gpr = Gpr { fields, catalog };
    match (gpr.first_set(ORACLE), gpr.first_set(MODEL)) {
        (None, None) => Err(located(
            arm,
            "arm gpr needs potential.gpr.oracle or potential.gpr.model",
        )),
        (Some(oracle), Some(_)) => Err(located(
            oracle,
            "set potential.gpr.oracle or potential.gpr.model, not both",
        )),
        (Some(_), None) => gpr.check_gate(),
        (None, Some(first)) => gpr.check_model(first),
    }
}

struct Gpr<'a> {
    fields: &'a BTreeMap<String, ResolvedField>,
    catalog: &'a Catalog,
}

impl<'a> Gpr<'a> {
    /// The first field below `prefix` that an input or an edit sets.
    fn first_set(&self, prefix: &str) -> Option<&'a ResolvedField> {
        self.fields
            .range(prefix.to_string()..)
            .take_while(|(key, _)| key.starts_with(prefix))
            .map(|(_, field)| field)
            .find(|field| is_user(field.status))
    }

    /// The field, when its value is not the default of the schema. The
    /// comparison is exact: a default of 1e-20 lies within any absolute
    /// tolerance of zero.
    fn changed(&self, prefix: &str, name: &str) -> Option<&'a ResolvedField> {
        let key = format!("{prefix}{name}");
        let field = self.fields.get(&key)?;
        let spec = self.catalog.get(&key)?;
        match spec.kind.coerce(&field.value) {
            Ok(value) if value == spec.default_value => None,
            _ => Some(field),
        }
    }

    fn text(&self, name: &str) -> Option<String> {
        let field = self.fields.get(&format!("{MODEL}{name}"))?;
        Some(field.value.to_string())
    }

    fn check_gate(&self) -> Result<(), Error> {
        let bound = |name: &str| {
            let field = self.fields.get(&format!("{GPR}{name}"))?;
            Some((field, as_number(&field.value)?))
        };
        let (Some((low_field, low)), Some((high_field, high))) =
            (bound("sigmaLoFactor"), bound("sigmaHiFactor"))
        else {
            return Ok(());
        };
        if low <= high {
            return Ok(());
        }
        // The later input is the one to correct.
        let field = if high_field.layer > low_field.layer {
            high_field
        } else {
            low_field
        };
        Err(located(
            field,
            format!("sigmaLoFactor {low} is above sigmaHiFactor {high}"),
        ))
    }

    fn check_model(&self, first: &ResolvedField) -> Result<(), Error> {
        for name in LEARNING {
            if let Some(field) = self.changed(GPR, name) {
                return Err(located(
                    field,
                    "read with potential.gpr.oracle only, and potential.gpr.model is set",
                ));
            }
        }
        match (
            self.changed(MODEL, "modelPath"),
            self.changed(MODEL, "trainingPath"),
        ) {
            (None, None) => {
                return Err(located(
                    first,
                    "potential.gpr.model needs modelPath or trainingPath",
                ))
            }
            (Some(_), Some(training)) => {
                return Err(located(training, "set modelPath or trainingPath, not both"))
            }
            (Some(_), None) => {
                for name in FIT {
                    if let Some(field) = self.changed(MODEL, name) {
                        return Err(located(
                            field,
                            "read with trainingPath only, and modelPath is set",
                        ));
                    }
                }
            }
            (None, Some(_)) => {}
        }
        self.check_features()?;
        self.check_process()
    }

    fn check_features(&self) -> Result<(), Error> {
        let Some(features) = self.text("rffFeatures") else {
            return Ok(());
        };
        // A count is a C int in gpridge.
        let count = features.parse::<i32>().is_ok_and(|count| count > 0);
        if let Some(field) = self.changed(MODEL, "rffFeatures") {
            if features != "autoSelect" && !count {
                return Err(located(
                    field,
                    format!(
                        "expected disabled, autoSelect or a count from 1 to {}, found `{features}`",
                        i32::MAX
                    ),
                ));
            }
        }
        if let Some(field) = self.changed(MODEL, "rffForceToleranceFraction") {
            if features != "autoSelect" {
                return Err(located(field, "read with rffFeatures = autoSelect only"));
            }
        }
        Ok(())
    }

    fn check_process(&self) -> Result<(), Error> {
        let Some(process) = self.text("process") else {
            return Ok(());
        };
        let (names, message): (&[&str], _) = if process == "studentT" {
            (
                &["fitObjective", "rffFeatures", "useRigidNullDeflation"],
                "needs process = gaussian",
            )
        } else {
            (
                &["studentTShape", "studentTScale"],
                "read with process = studentT only",
            )
        };
        for name in names {
            if let Some(field) = self.changed(MODEL, name) {
                return Err(located(field, format!("value {} {message}", field.value)));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{FIT, GPR, LEARNING, MODEL};
    use crate::catalog::catalog;

    /// The schema names both groups by their first and last field.
    #[test]
    fn the_groups_are_those_of_the_schema() {
        let catalog = catalog().expect("catalog");
        for (prefix, group) in [(GPR, &LEARNING[..]), (MODEL, &FIT[..])] {
            let names: Vec<&str> = catalog
                .params
                .iter()
                .filter_map(|spec| spec.key.strip_prefix(prefix))
                .filter(|name| !name.contains('.'))
                .skip_while(|name| *name != group[0])
                .take(group.len())
                .collect();
            assert_eq!(names, group, "{prefix}");
        }
    }
}
