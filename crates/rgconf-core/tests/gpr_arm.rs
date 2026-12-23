// Copyright 2023--present rgconf developers

//! The Gaussian-process arm of the potential: the options of its two forms,
//! their ranges, and the rules between them.

use rgconf::catalog::{catalog, Mutability};
use rgconf::value::ScalarKind;
use rgconf::{
    apply_edit, ConfigLayer, EditOrigin, Error, ParamValue, Profile, Resolution, Resolver,
};

const ARM: &str = "[potential]\narm = \"gpr\"\n";
const LEARNING: &str = "[potential]
arm = \"gpr\"

[potential.gpr.oracle]
arm = \"builtin\"

[potential.gpr.oracle.builtin]
name = \"lj\"

[potential.gpr]
";
const RESTORED: &str = "[potential]
arm = \"gpr\"

[potential.gpr.model]
modelPath = \"gp-state.npz\"
";
const FITTED: &str = "[potential]
arm = \"gpr\"

[potential.gpr.model]
trainingPath = \"rows.npz\"
";

fn resolve(toml: &str) -> Result<Resolution, Error> {
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver.merge_toml(ConfigLayer::JobConfigFile, toml, "job.toml")?;
    resolver.resolve()
}

fn accepted(toml: &str) -> Resolution {
    resolve(toml).unwrap_or_else(|err| panic!("{err}\n{toml}"))
}

fn refused(toml: &str) -> String {
    match resolve(toml) {
        Ok(_) => panic!("accepted:\n{toml}"),
        Err(err) => err.to_string(),
    }
}

fn value(resolution: &Resolution, key: &str) -> ParamValue {
    resolution
        .get(key)
        .unwrap_or_else(|| panic!("missing key {key}"))
        .value
        .clone()
}

/// The values of `gpr_model_config_defaults()` in gpridge 1.5.3, and of the
/// flags its C interface passes to a fit next to that struct.
#[test]
fn the_defaults_are_those_of_the_library() {
    use Mutability::{MutableLive, RestartOnly};
    let float = ParamValue::Float;
    let uint = ParamValue::Uint;
    let flag = ParamValue::Bool;
    let text = |value: &str| ParamValue::Text(value.into());
    let expected = [
        ("sigmaLoFactor", float(1.0), "none", MutableLive),
        ("sigmaHiFactor", float(20.0), "none", MutableLive),
        (
            "certifyBelowForce",
            float(0.0),
            "evPerAngstrom",
            MutableLive,
        ),
        ("refitTrainingRevisions", uint(5), "none", MutableLive),
        ("enginePath", text(""), "none", RestartOnly),
        ("model.modelPath", text(""), "none", RestartOnly),
        ("model.trainingPath", text(""), "none", RestartOnly),
        ("model.libraryPath", text(""), "none", RestartOnly),
        ("model.process", text("gaussian"), "none", RestartOnly),
        (
            "model.fitObjective",
            text("maximumAPosteriori"),
            "none",
            RestartOnly,
        ),
        ("model.priorMean", text("constant"), "none", RestartOnly),
        (
            "model.likelihoodNoiseVariance",
            float(1e-4),
            "none",
            RestartOnly,
        ),
        ("model.maxIterations", uint(400), "none", RestartOnly),
        ("model.functionTolerance", float(1e-3), "none", RestartOnly),
        ("model.solutionTolerance", float(1e-3), "none", RestartOnly),
        ("model.studentTShape", float(1e-20), "none", RestartOnly),
        ("model.studentTScale", float(1e-20), "none", RestartOnly),
        (
            "model.frozenActivationRadius",
            float(0.0),
            "angstrom",
            RestartOnly,
        ),
        ("model.rffFeatures", text("disabled"), "none", RestartOnly),
        (
            "model.rffForceToleranceFraction",
            float(0.0),
            "none",
            RestartOnly,
        ),
        (
            "model.useRigidNullDeflation",
            flag(false),
            "none",
            RestartOnly,
        ),
        (
            "model.posteriorSolver",
            text("libraryDefault"),
            "none",
            RestartOnly,
        ),
        ("model.jitterVariance", float(1e-4), "none", RestartOnly),
        (
            "model.answerOutsideSupport",
            flag(false),
            "none",
            MutableLive,
        ),
        ("model.predictVariance", flag(true), "none", MutableLive),
    ];
    let catalog = catalog().expect("catalog");
    for (name, default, unit, tier) in &expected {
        let spec = catalog
            .get(&format!("potential.gpr.{name}"))
            .unwrap_or_else(|| panic!("missing {name}"));
        assert_eq!(&spec.default_value, default, "{name}");
        assert_eq!(&spec.unit, unit, "{name}");
        assert_eq!(&spec.mutability, tier, "{name}");
    }
    let names: Vec<&str> = catalog
        .params
        .iter()
        .filter_map(|spec| spec.key.strip_prefix("potential.gpr."))
        .filter(|name| !name.starts_with("oracle."))
        .collect();
    assert_eq!(names, expected.map(|(name, ..)| name));
}

