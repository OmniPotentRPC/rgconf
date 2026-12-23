// Copyright 2023--present rgconf developers

//! The parameters of the rate methods in `rate.capnp`: read from a file, and
//! checked where a value stands for something.

use rgconf::input::ConfigLayer;
use rgconf::resolve::{Profile, Resolution, Resolver, ValueStatus};
use rgconf::value::ParamValue;

fn resolve(text: &str) -> Result<Resolution, String> {
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, text, "job.toml")
        .and_then(|()| resolver.resolve())
        .map_err(|err| err.to_string())
}

#[test]
fn a_file_sets_the_members_of_a_named_union() {
    let resolution = resolve(
        r#"
[pafi]
maxRounds = 8

[pafi.estimator]
arm = "cartesianProjectedGradient"

[pafi.estimator.cartesianProjectedGradient]
timeStep = 2.0e-3

[pafi.estimator.cartesianProjectedGradient.thermal]
arm = "temperatureK"
temperatureK = 300.0
"#,
    )
    .expect("a PAFI run");
    let cartesian = "pafi.estimator.cartesianProjectedGradient";
    for (key, value, status) in [
        (
            "pafi.maxRounds".to_string(),
            ParamValue::Uint(8),
            ValueStatus::ExplicitlySet,
        ),
        (
            format!("{cartesian}.timeStep"),
            ParamValue::Float(2.0e-3),
            ValueStatus::ExplicitlySet,
        ),
        (
            format!("{cartesian}.thermal.temperatureK"),
            ParamValue::Float(300.0),
            ValueStatus::ExplicitlySet,
        ),
        (
            format!("{cartesian}.maxJump"),
            ParamValue::Float(0.4),
            ValueStatus::DefaultValue,
        ),
    ] {
        let field = resolution.require(&key).expect("the parameter");
        assert_eq!((&field.value, field.status), (&value, status), "{key}");
    }
}

#[test]
fn a_parameter_without_a_value_is_not_held_to_its_bounds() {
    // Optional parameters of these methods are unset, and the temperatures lie
    // in union members that are not selected: zero stands for them, which is
    // outside their bounds.
    let resolution = resolve("").expect("the defaults");
    for key in [
        "bennettChandler.driver.engine.commitment.commitCheckpoints",
        "pafi.estimator.cartesianProjectedGradient.thermal.temperatureK",
    ] {
        let field = resolution.require(key).expect("the parameter");
        assert_eq!(field.status, ValueStatus::DefaultValue, "{key}");
    }

    for (text, refusal) in [
        (
            "[pafi]\ntargetError = -0.1\n",
            "job.toml:2:1: pafi.targetError: value -0.1 is below the inclusive minimum 0",
        ),
        // The member is selected, so its default is what the run would use.
        (
            "[hyperplaneTi.thermal]\narm = \"temperatureK\"\n",
            "schema:70:1: hyperplaneTi.thermal.temperatureK: \
             value 0 is not above the exclusive minimum 0",
        ),
        // A value that a file gives is checked in any member.
        (
            "[hyperplaneTi.thermal]\nthermalEnergy = -1.0\n",
            "job.toml:2:1: hyperplaneTi.thermal.thermalEnergy: \
             value -1 is not above the exclusive minimum 0",
        ),
    ] {
        assert_eq!(resolve(text).expect_err(text), refusal);
    }
}