#[test]
fn the_choices_have_the_names_of_the_schema() {
    let catalog = catalog().expect("catalog");
    for (name, members) in [
        ("process", &["gaussian", "studentT"][..]),
        (
            "fitObjective",
            &["maximumAPosteriori", "marginalLikelihood"],
        ),
        ("priorMean", &["constant", "zbl", "morse"]),
        ("posteriorSolver", &["libraryDefault", "hsSvd", "cholesky"]),
    ] {
        let spec = catalog
            .get(&format!("potential.gpr.model.{name}"))
            .unwrap_or_else(|| panic!("missing {name}"));
        let ScalarKind::Enum(found) = &spec.kind else {
            panic!("{name} is not an enum");
        };
        assert_eq!(found, members, "{name}");
    }
}

#[test]
fn each_form_resolves_with_its_own_fields() {
    let learning = accepted(&format!(
        "{LEARNING}sigmaLoFactor = 2\nsigmaHiFactor = 2\ncertifyBelowForce = 0.05\n\
         refitTrainingRevisions = 0\nenginePath = \"libgpr_engine.so\"\n"
    ));
    assert_eq!(
        value(&learning, "potential.gpr.oracle.builtin.name"),
        ParamValue::Text("lj".into())
    );
    assert_eq!(
        value(&learning, "potential.gpr.sigmaLoFactor"),
        ParamValue::Float(2.0)
    );

    accepted(&format!(
        "{RESTORED}libraryPath = \"libgpr_engine.so\"\nposteriorSolver = \"cholesky\"\n\
         jitterVariance = 0\nanswerOutsideSupport = true\npredictVariance = false\n"
    ));

    let fitted = accepted(&format!(
        "{FITTED}fitObjective = \"marginalLikelihood\"\npriorMean = \"zbl\"\n\
         rffFeatures = \"autoSelect\"\nrffForceToleranceFraction = 0.05\n\
         useRigidNullDeflation = true\nfrozenActivationRadius = 5.0\n"
    ));
    assert_eq!(
        value(&fitted, "potential.gpr.model.frozenActivationRadius"),
        ParamValue::Float(5.0)
    );
    let counted = accepted(&format!("{FITTED}rffFeatures = 512\n"));
    assert_eq!(
        value(&counted, "potential.gpr.model.rffFeatures"),
        ParamValue::Text("512".into())
    );
    accepted(&format!(
        "{FITTED}process = \"studentT\"\nstudentTShape = 2.0\nstudentTScale = 0.5\n"
    ));
}

/// A default that the input repeats is not a second choice.
#[test]
fn a_default_may_be_written_out() {
    accepted(&format!(
        "{RESTORED}process = \"gaussian\"\nstudentTShape = 1e-20\nmaxIterations = 400\n\
         rffFeatures = \"disabled\"\ntrainingPath = \"\"\n\n\
         [potential.gpr]\nsigmaLoFactor = 1\nenginePath = \"\"\n"
    ));
}

#[test]
fn a_value_out_of_range_is_refused_at_its_line() {
    let below = |limit: &str| format!("is below the inclusive minimum {limit}");
    let not_above = "is not above the exclusive minimum 0".to_string();
    for (name, given, shown, message) in [
        ("likelihoodNoiseVariance", "0.0", "0", &not_above),
        ("maxIterations", "0", "0", &below("1")),
        (
            "maxIterations",
            "2147483648",
            "2147483648",
            &"is above the inclusive maximum 2147483647".to_string(),
        ),
        ("functionTolerance", "0.0", "0", &not_above),
        ("solutionTolerance", "-0.001", "-0.001", &not_above),
        ("studentTShape", "0.0", "0", &not_above),
        ("studentTScale", "0.0", "0", &not_above),
        ("frozenActivationRadius", "-1.0", "-1", &below("0")),
        ("rffForceToleranceFraction", "-0.5", "-0.5", &below("0")),
        (
            "rffForceToleranceFraction",
            "1.0",
            "1",
            &"is not below the exclusive maximum 1".to_string(),
        ),
        ("jitterVariance", "-1e-6", "-0.000001", &below("0")),
    ] {
        assert_eq!(
            refused(&format!("{FITTED}{name} = {given}\n")),
            format!("job.toml:6:1: potential.gpr.model.{name}: value {shown} {message}")
        );
    }
    for name in ["sigmaLoFactor", "sigmaHiFactor"] {
        assert_eq!(
            refused(&format!("{LEARNING}{name} = 0\n")),
            format!("job.toml:11:1: potential.gpr.{name}: value 0 {not_above}")
        );
    }
}

#[test]
fn the_arm_takes_an_oracle_or_a_model() {
    assert_eq!(
        refused(ARM),
        "job.toml:2:1: potential.arm: arm gpr needs potential.gpr.oracle or potential.gpr.model"
    );
    assert_eq!(
        refused(&format!(
            "{ARM}\n[potential.gpr.oracle.builtin]\nname = \"lj\"\n\n\
             [potential.gpr.model]\ntrainingPath = \"rows.npz\"\n"
        )),
        "job.toml:5:1: potential.gpr.oracle.builtin.name: \
         set potential.gpr.oracle or potential.gpr.model, not both"
    );
    for line in [
        "sigmaLoFactor = 2.0",
        "sigmaHiFactor = 30.0",
        "certifyBelowForce = 0.01",
        "refitTrainingRevisions = 1",
        "enginePath = \"libgpr_engine.so\"",
    ] {
        let (name, _) = line.split_once(" = ").expect("a line with a value");
        assert_eq!(
            refused(&format!("{FITTED}\n[potential.gpr]\n{line}\n")),
            format!(
                "job.toml:8:1: potential.gpr.{name}: \
                 read with potential.gpr.oracle only, and potential.gpr.model is set"
            )
        );
    }
    // The rules belong to the arm.
    accepted("[potential]\narm = \"lj\"\n");
}

#[test]
fn a_model_comes_from_one_file() {
    let model = "[potential]\narm = \"gpr\"\n\n[potential.gpr.model]\n";
    assert_eq!(
        refused(&format!("{model}priorMean = \"morse\"\n")),
        "job.toml:5:1: potential.gpr.model.priorMean: \
         potential.gpr.model needs modelPath or trainingPath"
    );
    assert_eq!(
        refused(&format!("{RESTORED}trainingPath = \"rows.npz\"\n")),
        "job.toml:6:1: potential.gpr.model.trainingPath: set modelPath or trainingPath, not both"
    );
    for line in [
        "process = \"studentT\"",
        "fitObjective = \"marginalLikelihood\"",
        "priorMean = \"zbl\"",
        "likelihoodNoiseVariance = 1e-6",
        "maxIterations = 10",
        "functionTolerance = 1e-6",
        "solutionTolerance = 1e-6",
        "studentTShape = 1e-15",
        "studentTScale = 1e-15",
        "frozenActivationRadius = 5.0",
        "rffFeatures = 512",
        "rffForceToleranceFraction = 0.1",
        "useRigidNullDeflation = true",
    ] {
        let (name, _) = line.split_once(" = ").expect("a line with a value");
        assert_eq!(
            refused(&format!("{RESTORED}{line}\n")),
            format!(
                "job.toml:6:1: potential.gpr.model.{name}: \
                 read with trainingPath only, and modelPath is set"
            )
        );
    }
}

#[test]
fn a_fit_reads_only_what_its_process_and_features_allow() {
    for (lines, message) in [
        (
            "process = \"studentT\"\nfitObjective = \"marginalLikelihood\"\n",
            "fitObjective: value marginalLikelihood needs process = gaussian",
        ),
        (
            "process = \"studentT\"\nrffFeatures = \"autoSelect\"\n",
            "rffFeatures: value autoSelect needs process = gaussian",
        ),
        (
            "process = \"studentT\"\nuseRigidNullDeflation = true\n",
            "useRigidNullDeflation: value true needs process = gaussian",
        ),
        (
            "priorMean = \"constant\"\nstudentTShape = 2.0\n",
            "studentTShape: value 2 read with process = studentT only",
        ),
        (
            "priorMean = \"constant\"\nstudentTScale = 1e-15\n",
            "studentTScale: value 0.000000000000001 read with process = studentT only",
        ),
        (
            "rffFeatures = 512\nrffForceToleranceFraction = 0.1\n",
            "rffForceToleranceFraction: read with rffFeatures = autoSelect only",
        ),
    ] {
        assert_eq!(
            refused(&format!("{FITTED}{lines}")),
            format!("job.toml:7:1: potential.gpr.model.{message}")
        );
    }
    for features in ["\"auto\"", "0", "-1", "2147483648", "\"\""] {
        assert_eq!(
            refused(&format!("{FITTED}rffFeatures = {features}\n")),
            format!(
                "job.toml:6:1: potential.gpr.model.rffFeatures: expected disabled, autoSelect \
                 or a count from 1 to 2147483647, found `{}`",
                features.trim_matches('"')
            )
        );
    }
}

#[test]
fn the_gate_of_the_learning_surrogate_stays_ordered() {
    for (lines, at) in [
        ("sigmaHiFactor = 0.5\n", "11:1: potential.gpr.sigmaHiFactor"),
        (
            "sigmaHiFactor = 0.5\nsigmaLoFactor = 1.0\n",
            "12:1: potential.gpr.sigmaLoFactor",
        ),
    ] {
        assert_eq!(
            refused(&format!("{LEARNING}{lines}")),
            format!("job.toml:{at}: sigmaLoFactor 1 is above sigmaHiFactor 0.5")
        );
    }
    let mut live = accepted(LEARNING);
    let key = "potential.gpr.sigmaLoFactor";
    let refusal = apply_edit(
        &mut live,
        key,
        ParamValue::Float(30.0),
        EditOrigin::LiveCall,
    )
    .expect_err("above sigmaHiFactor")
    .to_string();
    assert!(
        refusal
            .ends_with("potential.gpr.sigmaLoFactor: sigmaLoFactor 30 is above sigmaHiFactor 20"),
        "{refusal}"
    );
    assert_eq!(value(&live, key), ParamValue::Float(1.0));
    apply_edit(&mut live, key, ParamValue::Float(3.0), EditOrigin::LiveCall).expect("in order");
    assert_eq!(value(&live, key), ParamValue::Float(3.0));
}

#[test]
fn a_running_model_changes_its_answers_and_not_its_fit() {
    let mut live = accepted(FITTED);
    apply_edit(
        &mut live,
        "potential.gpr.model.answerOutsideSupport",
        ParamValue::Bool(true),
        EditOrigin::LiveCall,
    )
    .expect("a live field");
    apply_edit(
        &mut live,
        "potential.gpr.model.maxIterations",
        ParamValue::Uint(10),
        EditOrigin::LiveCall,
    )
    .expect_err("a field of the fit");
}
