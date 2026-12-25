// Copyright 2023--present rgconf developers

use proptest::{prop_assert, prop_assert_eq};
use rgconf::catalog::catalog;
use rgconf::provenance::BlobAppend;
use rgconf::redact::redact_env;
use rgconf::sbom::parse_cyclonedx;
use rgconf::units::{gpridge_paper_force_ev_per_angstrom, Dimension, UNIT_ROUNDTRIP_ABS_TOLERANCE};
use rgconf::value::ScalarKind;
use rgconf::{
    apply_edit, convert, convert_stress, ConfigLayer, EditOrigin, ParamValue, Profile,
    ProvenanceLog, Resolver, RgConf, StressSign, Unit, ValueStatus, UPSTREAM_PATCHES,
};

fn resolved(profile: Profile) -> rgconf::Resolution {
    Resolver::new(profile)
        .resolve()
        .expect("schema defaults resolve")
}

fn field<'a>(resolution: &'a rgconf::Resolution, key: &str) -> &'a rgconf::resolve::ResolvedField {
    resolution
        .get(key)
        .unwrap_or_else(|| panic!("missing key {key}"))
}

#[test]
fn catalog_contains_the_real_authority_keys() {
    let cat = catalog().expect("catalog");
    for key in [
        "runtime.job",
        "runtime.temperatureK",
        "band.imageCount",
        "band.zoom.triggerForceEvPerAngstrom",
        "band.spring.constantEvPerAngstrom2",
        "band.spring.ewKMinEvPerAngstrom2",
        "optimizer.handoff.forceThresholdEvPerAngstrom",
        "optimizer.convergence.norm",
        "surrogateGp.modelProfile",
        "potential.arm",
        "gpridge.deprecated.ciStabilityCount",
    ] {
        assert!(cat.get(key).is_some(), "catalog missing {key}");
    }
}

#[test]
fn nested_declarations_resolve_to_leaf_specs() {
    let cat = catalog().expect("catalog");
    let kind = cat
        .get("potential.common.smearing.kind")
        .expect("potential.common.smearing.kind");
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
        .expect("potential.common.smearing.widthEv");
    assert_eq!(width.kind, ScalarKind::Float);
    assert_eq!(width.default_value, ParamValue::Float(0.0));
    let torch = cat
        .get("potential.metatomic.torchDeterminism")
        .expect("potential.metatomic.torchDeterminism");
    assert_eq!(
        torch.kind,
        ScalarKind::Enum(vec!["fast".into(), "deterministic".into()])
    );
    assert_eq!(torch.default_value, ParamValue::Text("fast".into()));
    let oracle = cat
        .get("potential.gpr.oracle.metatomic.torchDeterminism")
        .expect("potential.gpr.oracle.metatomic.torchDeterminism");
    assert_eq!(oracle.kind, torch.kind);
    assert_eq!(oracle.default_value, torch.default_value);
}

#[test]
fn canonical_profile_fills_derived_and_profile_values() {
    let resolution = resolved(Profile::RgconfCanonical);
    assert_eq!(
        field(&resolution, "runtime.job").value.to_string(),
        "minimization"
    );
    assert_eq!(
        field(&resolution, "runtime.temperatureK").value.to_string(),
        "300"
    );
    assert_eq!(
        field(&resolution, "band.imageCount").value,
        ParamValue::Uint(5)
    );
    assert_eq!(field(&resolution, "potential.arm").value.to_string(), "lj");
    assert_eq!(
        field(&resolution, "optimizer.convergence.norm")
            .value
            .to_string(),
        "maxAtomL2"
    );
    assert_eq!(
        field(&resolution, "band.convergence.norm")
            .value
            .to_string(),
        "maxAtomL2"
    );
    let force = match &field(&resolution, "band.convergence.forceToleranceEvPerAngstrom").value {
        ParamValue::Float(value) => *value,
        other => panic!("force is {other}"),
    };
    assert!((force - 0.01).abs() < UNIT_ROUNDTRIP_ABS_TOLERANCE);
    let zoom = match &field(&resolution, "band.zoom.triggerForceEvPerAngstrom").value {
        ParamValue::Float(value) => *value,
        other => panic!("zoom is {other}"),
    };
    assert!((zoom - 10.0 * force).abs() < UNIT_ROUNDTRIP_ABS_TOLERANCE);
    assert_eq!(
        field(&resolution, "band.zoom.triggerForceEvPerAngstrom").status,
        ValueStatus::DerivedFromUnset
    );
    let kmin = match &field(&resolution, "band.spring.ewKMinEvPerAngstrom2").value {
        ParamValue::Float(value) => *value,
        other => panic!("kmin is {other}"),
    };
    assert!((kmin - 0.5).abs() < UNIT_ROUNDTRIP_ABS_TOLERANCE);
    let view = RgConf::from_resolution(&resolution).expect("view");
    assert_eq!(view.band.image_count, 5);
    assert_eq!(view.runtime.temperature_k, 300.0);
    assert_eq!(view.units.angle, "radian");
    assert_eq!(view.units.pressure_stress, "evPerAngstrom3");
    assert_eq!(view.units.frequency, "invCm");
    assert_eq!(view.units.dipole, "debye");
}

#[test]
fn profiles_change_force_images_job_and_potential() {
    let paper = resolved(Profile::GpridgePaper);
    let paper_force = match &field(&paper, "band.convergence.forceToleranceEvPerAngstrom").value {
        ParamValue::Float(value) => *value,
        other => panic!("{other}"),
    };
    assert!(
        (paper_force - gpridge_paper_force_ev_per_angstrom()).abs() < UNIT_ROUNDTRIP_ABS_TOLERANCE
    );
    assert_eq!(field(&paper, "band.imageCount").value, ParamValue::Uint(10));
    assert_eq!(
        field(&paper, "surrogateGp.modelProfile").value.to_string(),
        "gprdZbl"
    );

    let legacy = resolved(Profile::GpridgeLegacyToml);
    let legacy_force = match &field(&legacy, "band.convergence.forceToleranceEvPerAngstrom").value {
        ParamValue::Float(value) => *value,
        other => panic!("{other}"),
    };
    assert!((legacy_force - 0.05).abs() < UNIT_ROUNDTRIP_ABS_TOLERANCE);
    assert_eq!(
        field(&legacy, "surrogateGp.modelProfile").value.to_string(),
        "extended"
    );

    let server = resolved(Profile::EonServerYaml);
    assert_eq!(
        field(&server, "runtime.job").value.to_string(),
        "akmcProcessSearch"
    );
    assert_eq!(
        field(&server, "potential.arm").value.to_string(),
        "external"
    );
    assert_eq!(
        field(&server, "optimizer.convergence.norm")
            .value
            .to_string(),
        "l2Euclidean"
    );
    assert_eq!(
        field(&server, "band.convergence.norm").value.to_string(),
        "maxAtomL2"
    );

    let eon = resolved(Profile::EonLegacyIni);
    assert_eq!(
        field(&eon, "band.convergence.forceToleranceEvPerAngstrom").status,
        ValueStatus::DerivedFromUnset
    );
    assert_eq!(
        field(&eon, "band.convergence.forceToleranceEvPerAngstrom").value,
        field(&eon, "optimizer.convergence.forceToleranceEvPerAngstrom").value
    );
}

#[test]
fn layered_precedence_and_equal_alias_origins() {
    let ini = "\
[Optimizer]\n\
max_iterations = 40\n\
[Nudged Elastic Band]\n\
images = 7\n\
";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "job.ini")
        .unwrap();
    resolver
        .merge_env([("RGCONF_BAND_IMAGE_COUNT", "11")])
        .unwrap();
    resolver
        .merge_args(&["--images".into(), "8".into()])
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "band.imageCount").value,
        ParamValue::Uint(10)
    );
    assert_eq!(
        field(&resolution, "band.imageCount").status,
        ValueStatus::LayeredOverride
    );
    assert_eq!(
        field(&resolution, "optimizer.convergence.maxIterations").value,
        ParamValue::Uint(40)
    );
    assert_eq!(
        field(&resolution, "band.convergence.maxIterations").status,
        ValueStatus::DefaultValue
    );
}

#[test]
fn env_var_overrides_job_file_and_loses_to_cli() {
    let mut env_wins = Resolver::new(Profile::RgconfCanonical);
    env_wins
        .merge_toml(
            ConfigLayer::JobConfigFile,
            "[band]\nimageCount = 7\n",
            "job.toml",
        )
        .unwrap();
    env_wins
        .merge_env([("RGCONF_BAND_IMAGE_COUNT", "11")])
        .unwrap();
    let res = env_wins.resolve().unwrap();
    assert_eq!(field(&res, "band.imageCount").value, ParamValue::Uint(11));
    assert_eq!(
        field(&res, "band.imageCount").layer,
        ConfigLayer::EnvironmentVar
    );

    env_wins
        .merge_args(&["--set".into(), "band.imageCount=13".into()])
        .unwrap();
    let res_cli = env_wins.resolve().unwrap();
    assert_eq!(
        field(&res_cli, "band.imageCount").value,
        ParamValue::Uint(13)
    );
    assert_eq!(
        field(&res_cli, "band.imageCount").layer,
        ConfigLayer::CliFlag
    );
}

#[test]
fn cli_image_transform_adds_two_and_env_loses_to_cli() {
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_toml(
            ConfigLayer::ProjectToml,
            "[band]\nnimages = 7\n",
            "proj.toml",
        )
        .unwrap();
    resolver
        .merge_args(&["--nimages".into(), "6".into()])
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "band.imageCount").value,
        ParamValue::Uint(8)
    );
}

#[test]
fn contradictory_aliases_name_both_keys() {
    let ini = "\
[run]\n\
max_iterations = 10\n\
[band]\n\
max_iterations = 40\n\
";
    let err = Resolver::new(Profile::RgconfCanonical)
        .merge_toml(ConfigLayer::JobConfigFile, ini, "job.toml")
        .unwrap_err();
    let text = err.to_string();
    assert!(
        text.contains("run") && text.contains("max_iterations"),
        "{text}"
    );
    assert!(text.contains("[band] max_iterations"), "{text}");
}

#[test]
fn equal_aliases_keep_both_origins() {
    let ini = "\
[run]\n\
max_iterations = 40\n\
[band]\n\
max_iterations = 40\n\
";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, ini, "job.toml")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    let via = &field(&resolution, "band.convergence.maxIterations").via;
    assert!(via.contains("[run] max_iterations"), "{via}");
    assert!(via.contains("[band] max_iterations"), "{via}");
}

#[test]
fn bounds_error_names_the_file_line() {
    let ini = "[Optimizer]\nconverged_force = 0\n";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "job.ini")
        .unwrap();
    let err = resolver.resolve().unwrap_err();
    let text = err.to_string();
    assert!(text.contains("job.ini:2"), "{text}");
    assert!(
        text.contains("optimizer.convergence.forceToleranceEvPerAngstrom"),
        "{text}"
    );
}

#[test]
fn negative_unsigned_is_rejected() {
    let err = Resolver::new(Profile::RgconfCanonical)
        .merge_args(&["--set".into(), "band.imageCount=-3".into()])
        .unwrap_err();
    let text = err.to_string();
    assert!(text.contains("negative"), "{text}");
    assert!(text.contains("band.imageCount"), "{text}");
}

#[test]
fn refine_follows_the_active_job() {
    let neb = "\
[Main]\n\
job = nudged_elastic_band\n\
[Refine]\n\
opt_method = cg\n\
threshold = 0.2\n\
";
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, neb, "client.ini")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "band.refine.handoff.secondaryMethod")
            .value
            .to_string(),
        "cg"
    );
    assert_eq!(
        field(&resolution, "band.refine.handoff.enabled").value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(
            &resolution,
            "band.refine.handoff.forceThresholdEvPerAngstrom"
        )
        .value,
        ParamValue::Float(0.2)
    );
    assert_eq!(
        field(&resolution, "optimizer.handoff.enabled").value,
        ParamValue::Bool(false)
    );

    let mini = "[Refine]\nopt_method = fire\nthreshold = 0.25\n";
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, mini, "client.ini")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "optimizer.handoff.secondaryMethod")
            .value
            .to_string(),
        "fire"
    );
    assert_eq!(
        field(&resolution, "optimizer.handoff.enabled").value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(&resolution, "band.refine.handoff.enabled").value,
        ParamValue::Bool(false)
    );
}

#[test]
fn user_optimizer_force_is_inherited_by_the_eon_band() {
    let ini = "[Optimizer]\nconverged_force = 0.03\n";
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "client.ini")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "band.convergence.forceToleranceEvPerAngstrom").value,
        ParamValue::Float(0.03)
    );
    assert_eq!(
        field(
            &resolution,
            "optimizer.convergence.forceToleranceEvPerAngstrom"
        )
        .status,
        ValueStatus::ExplicitlySet
    );
}

#[test]
fn deprecated_alias_still_loads() {
    let toml = "[band]\nci_stability_count = 4\n";
    let mut resolver = Resolver::new(Profile::GpridgeLegacyToml);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, toml, "job.toml")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    let found = field(&resolution, "gpridge.deprecated.ciStabilityCount");
    assert_eq!(found.value, ParamValue::Uint(4));
    assert_eq!(found.status, ValueStatus::DeprecatedAlias);
}

#[test]
fn third_party_extension_key_is_kept() {
    let ini = "[ext.acme]\nalpha = 1.5\n";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "ext.ini")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "ext.acme.alpha").value,
        ParamValue::Float(1.5)
    );
}

#[test]
fn restart_only_edits_need_a_checkpoint_origin() {
    let mut resolution = resolved(Profile::RgconfCanonical);
    let err = apply_edit(
        &mut resolution,
        "runtime.job",
        ParamValue::Text("saddleSearch".into()),
        EditOrigin::LiveCall,
    )
    .unwrap_err();
    assert!(err.to_string().contains("restartOnly"), "{err}");
    let edit = apply_edit(
        &mut resolution,
        "runtime.job",
        ParamValue::Text("saddleSearch".into()),
        EditOrigin::CheckpointRestart,
    )
    .unwrap();
    assert_eq!(edit.next, "saddleSearch");
    assert_eq!(
        field(&resolution, "runtime.job").status,
        ValueStatus::MutatedMidRun
    );

    let edit = apply_edit(
        &mut resolution,
        "band.imageCount",
        ParamValue::Uint(9),
        EditOrigin::LiveCall,
    )
    .unwrap();
    assert!(edit
        .actions
        .iter()
        .any(|action| action.name() == "redistributeBandImages"));
}

#[test]
fn repeated_runtime_edits_are_ordered_in_the_edit_log() {
    let mut resolution = resolved(Profile::RgconfCanonical);
    apply_edit(
        &mut resolution,
        "runtime.temperatureK",
        ParamValue::Float(250.0),
        EditOrigin::LiveCall,
    )
    .unwrap();
    apply_edit(
        &mut resolution,
        "runtime.temperatureK",
        ParamValue::Float(275.0),
        EditOrigin::LiveCall,
    )
    .unwrap();
    assert_eq!(resolution.edits.len(), 2);
    assert_eq!(resolution.edits[0].previous, "300");
    assert_eq!(resolution.edits[0].next, "250");
    assert_eq!(resolution.edits[1].previous, "250");
    assert_eq!(resolution.edits[1].next, "275");
}

#[test]
fn provenance_leaves_match_rfc9162_and_the_gap_has_a_name() {
    let resolution = resolved(Profile::RgconfCanonical);
    let mut log = ProvenanceLog::open().unwrap();
    log.append_config(&resolution).unwrap();
    let components = parse_cyclonedx(
        r#"{"components":[
            {"name":"rgconf","version":"0.1.0","purl":"pkg:cargo/rgconf@0.1.0"},
            {"name":"numpy","version":"2.0.0","purl":"pkg:pypi/numpy@2.0.0"},
            {"name":"archive","version":"1","purl":"pkg:generic/archive@1"}
        ]}"#,
    )
    .unwrap();
    assert_eq!(components.len(), 3);
    log.append_sbom(&components).unwrap();
    log.append_archive("run.tar", b"sha256:abc").unwrap();
    assert!(log.root_matches_rfc9162());
    assert!(log.inclusion_ok(0));
    assert!(log.inclusion_ok(2));
    let huge = vec![0u8; 70_000];
    let index = log.put_blob_and_append(&huge).unwrap();
    assert_eq!(log.record(index).unwrap(), Some(huge));
    assert!(log.root_matches_rfc9162());
    let missing: Vec<&str> = UPSTREAM_PATCHES.iter().map(|(what, _)| *what).collect();
    assert_eq!(missing, ["rfc9162-c-abi and rfc9162-py"]);
}

#[test]
fn redact_keeps_stack_variables_and_blanks_secrets() {
    let kept = redact_env([
        ("PATH", "/usr/bin"),
        ("OMP_NUM_THREADS", "4"),
        ("RGCONF_BAND_IMAGE_COUNT", "8"),
        ("MLFLOW_TRACKING_TOKEN", "secret-token"),
        ("AWS_SECRET_ACCESS_KEY", "secret-key"),
        ("SLURM_JOB_ID", "12"),
    ]);
    assert!(kept.iter().all(|(key, _)| key != "PATH"));
    assert!(kept
        .iter()
        .any(|(key, value)| key == "OMP_NUM_THREADS" && value == "4"));
    assert!(kept
        .iter()
        .any(|(key, value)| key == "RGCONF_BAND_IMAGE_COUNT" && value == "8"));
    assert!(kept
        .iter()
        .any(|(key, value)| key == "MLFLOW_TRACKING_TOKEN" && value == "redacted"));
    assert!(kept
        .iter()
        .any(|(key, value)| key == "AWS_SECRET_ACCESS_KEY" && value == "redacted"));
    assert!(kept
        .iter()
        .any(|(key, value)| key == "SLURM_JOB_ID" && value == "12"));
}

#[test]
fn public_config_setters_round_trip() {
    let config = RgConf::default()
        .with_runtime(rgconf::RuntimeConfig::default().with_temperature_k(10.0))
        .with_band(rgconf::BandConfig::default().with_image_count(9));
    assert_eq!(config.runtime.temperature_k, 10.0);
    assert_eq!(config.band.image_count, 9);
}

#[test]
fn unit_round_trip_and_stress_sign() {
    let back = convert(1.5, Unit::Angstrom, Unit::Bohr).unwrap();
    let home = convert(back, Unit::Bohr, Unit::Angstrom).unwrap();
    assert!((home - 1.5).abs() < UNIT_ROUNDTRIP_ABS_TOLERANCE);
    let flipped = convert_stress(
        2.0,
        Unit::EvPerAngstrom3,
        StressSign::CauchyPositiveTensile,
        Unit::Gpa,
        StressSign::VirialPositiveCompressive,
    )
    .unwrap();
    let plain = convert(2.0, Unit::EvPerAngstrom3, Unit::Gpa).unwrap();
    assert!((flipped + plain).abs() < UNIT_ROUNDTRIP_ABS_TOLERANCE);
    assert!(convert(1.0, Unit::Debye, Unit::InvCm).is_err());
    assert_eq!(Unit::InvCm.dimension(), Dimension::Frequency);
    assert_eq!(Unit::Debye.dimension(), Dimension::Dipole);
    assert_eq!(
        rgconf::units::ATOMIC_TIME_UNIT_IN_FEMTOSECONDS,
        0.024188843265857
    );
}

#[test]
fn lineb_eon_defaults_and_units_resolve() {
    let cat = catalog().expect("catalog");
    let energy = cat.get("lineb.energyEv").expect("energyEv");
    assert_eq!(energy.unit, "ev");
    assert_eq!(energy.type_name, "Common.OptFloat64");
    let opt = cat.get("lineb.optTolSqrtEv").expect("optTolSqrtEv");
    assert_eq!(opt.unit, "sqrtEv");
    assert_eq!(opt.dimension, "massWeightedForce");
    assert_eq!(opt.type_name, "Common.OptFloat64");
    let perp = cat.get("lineb.perpTolSqrtEv").expect("perpTolSqrtEv");
    assert_eq!(perp.unit, "sqrtEv");

    let resolution = resolved(Profile::EonLegacyIni);
    assert_eq!(
        field(&resolution, "lineb.optTolSqrtEv").value,
        ParamValue::Float(1e-3)
    );
    assert_eq!(
        field(&resolution, "lineb.optTolSqrtEv").status,
        ValueStatus::DerivedFromUnset
    );
    assert_eq!(
        field(&resolution, "lineb.perpTolSqrtEv").value,
        ParamValue::Float(1e-3)
    );
    assert_eq!(
        field(&resolution, "lineb.spring").value,
        ParamValue::Float(0.1)
    );
    assert_eq!(
        field(&resolution, "lineb.endpointScale").value,
        ParamValue::Float(0.2)
    );
    assert_eq!(
        field(&resolution, "lineb.timeStep").value,
        ParamValue::Float(0.1)
    );
    assert_eq!(
        field(&resolution, "lineb.maxMove").value,
        ParamValue::Float(0.2)
    );
    assert_eq!(
        field(&resolution, "lineb.turningWidth").value,
        ParamValue::Float(1e-3)
    );
    assert_eq!(
        field(&resolution, "lineb.hbar").value,
        ParamValue::Float(0.06465415129579072)
    );
    assert_eq!(
        field(&resolution, "lineb.boltzmann").value,
        ParamValue::Float(8.617333262145177e-5)
    );
    assert_eq!(
        field(&resolution, "lineb.quadraturePairs").value,
        ParamValue::Uint(4)
    );
    assert_eq!(
        field(&resolution, "lineb.maxSteps").value,
        ParamValue::Uint(1000)
    );
    assert_eq!(field(&resolution, "lineb.beads").value, ParamValue::Uint(0));
    assert_eq!(
        field(&resolution, "lineb.molecular").value,
        ParamValue::Bool(false)
    );
    assert_eq!(
        field(&resolution, "lineb.initialPath").value,
        ParamValue::Text(String::new())
    );
    // energyEv stays OptFloat64; unset resolves to eOn's wire 0.0 (not a
    // invented barrier height). Presence is the Cap'n Proto union + type_name.
    assert_eq!(
        field(&resolution, "lineb.energyEv").value,
        ParamValue::Float(0.0)
    );
    assert_eq!(
        field(&resolution, "lineb.energyEv").status,
        ValueStatus::DefaultValue
    );
    assert_eq!(Unit::parse("sqrtEv"), Some(Unit::SqrtEv));
}

#[test]
fn lineb_working_ini_matches_eon_keys() {
    // INI shape accepted by eOn ParametersINI.cpp [Lineb] (904ad4f27).
    let ini = "\
[Main]\n\
job = lineb\n\
\n\
[Lineb]\n\
initial_path = neb.con\n\
energy = 0.25\n\
opt_tol = 0.01\n\
perp_tol = 0.02\n\
beads = 0\n\
molecular = false\n\
spring = 0.1\n\
endpoint_scale = 0.2\n\
time_step = 0.1\n\
max_move = 0.2\n\
turning_width = 0.001\n\
max_steps = 400\n\
";
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "lineb.ini")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(field(&resolution, "runtime.job").value.to_string(), "lineb");
    assert_eq!(
        field(&resolution, "lineb.initialPath").value,
        ParamValue::Text("neb.con".into())
    );
    assert_eq!(
        field(&resolution, "lineb.energyEv").value,
        ParamValue::Float(0.25)
    );
    assert_eq!(
        field(&resolution, "lineb.optTolSqrtEv").value,
        ParamValue::Float(0.01)
    );
    assert_eq!(
        field(&resolution, "lineb.perpTolSqrtEv").value,
        ParamValue::Float(0.02)
    );
    assert_eq!(field(&resolution, "lineb.beads").value, ParamValue::Uint(0));
    assert_eq!(
        field(&resolution, "lineb.molecular").value,
        ParamValue::Bool(false)
    );
    assert_eq!(
        field(&resolution, "lineb.maxSteps").value,
        ParamValue::Uint(400)
    );
}

#[test]
fn lineb_example_ini_file_resolves() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/lineb.ini");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|err| {
        panic!("read {}: {err}", path.display());
    });
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, &text, path.to_str().unwrap())
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(field(&resolution, "runtime.job").value.to_string(), "lineb");
    assert_eq!(
        field(&resolution, "lineb.initialPath").value,
        ParamValue::Text("neb.con".into())
    );
    assert_eq!(
        field(&resolution, "lineb.energyEv").value,
        ParamValue::Float(0.25)
    );
    assert_eq!(
        field(&resolution, "lineb.optTolSqrtEv").value,
        ParamValue::Float(0.01)
    );
    assert_eq!(
        field(&resolution, "lineb.perpTolSqrtEv").value,
        ParamValue::Float(0.01)
    );
    assert_eq!(field(&resolution, "lineb.beads").value, ParamValue::Uint(0));
    assert_eq!(
        field(&resolution, "lineb.molecular").value,
        ParamValue::Bool(false)
    );
    assert_eq!(
        field(&resolution, "lineb.hbar").value,
        ParamValue::Float(0.06465415129579072)
    );
    assert_eq!(
        field(&resolution, "lineb.boltzmann").value,
        ParamValue::Float(8.617333262145177e-5)
    );
}

/// The eOn server sections `[AKMC]`, `[Coarse Graining]` and `[amsel]`:
/// section, INI key, canonical key, default, a non-default INI value and
/// what it resolves to. Keys and defaults are those of eOn's
/// `eon/config.yaml`, which `eon/config.py` reads at run time.
fn eon_server_section_rows() -> Vec<(
    &'static str,
    &'static str,
    &'static str,
    ParamValue,
    &'static str,
    ParamValue,
)> {
    vec![
        (
            "AKMC",
            "confidence",
            "akmc.confidence",
            ParamValue::Float(0.99),
            "0.95",
            ParamValue::Float(0.95),
        ),
        (
            "AKMC",
            "server_side_process_search",
            "akmc.serverSideProcessSearch",
            ParamValue::Bool(false),
            "true",
            ParamValue::Bool(true),
        ),
        (
            "AKMC",
            "max_kmc_steps",
            "akmc.maxKmcSteps",
            ParamValue::Uint(0),
            "250",
            ParamValue::Uint(250),
        ),
        (
            "AKMC",
            "confidence_scheme",
            "akmc.confidenceScheme",
            ParamValue::Text("old".into()),
            "amsel",
            ParamValue::Text("amsel".into()),
        ),
        (
            "AKMC",
            "thermally_accessible_window",
            "akmc.thermallyAccessibleWindow",
            ParamValue::Float(20.0),
            "25",
            ParamValue::Float(25.0),
        ),
        (
            "AKMC",
            "thermally_accessible_buffer",
            "akmc.thermallyAccessibleBuffer",
            ParamValue::Float(0.0),
            "1.5",
            ParamValue::Float(1.5),
        ),
        (
            "AKMC",
            "confidence_correction",
            "akmc.confidenceCorrection",
            ParamValue::Bool(false),
            "true",
            ParamValue::Bool(true),
        ),
        (
            "AKMC",
            "max_rate",
            "akmc.maxRatePerSecond",
            ParamValue::Float(0.0),
            "1e12",
            ParamValue::Float(1e12),
        ),
        (
            "AKMC",
            "eq_rate",
            "akmc.eqRatePerSecond",
            ParamValue::Float(0.0),
            "1e10",
            ParamValue::Float(1e10),
        ),
        (
            "Coarse Graining",
            "use_mcamc",
            "coarseGraining.useMcamc",
            ParamValue::Bool(false),
            "true",
            ParamValue::Bool(true),
        ),
        (
            "Coarse Graining",
            "state_file",
            "coarseGraining.stateFile",
            ParamValue::Text("superbasin".into()),
            "basins",
            ParamValue::Text("basins".into()),
        ),
        (
            "Coarse Graining",
            "superbasin_scheme",
            "coarseGraining.superbasinScheme",
            ParamValue::Text("transition_counting".into()),
            "energy_level",
            ParamValue::Text("energy_level".into()),
        ),
        (
            "Coarse Graining",
            "max_size",
            "coarseGraining.maxSize",
            ParamValue::Uint(0),
            "40",
            ParamValue::Uint(40),
        ),
        (
            "Coarse Graining",
            "number_of_transitions",
            "coarseGraining.numberOfTransitions",
            ParamValue::Uint(5),
            "8",
            ParamValue::Uint(8),
        ),
        (
            "Coarse Graining",
            "energy_increment",
            "coarseGraining.energyIncrementEv",
            ParamValue::Float(0.01),
            "0.02",
            ParamValue::Float(0.02),
        ),
        (
            "Coarse Graining",
            "rate_threshold",
            "coarseGraining.rateThresholdPerSecond",
            ParamValue::Float(1.0e9),
            "2.0e8",
            ParamValue::Float(2.0e8),
        ),
        (
            "Coarse Graining",
            "superbasin_confidence",
            "coarseGraining.superbasinConfidence",
            ParamValue::Bool(true),
            "false",
            ParamValue::Bool(false),
        ),
        (
            "Coarse Graining",
            "use_askmc",
            "coarseGraining.useAskmc",
            ParamValue::Bool(false),
            "true",
            ParamValue::Bool(true),
        ),
        (
            "Coarse Graining",
            "askmc_confidence",
            "coarseGraining.askmcConfidence",
            ParamValue::Float(0.9),
            "0.8",
            ParamValue::Float(0.8),
        ),
        (
            "Coarse Graining",
            "askmc_barrier_raise_param",
            "coarseGraining.askmcBarrierRaiseParam",
            ParamValue::Float(1.5),
            "1.25",
            ParamValue::Float(1.25),
        ),
        (
            "Coarse Graining",
            "askmc_high_barrier_def",
            "coarseGraining.askmcHighBarrierDef",
            ParamValue::Float(2.0),
            "3.0",
            ParamValue::Float(3.0),
        ),
        (
            "Coarse Graining",
            "askmc_barrier_test_on",
            "coarseGraining.askmcBarrierTestOn",
            ParamValue::Bool(true),
            "false",
            ParamValue::Bool(false),
        ),
        (
            "Coarse Graining",
            "askmc_connections_test_on",
            "coarseGraining.askmcConnectionsTestOn",
            ParamValue::Bool(false),
            "true",
            ParamValue::Bool(true),
        ),
        (
            "amsel",
            "discover_decide",
            "amsel.discoverDecide",
            ParamValue::Bool(false),
            "true",
            ParamValue::Bool(true),
        ),
        (
            "amsel",
            "e_min_init",
            "amsel.eMinInitEv",
            ParamValue::Float(0.5),
            "0.4",
            ParamValue::Float(0.4),
        ),
        (
            "amsel",
            "e_min_step",
            "amsel.eMinStepEv",
            ParamValue::Float(0.05),
            "0.025",
            ParamValue::Float(0.025),
        ),
        (
            "amsel",
            "e_min_floor",
            "amsel.eMinFloorEv",
            ParamValue::Float(0.05),
            "0.1",
            ParamValue::Float(0.1),
        ),
        (
            "amsel",
            "cv_threshold",
            "amsel.cvThreshold",
            ParamValue::Float(10.0),
            "4.0",
            ParamValue::Float(4.0),
        ),
        (
            "amsel",
            "on_error",
            "amsel.onError",
            ParamValue::Text("fallback_single".into()),
            "raise",
            ParamValue::Text("raise".into()),
        ),
        (
            "amsel",
            "state_confidence",
            "amsel.stateConfidence",
            ParamValue::Text("heuristic".into()),
            "good-turing",
            ParamValue::Text("good-turing".into()),
        ),
        (
            "amsel",
            "reverse_barrier_tolerance",
            "amsel.reverseBarrierToleranceEv",
            ParamValue::Float(0.02),
            "0.03",
            ParamValue::Float(0.03),
        ),
        (
            "amsel",
            "displacement",
            "amsel.displacement",
            ParamValue::Text("eon".into()),
            "direction_cover",
            ParamValue::Text("direction_cover".into()),
        ),
        (
            "amsel",
            "active_atoms",
            "amsel.activeAtoms",
            ParamValue::Text("decaf_clustering".into()),
            "median_outlier",
            ParamValue::Text("median_outlier".into()),
        ),
        (
            "amsel",
            "direction_seed",
            "amsel.directionSeed",
            ParamValue::Uint(0),
            "17",
            ParamValue::Uint(17),
        ),
        (
            "amsel",
            "discover_wait_for_confidence",
            "amsel.discoverWaitForConfidence",
            ParamValue::Bool(false),
            "true",
            ParamValue::Bool(true),
        ),
    ]
}

#[test]
fn eon_server_sections_hold_the_eon_defaults() {
    let cat = catalog().expect("catalog");
    for profile in [
        Profile::RgconfCanonical,
        Profile::EonLegacyIni,
        Profile::EonServerYaml,
    ] {
        let resolution = resolved(profile);
        for (section, ini_key, key, default, _, _) in eon_server_section_rows() {
            assert_eq!(
                field(&resolution, key).value,
                default,
                "{key} under {}",
                profile.name()
            );
            let spec = cat.get(key).unwrap_or_else(|| panic!("missing spec {key}"));
            assert_eq!(spec.default_value, default, "{key}");
            assert!(
                spec.aliases.iter().any(|alias| alias.format == "ini"
                    && alias.section == section
                    && alias.key == ini_key),
                "{key} lacks the alias [{section}] {ini_key}"
            );
        }
    }
}

#[test]
fn eon_server_sections_cover_every_key_of_their_struct() {
    let cat = catalog().expect("catalog");
    let rows = eon_server_section_rows();
    for (prefix, count) in [("akmc.", 9), ("coarseGraining.", 14), ("amsel.", 12)] {
        let mut expected: Vec<&str> = rows
            .iter()
            .map(|row| row.2)
            .filter(|key| key.starts_with(prefix))
            .collect();
        expected.sort_unstable();
        assert_eq!(expected.len(), count, "{prefix}");
        let mut found: Vec<&str> = cat
            .params
            .iter()
            .map(|spec| spec.key.as_str())
            .filter(|key| key.starts_with(prefix))
            .collect();
        found.sort_unstable();
        assert_eq!(found, expected, "{prefix}");
    }
}

#[test]
fn eon_server_sections_load_from_ini() {
    let mut text = String::new();
    let mut section = "";
    for (name, ini_key, _, _, raw, _) in eon_server_section_rows() {
        if name != section {
            text.push_str(&format!("[{name}]\n"));
            section = name;
        }
        text.push_str(&format!("{ini_key} = {raw}\n"));
    }
    let mut resolver = Resolver::new(Profile::EonServerYaml);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, &text, "config.ini")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    for (_, _, key, _, _, expected) in eon_server_section_rows() {
        assert_eq!(field(&resolution, key).value, expected, "{key}");
        assert_eq!(
            field(&resolution, key).status,
            ValueStatus::ExplicitlySet,
            "{key}"
        );
    }
}

#[test]
fn eon_thermal_window_is_a_multiple_of_kt() {
    let cat = catalog().expect("catalog");
    for key in [
        "akmc.thermallyAccessibleWindow",
        "akmc.thermallyAccessibleBuffer",
    ] {
        let spec = cat.get(key).unwrap_or_else(|| panic!("missing spec {key}"));
        assert_eq!(spec.dimension, "dimensionless", "{key}");
        assert_eq!(spec.unit, "none", "{key}");
    }
    assert!(cat.get("akmc.thermallyAccessibleWindowEv").is_none());
}

#[test]
fn boltzmann_defaults_are_the_si_value() {
    // k_B / e = 1.380649e-23 / 1.602176634e-19 = 8.617333262145177433...e-5 eV/K;
    // the nearest double is 0x3F16_96FE_94E2_CF9E.
    const SI_BITS: u64 = 0x3F16_96FE_94E2_CF9E;
    assert_eq!(8.617333262145177e-5_f64.to_bits(), SI_BITS);
    let resolution = resolved(Profile::RgconfCanonical);
    for key in ["dynamics.boltzmannConstantEvPerK", "lineb.boltzmann"] {
        match field(&resolution, key).value {
            ParamValue::Float(value) => assert_eq!(value.to_bits(), SI_BITS, "{key} = {value:e}"),
            ref other => panic!("{key} is not a float: {other:?}"),
        }
    }
}

#[test]
fn lineb_overlay_overrides_energy_and_tolerances() {
    let base = "\
[Main]\n\
job = lineb\n\
[Lineb]\n\
energy = 0.5\n\
opt_tol = 1e-3\n\
perp_tol = 1e-3\n\
initial_path = seed.con\n\
";
    let overlay = "\
[Lineb]\n\
energy = 1.25\n\
opt_tol = 5e-4\n\
beads = 32\n\
molecular = true\n\
";
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::ProjectToml, base, "base.ini")
        .unwrap();
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, overlay, "overlay.ini")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "lineb.energyEv").value,
        ParamValue::Float(1.25)
    );
    assert_eq!(
        field(&resolution, "lineb.energyEv").status,
        ValueStatus::LayeredOverride
    );
    assert_eq!(
        field(&resolution, "lineb.optTolSqrtEv").value,
        ParamValue::Float(5e-4)
    );
    assert_eq!(
        field(&resolution, "lineb.beads").value,
        ParamValue::Uint(32)
    );
    assert_eq!(
        field(&resolution, "lineb.molecular").value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(&resolution, "lineb.initialPath").value,
        ParamValue::Text("seed.con".into())
    );
}

#[test]
fn lineb_job_distinguishes_missing_energy_from_explicit_zero() {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, "[Main]\njob = lineb", "job.ini")
        .unwrap();
    assert!(resolver
        .resolve()
        .unwrap_err()
        .to_string()
        .contains("requires an explicit [Lineb] energy"));
    resolver
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Lineb]\nenergy = 0",
            "energy.ini",
        )
        .unwrap();
    assert_eq!(
        field(&resolver.resolve().unwrap(), "lineb.energyEv").value,
        ParamValue::Float(0.0)
    );
}

#[test]
fn a_single_bead_cannot_form_a_periodic_orbit() {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Lineb]\nbeads = 1",
            "one-bead.ini",
        )
        .unwrap();
    let message = resolver.resolve().unwrap_err().to_string();
    assert!(message.contains("lineb.beads"), "{message}");
}

#[test]
fn lineb_rejects_invalid_turning_width() {
    let ini = "[Lineb]\nturning_width = 1.5\n";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "bad-lineb.ini")
        .unwrap();
    let err = resolver.resolve().unwrap_err();
    let text = err.to_string();
    assert!(text.contains("lineb.turningWidth"), "{text}");
}

#[test]
fn lineb_rejects_nonpositive_spring() {
    let ini = "[Lineb]\nspring = 0\n";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "bad-spring.ini")
        .unwrap();
    let err = resolver.resolve().unwrap_err();
    let text = err.to_string();
    assert!(text.contains("lineb.spring"), "{text}");
}

proptest::proptest! {
    #[test]
    fn precedence_highest_layer_wins(file in 3u64..30, env in 3u64..30, cli in 3u64..30) {
        let mut resolver = Resolver::new(Profile::RgconfCanonical);
        resolver.merge_args(&["--set".to_string(), format!("band.imageCount={file}")]).unwrap();
        let mut lower = Resolver::new(Profile::RgconfCanonical);
        lower.merge_env([("RGCONF_BAND_IMAGE_COUNT", env.to_string().as_str())]).unwrap();
        lower.merge_args(&["--set".to_string(), format!("band.imageCount={cli}")]).unwrap();
        let won = lower.resolve().unwrap();
        prop_assert_eq!(field(&won, "band.imageCount").value.clone(), ParamValue::Uint(cli));
        let _ = file;
        let _ = resolver;
    }

    #[test]
    fn unit_pairs_round_trip(value in 0.25f64..25.0) {
        let pairs = [
            (Unit::Angstrom, Unit::Bohr),
            (Unit::Ev, Unit::Hartree),
            (Unit::Femtosecond, Unit::Picosecond),
            (Unit::EvPerAngstrom, Unit::HartreePerBohr),
            (Unit::Degree, Unit::Radian),
            (Unit::EvPerAngstrom3, Unit::Gpa),
        ];
        for (from, to) in pairs {
            let converted = convert(value, from, to).unwrap();
            let home = convert(converted, to, from).unwrap();
            prop_assert!((home - value).abs() < UNIT_ROUNDTRIP_ABS_TOLERANCE, "{} -> {}", from.name(), to.name());
        }
    }
}

#[test]
fn orca_arm_describes_every_orcac_setting() {
    let cat = catalog().expect("catalog");
    for (key, default) in [
        ("potential.orca.method", ParamValue::Text(String::new())),
        ("potential.orca.multiplicity", ParamValue::Int(1)),
        ("potential.orca.nprocs", ParamValue::Int(1)),
        ("potential.orca.maxcoreMb", ParamValue::Int(1024)),
        ("potential.orca.restart", ParamValue::Bool(true)),
        ("potential.orca.keepFiles", ParamValue::Bool(false)),
        ("potential.orca.timeoutS", ParamValue::Float(3600.0)),
    ] {
        let spec = cat
            .get(key)
            .unwrap_or_else(|| panic!("catalog missing {key}"));
        assert_eq!(spec.default_value, default, "{key}");
    }
    for key in [
        "potential.orca.executable",
        "potential.orca.basis",
        "potential.orca.keywords",
        "potential.orca.charge",
        "potential.orca.scratchDir",
    ] {
        assert!(cat.get(key).is_some(), "catalog missing {key}");
    }
}

#[test]
fn consolidated_arms_and_renumbered_rgconf_arms_keep_their_names() {
    let cat = catalog().expect("catalog");
    for key in [
        "potential.mullerBrown.amplitude",
        "potential.d2.s6",
        "potential.d2cpmd.symmetry",
        "potential.d4.periodic",
        "potential.plugin.libraryPath",
        "potential.plugin.pluginName",
        "potential.gpr.oracle.metatomic.torchDeterminism",
    ] {
        assert!(cat.get(key).is_some(), "catalog missing {key}");
    }
}

#[test]
fn orca_arm_resolves_from_toml() {
    let toml = "[potential]\narm = \"orca\"\n\n[potential.orca]\nmethod = \"UKS PBE0\"\nbasis = \"cc-pVDZ\"\nmaxcoreMb = 3700\nnprocs = 64\n";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, toml, "job.toml")
        .expect("orca configuration");
    let resolution = resolver.resolve().expect("resolved orca arm");
    assert_eq!(
        field(&resolution, "potential.arm").value.to_string(),
        "orca"
    );
    assert_eq!(
        field(&resolution, "potential.orca.method")
            .value
            .to_string(),
        "UKS PBE0"
    );
    assert_eq!(
        field(&resolution, "potential.orca.maxcoreMb").value,
        ParamValue::Int(3700)
    );
    assert_eq!(
        field(&resolution, "potential.orca.nprocs").value,
        ParamValue::Int(64)
    );
}

/// A stochastic energy travels with its standard error and sample count,
/// and a backend without forces says so. The members sit after the ones a
/// minor 4 peer compiled, so such a peer reads and writes the old layout
/// and a newer reader sees the defaults.
#[test]
fn stochastic_energy_members_follow_the_minor_4_layout() {
    let schema = include_str!("../schema/potential.capnp");
    for line in [
        "  forceEvalCount @32 :UInt64 = 1;",
        "  energyUncertainty @33 :Float64 = 0;",
        "  energySamples @34 :UInt64 = 0;",
        "  forcesValid @35 :Bool = true;",
        "  buildRevision  @19 :Text;",
        "  energyStochastic @20 :Bool = false;",
        "    orca      @31 :ORCAParams;",
        "    qmcpack   @32 :QmcpackParams;",
    ] {
        assert!(schema.contains(line), "missing {line}");
    }
    let start = schema
        .find("struct QmcpackParams {")
        .expect("QmcpackParams");
    let body = &schema[start..];
    let body = &body[..body.find("\n}\n").expect("end of QmcpackParams")];
    let fields: Vec<&str> = body
        .lines()
        .skip(1)
        .map(|line| line.split('#').next().expect("line").trim())
        .filter(|line| !line.is_empty())
        .collect();
    assert_eq!(
        fields,
        [
            "command          @0 :List(Text);",
            "systemTemplatePath @1 :Text;",
            "method           @2 :Text = \"dmc\";",
            "walkers          @3 :UInt32 = 0;",
            "timeStep         @4 :Float64 = 0;",
            "targetEnergyUncertainty @5 :Float64 = 0;",
            "maxBlocks        @6 :UInt32 = 0;",
            "equilibrationBlocks @7 :UInt32 = 0;",
            "energyUnit       @8 :Text = \"hartree\";",
            "workDir          @9 :Text = \"\";",
            "orbitalFileTemplate @10 :Text = \"\";",
            "sectionTemplatePath @11 :Text;",
            "blocksPerSection @12 :UInt32 = 0;",
            "stepsPerBlock    @13 :UInt32 = 0;",
        ]
    );
}

#[test]
fn qmcpack_arm_resolves_from_toml() {
    let cat = catalog().expect("catalog");
    for key in [
        "potential.qmcpack.command",
        "potential.qmcpack.systemTemplatePath",
        "potential.qmcpack.sectionTemplatePath",
        "potential.qmcpack.blocksPerSection",
        "potential.qmcpack.stepsPerBlock",
        "potential.qmcpack.method",
        "potential.qmcpack.walkers",
        "potential.qmcpack.timeStep",
        "potential.qmcpack.targetEnergyUncertainty",
        "potential.qmcpack.maxBlocks",
        "potential.qmcpack.equilibrationBlocks",
        "potential.qmcpack.energyUnit",
        "potential.qmcpack.workDir",
        "potential.qmcpack.orbitalFileTemplate",
    ] {
        assert!(cat.get(key).is_some(), "catalog missing {key}");
    }
    let toml = "[potential]\narm = \"qmcpack\"\n\n[potential.qmcpack]\nsystemTemplatePath = \"system.xml\"\nsectionTemplatePath = \"dmc.xml\"\nmethod = \"vmc\"\nwalkers = 512\n";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, toml, "job.toml")
        .expect("qmcpack configuration");
    let resolution = resolver.resolve().expect("resolved qmcpack arm");
    assert_eq!(
        field(&resolution, "potential.arm").value.to_string(),
        "qmcpack"
    );
    assert_eq!(
        field(&resolution, "potential.qmcpack.method")
            .value
            .to_string(),
        "vmc"
    );
    assert_eq!(
        field(&resolution, "potential.qmcpack.walkers").value,
        ParamValue::Uint(512)
    );
}

fn capabilities_operation_ordinals(schema: &str) -> Vec<(&str, u16)> {
    let start = schema
        .find("enum Operation {")
        .expect("Capabilities.Operation");
    let body = &schema[start + "enum Operation {".len()..];
    let body = body.split('}').next().expect("Operation enum close");
    let mut ordinals = Vec::new();
    for raw in body.lines() {
        let line = raw.split('#').next().expect("line").trim();
        if line.is_empty() {
            continue;
        }
        let mut words = line.trim_end_matches(';').split_whitespace();
        let name = words.next().expect("enumerant name");
        let ordinal = words.next().expect("enumerant ordinal");
        assert!(
            ordinal.starts_with('@') && words.next().is_none(),
            "enumerant {name} is not a bare ordinal"
        );
        let number = ordinal[1..].parse().expect("ordinal number");
        ordinals.push((name, number));
    }
    ordinals
}

#[test]
fn capabilities_operation_neighbors_is_ordinal_11() {
    let schema = include_str!("../schema/potential.capnp");
    let expected: &[(&str, u16)] = &[
        ("energy", 0),
        ("forces", 1),
        ("gradient", 2),
        ("hessian", 3),
        ("dipole", 4),
        ("polarizability", 5),
        ("quadrupole", 6),
        ("stress", 7),
        ("optimize", 8),
        ("frequencies", 9),
        ("hessianVector", 10),
        ("neighbors", 11),
    ];
    assert_eq!(capabilities_operation_ordinals(schema), expected);
    assert!(schema.contains("const protocolMinor :UInt16 = 9;"));
    assert!(schema.contains(
        "neighbours @13 (fip :ForceInput, request :NeighborRequest) -> (neighbors :NeighborList);"
    ));
    assert!(schema.contains(
        "calculateHvp @14 (fip :ForceInput, direction :List(Float64)) -> (product :List(Float64));"
    ));
    for name in [
        "struct NeighborRequest {",
        "struct NeighborSystem {",
        "struct NeighborList {",
    ] {
        assert!(schema.contains(name), "missing {name}");
    }
}

/// `unknown` is ordinal 0, so a server that predates the field, and one
/// that answers `unknown`, both read back as `unknown`. `unsupported` and
/// `supported` follow it.
#[test]
fn capabilities_periodic_support_defaults_to_unknown() {
    let schema = include_str!("../schema/potential.capnp");
    assert!(schema.contains("periodic @21 :PeriodicSupport = unknown;"));
    assert_eq!(
        enum_ordinals(schema, "PeriodicSupport"),
        [("unknown", 0), ("unsupported", 1), ("supported", 2)]
    );
}

/// A server that predates the open axes reads back as `unknown`, so a client
/// knows that it may ignore `ForceInput.periodic`.
#[test]
fn capabilities_open_axes_default_to_unknown() {
    let schema = include_str!("../schema/potential.capnp");
    assert!(schema.contains("periodic @15 :List(Bool);"));
    assert!(schema.contains("openAxes @22 :OpenAxisSupport = unknown;"));
    assert_eq!(
        enum_ordinals(schema, "OpenAxisSupport"),
        [
            ("unknown", 0),
            ("unsupported", 1),
            ("supported", 2),
            ("simulationBox", 3),
        ]
    );
}

/// The names and ordinals of the enum `name`, in the order of the schema.
fn enum_ordinals<'a>(schema: &'a str, name: &str) -> Vec<(&'a str, u16)> {
    let opening = format!("enum {name} {{");
    let start = schema.find(&opening).expect("enum");
    let body = &schema[start + opening.len()..];
    let body = body.split('}').next().expect("enum close");
    let mut ordinals = Vec::new();
    for raw in body.lines() {
        let line = raw.split('#').next().expect("line").trim();
        if line.is_empty() {
            continue;
        }
        let mut words = line.trim_end_matches(';').split_whitespace();
        let name = words.next().expect("enumerant name");
        let ordinal = words.next().expect("enumerant ordinal");
        assert!(
            ordinal.starts_with('@') && words.next().is_none(),
            "enumerant {name} is not a bare ordinal"
        );
        let number = ordinal[1..].parse().expect("ordinal number");
        ordinals.push((name, number));
    }
    ordinals
}

/// The neighbour declaration grows at the end: the fields rgpot compiled
/// keep their ordinals and wire types, and the shell, the bin edge, the
/// origin and the self-image switch follow them.
#[test]
fn neighbor_request_grows_after_systems() {
    let schema = include_str!("../schema/potential.capnp");
    let start = schema
        .find("struct NeighborRequest {")
        .expect("NeighborRequest");
    let body = &schema[start..];
    let body = &body[..body.find("\n}\n").expect("end of NeighborRequest")];
    let fields: Vec<&str> = body
        .lines()
        .skip(1)
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect();
    assert_eq!(
        fields,
        [
            "cutoff @0 :Float64;",
            "skin @1 :Float64 = 0;",
            "format @2 :UInt8 = 0;",
            "cut @3 :UInt8 = 0;",
            "periodic @4 :List(Bool);",
            "shifts @5 :Bool = true;",
            "vectors @6 :Bool = true;",
            "distances @7 :Bool = true;",
            "mode @8 :UInt8 = 1;",
            "cursor @9 :UInt64 = 0;",
            "limit @10 :UInt32 = 0;",
            "systems @11 :List(NeighborSystem);",
            "shell @12 :NeighborShell = half;",
            "binEdge @13 :Float64 = 0;",
            "origin @14 :List(Float64);",
            "excludeSelfImages @15 :Bool = false;",
        ]
    );
    for constant in [
        "const neighborFormatPairs :UInt8 = 0;",
        "const neighborFormatCluster4 :UInt8 = 1;",
        "const neighborCutStrict :UInt8 = 0;",
        "const neighborCutLoose :UInt8 = 1;",
        "const neighborModeInvalid :UInt8 = 0;",
        "const neighborModeDefault :UInt8 = 1;",
    ] {
        assert!(schema.contains(constant), "missing {constant}");
    }
    assert!(schema.contains("enum NeighborShell {\n  half @0;\n  full @1;\n}"));
}

#[test]
fn lineb_molecular_rate_options() {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    let options = "[Lineb]\nmolecular = true\nadjacent_alignment = true\ninterpolated_force_clock = true\ninterpolated_hessian = true\nimage_hessian_step = 0.005";
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, options, "rate.ini")
        .unwrap();
    let resolved = resolver.resolve().unwrap();
    for key in [
        "lineb.adjacentAlignment",
        "lineb.interpolatedForceClock",
        "lineb.interpolatedHessian",
    ] {
        assert_eq!(field(&resolved, key).value, ParamValue::Bool(true));
    }
    assert_eq!(
        field(&resolved, "lineb.imageHessianStep").value,
        ParamValue::Float(0.005)
    );
    resolver
        .merge_ini(
            ConfigLayer::CliFlag,
            "[Lineb]\nmolecular = false",
            "override.ini",
        )
        .unwrap();
    assert!(resolver
        .resolve()
        .unwrap_err()
        .to_string()
        .contains("adjacent_alignment requires molecular"));
}

#[test]
fn lineb_search_model_resolves_from_ini() {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    assert_eq!(
        field(&resolver.resolve().unwrap(), "lineb.searchModel").value,
        ParamValue::Text("direct".into())
    );
    resolver
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Lineb]\nsearch_model = gpridge",
            "path.ini",
        )
        .unwrap();
    assert_eq!(
        field(&resolver.resolve().unwrap(), "lineb.searchModel").value,
        ParamValue::Text("gpridge".into())
    );
}

#[test]
fn lineb_host_sections_share_aliases_types_and_validation() {
    let hits = rgconf::input::parse_lineb_sections(
        r#"{"main":{"job":"lineb"},"MorsePt":{"cutoff":5},"lineb":{"search_model":"gpridge"},"GPR Dimer":{"gpr_jitter_variance":"0.03"}}"#,
        "client.ini",
    ).unwrap();
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_assignments(ConfigLayer::JobConfigFile, hits)
        .unwrap();
    let fields = resolver.resolve().unwrap().values_json();
    assert_eq!(fields["lineb.searchModel"], "gpridge");
    assert_eq!(fields["surrogateGp.jitterVariance"], 0.03);
    assert!(
        rgconf::input::parse_lineb_sections(r#"{"surrogateGp":{"misspelled":1}}"#, "params")
            .is_err()
    );
}

#[test]
fn lineb_proposal_budget_preserves_condition_driven_and_integer_limits() {
    let key = "gpridge.bandExtensions.maxInnerIterations";
    let defaults = resolved(Profile::EonLegacyIni).values_json();
    assert_eq!(defaults[key], "conditionDriven");
    for value in [0u32, 6, u32::MAX] {
        let mut resolver = Resolver::new(Profile::EonLegacyIni);
        let input = format!("[band]\nmax_inner_iter={value}\n[MorsePt]\ncutoff=5\n");
        let assignments = rgconf::input::parse_lineb_ini(&input, "job.ini").unwrap();
        resolver
            .merge_assignments(ConfigLayer::JobConfigFile, assignments)
            .unwrap();
        assert_eq!(resolver.resolve().unwrap().values_json()[key], value);
    }
    for value in ["-1", "1.5", "broken", "4294967296"] {
        let text = format!("[band]\nmax_inner_iter={value}\n");
        assert!(rgconf::input::parse_lineb_ini(&text, "job.ini").is_err());
    }
}

const EON_LINEB_MORSE_INI: &str = "\
[Main]
job = lineb

[Potential]
potential = morse_pt

[Lineb]
initial_path = seed.con
energy = -0.5543603096816405
opt_tol = 0.01
perp_tol = 0.01
beads = 0
molecular = false
";

#[test]
fn eon_potential_selection_resolves_the_morse_arm() {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(
            ConfigLayer::JobConfigFile,
            EON_LINEB_MORSE_INI,
            "config.ini",
        )
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "potential.arm").value.to_string(),
        "morse"
    );
}

#[test]
fn eon_potential_selection_maps_the_external_program() {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Potential]\npotential = ext_pot\n",
            "config.ini",
        )
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "potential.arm").value.to_string(),
        "external"
    );
}

#[test]
fn eon_potential_names_stay_scoped_to_the_selector() {
    let mut canonical = Resolver::new(Profile::RgconfCanonical);
    let arm = canonical
        .merge_toml(
            ConfigLayer::ProjectToml,
            "[potential]\narm = \"morse_pt\"\n",
            "proj.toml",
        )
        .and_then(|()| canonical.resolve().map(|_| ()));
    assert!(arm.is_err(), "canonical arm accepted an eOn token");

    let mut accepted = Resolver::new(Profile::RgconfCanonical);
    accepted
        .merge_toml(
            ConfigLayer::ProjectToml,
            "[optimizer]\npreconKind = \"morse\"\n",
            "proj.toml",
        )
        .unwrap();
    accepted.resolve().unwrap();

    let mut precon = Resolver::new(Profile::RgconfCanonical);
    let kind = precon
        .merge_toml(
            ConfigLayer::ProjectToml,
            "[optimizer]\npreconKind = \"morse_pt\"\n",
            "proj.toml",
        )
        .and_then(|()| precon.resolve().map(|_| ()));
    assert!(kind.is_err(), "preconditioner accepted the potential token");

    let mut unknown = Resolver::new(Profile::EonLegacyIni);
    let token = unknown
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Potential]\npotential = not_a_potential\n",
            "config.ini",
        )
        .and_then(|()| unknown.resolve().map(|_| ()));
    assert!(token.is_err(), "unknown potential token accepted");
}

#[test]
fn descriptor_companion_schema_registers_defaults_and_ordinals() {
    let desc_schema = include_str!("../schema/descriptor.capnp");
    assert!(desc_schema.contains("@0x9c4e7f2a8b1d3051;"));
    for line in [
        "  canonical @0 :Rg.RgConf;",
        "  descriptor @1 :DescriptorConfig;",
        "  pullback @2 :PullbackParams;",
    ] {
        assert!(desc_schema.contains(line), "missing {line}");
    }

    let band_schema = include_str!("../schema/band.capnp");
    for line in [
        "  growingStringFrontierTol @15 :Float64 = 0.1 $Common.mutability(mutableLive);",
        "  metric @16 :BandMetricConfig;",
        "  growingStringFrontierTol @15 :Common.OptFloat64;",
        "  metric @16 :BandMetricPatch;",
    ] {
        assert!(band_schema.contains(line), "missing {line}");
    }

    let cat = catalog().expect("catalog");
    assert!(cat.get("canonical").is_none());
    assert!(cat.get("canonical.runtime.job").is_none());

    for (key, expected) in [
        ("descriptor.family", ParamValue::Text("soap".into())),
        ("descriptor.aggregation", ParamValue::Text("perAtom".into())),
        ("descriptor.normalization", ParamValue::Text("none".into())),
        ("descriptor.soap.cutoffAngstrom", ParamValue::Float(4.0)),
        (
            "descriptor.soap.smoothingWidthAngstrom",
            ParamValue::Float(0.5),
        ),
        (
            "descriptor.soap.gaussianWidthAngstrom",
            ParamValue::Float(0.3),
        ),
        ("descriptor.soap.maxRadial", ParamValue::Uint(6)),
        ("descriptor.soap.maxAngular", ParamValue::Uint(4)),
        (
            "descriptor.soap.radialBasis",
            ParamValue::Text("gto".into()),
        ),
        (
            "descriptor.soap.smoothing",
            ParamValue::Text("shiftedCosine".into()),
        ),
        ("descriptor.soap.includeL0", ParamValue::Bool(true)),
        ("descriptor.soap.centerAtomWeight", ParamValue::Float(1.0)),
        ("descriptor.soap.speciesResolved", ParamValue::Bool(true)),
        ("descriptor.soap.autoScaleFromRnn", ParamValue::Bool(false)),
        ("descriptor.soap.autoCutoffFactor", ParamValue::Float(1.35)),
        (
            "descriptor.soap.autoGaussianFactor",
            ParamValue::Float(0.12),
        ),
        (
            "descriptor.soap.autoSmoothingFactor",
            ParamValue::Float(0.15),
        ),
        ("descriptor.ace.cutoffAngstrom", ParamValue::Float(4.0)),
        (
            "descriptor.ace.smoothingWidthAngstrom",
            ParamValue::Float(0.5),
        ),
        ("descriptor.ace.maxRadial", ParamValue::Uint(6)),
        ("descriptor.ace.maxAngular", ParamValue::Uint(4)),
        ("descriptor.ace.correlationOrder", ParamValue::Uint(3)),
        ("descriptor.ace.speciesResolved", ParamValue::Bool(true)),
        ("descriptor.pair.cutoffAngstrom", ParamValue::Float(6.0)),
        ("descriptor.pair.morseAlpha", ParamValue::Float(1.7)),
        ("descriptor.pair.morseBeta", ParamValue::Float(0.01)),
        (
            "descriptor.pair.includeMovingFrozen",
            ParamValue::Bool(true),
        ),
        (
            "descriptor.steinhardt.cutoffAngstrom",
            ParamValue::Float(3.5),
        ),
        (
            "descriptor.steinhardt.lValues",
            ParamValue::IntList(vec![4, 6, 8]),
        ),
        (
            "descriptor.steinhardt.voronoiWeighted",
            ParamValue::Bool(false),
        ),
        ("descriptor.steinhardt.averagedQbar", ParamValue::Bool(true)),
        ("pullback.tikhonovDamping", ParamValue::Float(0.01)),
        ("pullback.maxCartMoveAngstrom", ParamValue::Float(0.05)),
        ("pullback.removeTranslation", ParamValue::Bool(true)),
        ("pullback.maxGnIterations", ParamValue::Uint(20)),
        ("pullback.residualTol", ParamValue::Float(0.0001)),
        ("band.metric.kind", ParamValue::Text("euclidean".into())),
        ("band.metric.tikhonovDamping", ParamValue::Float(0.01)),
        (
            "band.metric.projectTangentToManifold",
            ParamValue::Bool(true),
        ),
        (
            "band.metric.geodesicDescriptorInit",
            ParamValue::Bool(false),
        ),
        ("band.metric.maxCartMoveAngstrom", ParamValue::Float(0.05)),
    ] {
        let spec = cat
            .get(key)
            .unwrap_or_else(|| panic!("catalog missing {key}"));
        assert_eq!(spec.default_value, expected, "{key}");
    }

    assert_eq!(
        cat.get("descriptor.family").expect("family").kind,
        ScalarKind::Enum(vec![
            "soap".into(),
            "aceNu3".into(),
            "inverseDistance".into(),
            "morsePair".into(),
            "steinhardt".into(),
            "universalComposite".into(),
            "externalProvider".into(),
        ])
    );
    assert_eq!(
        cat.get("band.metric.kind").expect("metric.kind").kind,
        ScalarKind::Enum(vec![
            "euclidean".into(),
            "massWeighted".into(),
            "descriptorRiemannian".into(),
            "descriptorSpaceOptimizer".into(),
        ])
    );
}

#[test]
fn soap_neb_ini_resolves_descriptor_and_band_metric_aliases() {
    let ini = "\
[SOAP NEB]
soap_neb_mode = descriptor_riemannian
cutoff_radius = 4.8
smoothing_width = 0.6
density_width = 0.25
max_radial = 8
max_angular = 6
tikhonov_lambda = 0.02
max_move = 0.08
project_tangent_to_manifold = false
geodesic_descriptor_init = true
";
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "soap_neb.ini")
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "band.metric.kind").value.to_string(),
        "descriptorRiemannian"
    );
    assert_eq!(
        field(&resolution, "band.metric.tikhonovDamping").value,
        ParamValue::Float(0.02)
    );
    assert_eq!(
        field(&resolution, "band.metric.maxCartMoveAngstrom").value,
        ParamValue::Float(0.08)
    );
    assert_eq!(
        field(&resolution, "band.metric.projectTangentToManifold").value,
        ParamValue::Bool(false)
    );
    assert_eq!(
        field(&resolution, "band.metric.geodesicDescriptorInit").value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(&resolution, "descriptor.soap.cutoffAngstrom").value,
        ParamValue::Float(4.8)
    );
    assert_eq!(
        field(&resolution, "descriptor.soap.smoothingWidthAngstrom").value,
        ParamValue::Float(0.6)
    );
    assert_eq!(
        field(&resolution, "descriptor.soap.gaussianWidthAngstrom").value,
        ParamValue::Float(0.25)
    );
    assert_eq!(
        field(&resolution, "descriptor.soap.maxRadial").value,
        ParamValue::Uint(8)
    );
    assert_eq!(
        field(&resolution, "descriptor.soap.maxAngular").value,
        ParamValue::Uint(6)
    );
}

#[test]
fn descriptor_toml_aliases_resolve_across_consumer_sections() {
    let amsel = "\
[soap]
cutoff = 5.2
gaussian_width = 0.35
radial_basis = \"spherical_bessel\"
smoothing = \"polynomial_c2\"
auto_scale_from_rnn = true
";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, amsel, "amsel.toml")
        .unwrap();
    let res = resolver.resolve().unwrap();
    assert_eq!(
        field(&res, "descriptor.soap.cutoffAngstrom").value,
        ParamValue::Float(5.2)
    );
    assert_eq!(
        field(&res, "descriptor.soap.gaussianWidthAngstrom").value,
        ParamValue::Float(0.35)
    );
    assert_eq!(
        field(&res, "descriptor.soap.radialBasis").value,
        ParamValue::Text("sphericalBessel".into())
    );
    assert_eq!(
        field(&res, "descriptor.soap.smoothing").value,
        ParamValue::Text("polynomialC2".into())
    );
    assert_eq!(
        field(&res, "descriptor.soap.autoScaleFromRnn").value,
        ParamValue::Bool(true)
    );

    let anneal = "\
[descriptor]
family = \"steinhardt\"
aggregation = \"species_mean\"
normalization = \"contractive_l2\"

[descriptor.soap]
cutoff_angstrom = 4.5
max_radial = 7

[descriptor.steinhardt]
cutoff_angstrom = 3.2
l_values = [4, 6]
voronoi_weighted = true

[descriptor.pullback]
tikhonov_damping = 0.03
max_gn_iterations = 35
";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, anneal, "anneal.toml")
        .unwrap();
    let res = resolver.resolve().unwrap();
    assert_eq!(
        field(&res, "descriptor.family").value,
        ParamValue::Text("steinhardt".into())
    );
    assert_eq!(
        field(&res, "descriptor.aggregation").value,
        ParamValue::Text("speciesMean".into())
    );
    assert_eq!(
        field(&res, "descriptor.normalization").value,
        ParamValue::Text("contractiveL2".into())
    );
    assert_eq!(
        field(&res, "descriptor.soap.cutoffAngstrom").value,
        ParamValue::Float(4.5)
    );
    assert_eq!(
        field(&res, "descriptor.steinhardt.lValues").value,
        ParamValue::IntList(vec![4, 6])
    );
    assert_eq!(
        field(&res, "descriptor.steinhardt.voronoiWeighted").value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(&res, "pullback.tikhonovDamping").value,
        ParamValue::Float(0.03)
    );
    assert_eq!(
        field(&res, "pullback.maxGnIterations").value,
        ParamValue::Uint(35)
    );

    let gpridge = "\
[gp.descriptor]
family = \"ace_nu3\"
cutoff = 5.0
max_radial = 5
max_angular = 3
";
    let mut resolver = Resolver::new(Profile::GpridgePaper);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, gpridge, "gpridge.toml")
        .unwrap();
    let res = resolver.resolve().unwrap();
    assert_eq!(
        field(&res, "descriptor.family").value,
        ParamValue::Text("aceNu3".into())
    );
    assert_eq!(
        field(&res, "descriptor.soap.cutoffAngstrom").value,
        ParamValue::Float(5.0)
    );
    assert_eq!(
        field(&res, "descriptor.soap.maxRadial").value,
        ParamValue::Uint(5)
    );
    assert_eq!(
        field(&res, "descriptor.soap.maxAngular").value,
        ParamValue::Uint(3)
    );
}

#[test]
fn descriptor_and_band_metric_bounds_and_mutability() {
    for bad in [
        "[SOAP NEB]\ncutoff_radius = 0\n",
        "[SOAP NEB]\nmax_radial = 0\n",
        "[SOAP NEB]\ntikhonov_lambda = -0.1\n",
        "[SOAP NEB]\nmax_move = 0\n",
    ] {
        let mut resolver = Resolver::new(Profile::EonLegacyIni);
        resolver
            .merge_ini(ConfigLayer::JobConfigFile, bad, "bad.ini")
            .unwrap();
        assert!(resolver.resolve().is_err(), "expected error for {bad}");
    }

    let mut resolution = resolved(Profile::RgconfCanonical);
    assert!(apply_edit(
        &mut resolution,
        "band.metric.kind",
        ParamValue::Text("descriptorRiemannian".into()),
        EditOrigin::LiveCall,
    )
    .is_err());
    apply_edit(
        &mut resolution,
        "band.metric.kind",
        ParamValue::Text("descriptorRiemannian".into()),
        EditOrigin::CheckpointRestart,
    )
    .unwrap();
    assert_eq!(
        field(&resolution, "band.metric.kind").value,
        ParamValue::Text("descriptorRiemannian".into())
    );
    apply_edit(
        &mut resolution,
        "band.metric.tikhonovDamping",
        ParamValue::Float(0.05),
        EditOrigin::LiveCall,
    )
    .unwrap();
    assert_eq!(
        field(&resolution, "band.metric.tikhonovDamping").value,
        ParamValue::Float(0.05)
    );
}

#[test]
fn gpridge_legacy_toml_dual_home_transforms_and_cli_overrides() {
    let toml = r#"
[run]
max_iterations = 42
converged_force = 0.04

[band]
max_iterations = 99
converged_force = 0.2
idpp = true
sidpp = true
geometric_spring = true
spring_constant_min = -1.0

[linalg]
threads = 2

[uncertainty]
accept_tau_relative = -1.0

[oracle]
potential = "metatomic"

[oracle.metatomic]
model = "/models/pet.pt"
device = "cuda:0"
rotations = 8
so3_probe = true
uncertainty_threshold = 0.05

[oracle.plugin]
plugin_name = "myplug"
library_path = "/opt/libplug.so"
params_path = "/opt/plug.bin"
"#;
    let mut resolver = Resolver::new(Profile::GpridgeLegacyToml);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, toml, "gpr.toml")
        .unwrap();
    let res = resolver.resolve().unwrap();
    // [run] overrides [band] for dual-home fields in gpridgeLegacyToml
    assert_eq!(
        field(&res, "band.convergence.maxIterations").value,
        ParamValue::Uint(42)
    );
    assert_eq!(
        field(&res, "band.convergence.forceToleranceEvPerAngstrom").value,
        ParamValue::Float(0.04)
    );
    assert_eq!(
        field(&res, "linearAlgebra.threads").value,
        ParamValue::Uint(2)
    );
    // sidpp beats idpp in gpridgeLegacyToml
    assert_eq!(
        field(&res, "band.pathInit.method").value,
        ParamValue::Text("sidpp".into())
    );
    assert_eq!(
        field(&res, "band.spring.kind").value,
        ParamValue::Text("geometric".into())
    );
    // negative_as_unset leaves ewKMin derived as 0.1 * constant (5.0 -> 0.5)
    assert_eq!(
        field(&res, "band.spring.ewKMinEvPerAngstrom2").value,
        ParamValue::Float(0.5)
    );
    assert_eq!(
        field(&res, "potential.arm").value,
        ParamValue::Text("metatomic".into())
    );
    assert_eq!(
        field(&res, "potential.metatomic.modelPath").value,
        ParamValue::Text("/models/pet.pt".into())
    );
    assert_eq!(
        field(&res, "potential.metatomic.device").value,
        ParamValue::Text("cuda:0".into())
    );
    assert_eq!(
        field(&res, "potential.metatomic.nSymmetryRotations").value,
        ParamValue::Int(8)
    );
    assert_eq!(
        field(&res, "potential.metatomic.so3ProbeScatter").value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(&res, "potential.metatomic.uncertaintyThreshold").value,
        ParamValue::Float(0.05)
    );
    assert_eq!(
        field(&res, "potential.plugin.pluginName").value,
        ParamValue::Text("myplug".into())
    );
    assert_eq!(
        field(&res, "potential.plugin.libraryPath").value,
        ParamValue::Text("/opt/libplug.so".into())
    );
    assert_eq!(
        field(&res, "potential.plugin.paramsPath").value,
        ParamValue::Text("/opt/plug.bin".into())
    );

    // Profile defaults for gpridgeLegacyToml
    let defaults = resolved(Profile::GpridgeLegacyToml);
    assert_eq!(
        field(&defaults, "band.climbingImage.convergedOnlyOnClimbingImage").value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(&defaults, "band.pathInit.sidppAlphaGrow").value,
        ParamValue::Float(0.33)
    );
    assert_eq!(
        field(&defaults, "band.convergence.maxIterations").value,
        ParamValue::Uint(200)
    );
    assert_eq!(
        field(&defaults, "band.optimizer.maxAtomMoveAngstrom").value,
        ParamValue::Float(0.1)
    );
    assert_eq!(
        field(&defaults, "surrogateGp.hyperparameterWorkflow").value,
        ParamValue::Text("scg".into())
    );
    assert_eq!(
        field(&defaults, "potential.metatomic.uncertaintyThreshold").value,
        ParamValue::Float(1.0)
    );

    // Setup-only max_iterations = 0 is valid in gpridgeLegacyToml
    let mut setup_only = Resolver::new(Profile::GpridgeLegacyToml);
    setup_only
        .merge_toml(
            ConfigLayer::JobConfigFile,
            "[run]\nmax_iterations = 0\n",
            "setup.toml",
        )
        .unwrap();
    let setup_res = setup_only.resolve().unwrap();
    assert_eq!(
        field(&setup_res, "band.convergence.maxIterations").value,
        ParamValue::Uint(0)
    );

    // CLI override layer on top of TOML
    let mut cli_res = Resolver::new(Profile::GpridgeLegacyToml);
    cli_res
        .merge_toml(ConfigLayer::JobConfigFile, toml, "gpr.toml")
        .unwrap();
    cli_res
        .merge_args(&[
            "--potential".into(),
            "plugin".into(),
            "--potential-library".into(),
            "/cli/override.so".into(),
            "--potential-params".into(),
            "/cli/override.bin".into(),
            "--use-prune".into(),
        ])
        .unwrap();
    let final_res = cli_res.resolve().unwrap();
    assert_eq!(
        field(&final_res, "potential.arm").value,
        ParamValue::Text("plugin".into())
    );
    assert_eq!(
        field(&final_res, "potential.plugin.libraryPath").value,
        ParamValue::Text("/cli/override.so".into())
    );
    assert_eq!(
        field(&final_res, "potential.plugin.paramsPath").value,
        ParamValue::Text("/cli/override.bin".into())
    );
}

#[test]
fn eon_legacy_ini_rgpot_and_potential_aliases() {
    let ini = r#"
[Potential]
potential = nwchemc
pair_cutoff = 12.0
pair_switch_width = 1.5
lammps_threads = 4
lammps_logging = true
log_potential = true
emt_rasmussen = false
ext_pot_path = ./my_pot
potentials_path = /pots
mpi_poll_period = 0.25

[RgpotPot]
basis = 6-31g*
theory = dft
scf_type = b3lyp
charge = -1
multiplicity = 2
memory_mb = 2048
ranks_per_image = 4
torch_determinism_strict = true
xtb_paramset = GFN1xTB
xtb_accuracy = 0.5
table_path = /eam/Al.setfl
table_format = setfl

[Paths]
states = custom_states

[Communicator]
number_of_CPUs = 8

[Optimizer]
lbfgs_precon_rcut = 3.5
xtsci_highs = true
"#;
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "config.ini")
        .unwrap();
    let res = resolver.resolve().unwrap();
    assert_eq!(
        field(&res, "potential.arm").value,
        ParamValue::Text("nwchem".into())
    );
    assert_eq!(
        field(&res, "potential.nwchem.basis").value,
        ParamValue::Text("6-31g*".into())
    );
    assert_eq!(
        field(&res, "potential.nwchem.charge").value,
        ParamValue::Int(-1)
    );
    assert_eq!(
        field(&res, "potential.ranksPerImage").value,
        ParamValue::Uint(4)
    );
    assert_eq!(
        field(&res, "potential.metatomic.torchDeterminism").value,
        ParamValue::Text("deterministic".into())
    );
    assert_eq!(
        field(&res, "potential.eamTable.tablePath").value,
        ParamValue::Text("/eam/Al.setfl".into())
    );
    assert_eq!(
        field(&res, "eonLegacy.paths.states").value,
        ParamValue::Text("custom_states".into())
    );
    assert_eq!(
        field(&res, "eonLegacy.communicator.numberOfCpus").value,
        ParamValue::Uint(8)
    );
    assert_eq!(
        field(&res, "optimizer.precon.preconRcutAngstrom").value,
        ParamValue::Float(3.5)
    );
    assert_eq!(
        field(&res, "optimizer.constraints.enableHighs").value,
        ParamValue::Bool(true)
    );

    // Profile defaults for eonLegacyIni
    let defaults = resolved(Profile::EonLegacyIni);
    assert_eq!(
        field(&defaults, "optimizer.method").value,
        ParamValue::Text("cg".into())
    );
    assert_eq!(
        field(&defaults, "optimizer.backend").value,
        ParamValue::Text("eonLegacy".into())
    );
}

#[test]
fn eon_plugin_arm_defaults_plugin_name_to_nwchemc_and_keeps_literal_paths() {
    let mut named = Resolver::new(Profile::EonLegacyIni);
    named
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[RgpotPot]\nparams_path = 0005\nengine_library = liborca_engine.so\n[Potential]\npotential = plugin\n[PluginPotential]\nplugin_name = orca\n",
            "config.ini",
        )
        .expect("plugin configuration");
    let values = named.resolve().expect("resolved engine");
    assert_eq!(
        field(&values, "potential.arm").value,
        ParamValue::Text("plugin".into())
    );
    assert_eq!(
        field(&values, "potential.plugin.pluginName").value,
        ParamValue::Text("orca".into())
    );
    assert_eq!(
        field(&values, "potential.plugin.pluginName").status,
        ValueStatus::ExplicitlySet
    );
    assert_eq!(
        field(&values, "potential.plugin.paramsPath").value,
        ParamValue::Text("0005".into())
    );
    assert_eq!(
        field(&values, "potential.plugin.libraryPath").value,
        ParamValue::Text("liborca_engine.so".into())
    );

    let mut default_engine = Resolver::new(Profile::EonLegacyIni);
    default_engine
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Potential]\npotential = plugin\n",
            "config.ini",
        )
        .expect("default engine");
    let resolved_default = default_engine.resolve().expect("resolved default");
    let plugin_name = field(&resolved_default, "potential.plugin.pluginName");
    assert_eq!(plugin_name.value, ParamValue::Text("nwchemc".into()));
    assert_eq!(plugin_name.status, ValueStatus::ProfileDefault);
}

fn resolve_toml_fields(profile: Profile, text: &str) -> rgconf::Resolution {
    let mut resolver = Resolver::new(profile);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, text, "job.toml")
        .unwrap_or_else(|err| panic!("toml: {err}"));
    resolver
        .resolve()
        .unwrap_or_else(|err| panic!("resolve: {err}"))
}

fn resolve_lineb_ini_fields(profile: Profile, text: &str) -> rgconf::Resolution {
    let mut resolver = Resolver::new(profile);
    let hits = rgconf::input::parse_lineb_ini(text, "lineb.ini")
        .unwrap_or_else(|err| panic!("lineb ini: {err}"));
    resolver
        .merge_assignments(ConfigLayer::JobConfigFile, hits)
        .unwrap_or_else(|err| panic!("merge lineb: {err}"));
    resolver
        .resolve()
        .unwrap_or_else(|err| panic!("resolve: {err}"))
}

fn enum_names<'a>(cat: &'a rgconf::catalog::Catalog, key: &str) -> &'a [String] {
    match &cat.get(key).expect(key).kind {
        ScalarKind::Enum(names) => names,
        _ => panic!("{key} is not an enum"),
    }
}

#[test]
fn gpr_dimer_ini_aliases_are_unique_and_scoped_to_saddle_search() {
    let cat = catalog().expect("catalog");
    let expected = [
        (
            "gpr_jitter_variance",
            "saddleSearch.gprDimer.gp.jitterVariance",
        ),
        (
            "gpr_noise_variance",
            "saddleSearch.gprDimer.gp.likelihoodNoiseVariance",
        ),
        (
            "opt_max_iterations",
            "saddleSearch.gprDimer.gp.maxIterations",
        ),
        ("opt_tol_func", "saddleSearch.gprDimer.gp.functionTolerance"),
        ("opt_tol_sol", "saddleSearch.gprDimer.gp.solutionTolerance"),
        ("opt_lambda_limit", "saddleSearch.gprDimer.gp.lambdaLimit"),
        ("scg_lambda_limit", "saddleSearch.gprDimer.gp.lambdaLimit"),
        (
            "gpr_variance",
            "saddleSearch.gprDimer.gp.covarianceNoiseVariance",
        ),
        ("prior_mean", "saddleSearch.gprDimer.gp.priorMean"),
        ("prior_variance", "saddleSearch.gprDimer.gp.priorVariance"),
        (
            "prior_degrees_of_freedom",
            "saddleSearch.gprDimer.gp.priorNu",
        ),
        (
            "hyperparameter_opt_method",
            "saddleSearch.gprDimer.gp.hyperparameterOptimizerAlgorithm",
        ),
        ("divisor_t_dimer", "saddleSearch.gprDimer.divisorT"),
        (
            "max_outer_iterations",
            "saddleSearch.gprDimer.maxOuterIterations",
        ),
        (
            "max_inner_iterations",
            "saddleSearch.gprDimer.maxInnerIterations",
        ),
        (
            "active_radius",
            "saddleSearch.gprDimer.activeRadiusAngstrom",
        ),
        ("dimer_separation", "saddleSearch.gprDimer.dimerSepAngstrom"),
        (
            "convex_region_step_size",
            "saddleSearch.gprDimer.convStepAngstrom",
        ),
        ("max_step_size", "saddleSearch.gprDimer.maxStepAngstrom"),
        (
            "init_rotations_with_gp",
            "saddleSearch.gprDimer.initRotationsWithGp",
        ),
        ("report_level", "saddleSearch.gprDimer.reportLevel"),
        ("debug_level", "saddleSearch.gprDimer.debugLevel"),
        ("start_prune_at", "saddleSearch.gprDimer.pruneBegin"),
        ("nprune_vals", "saddleSearch.gprDimer.pruneMaxVals"),
        ("prune_threshold", "saddleSearch.gprDimer.pruneThreshold"),
        (
            "max_initial_rotation_iterations",
            "saddleSearch.gprDimer.initialRotationMaxIterations",
        ),
        (
            "converged_angle",
            "saddleSearch.gprDimer.initialRotationConvergenceAngleRad",
        ),
        (
            "max_relaxation_rotation_iterations",
            "saddleSearch.gprDimer.relaxationMaxRotationIterations",
        ),
        (
            "rotation_removal_projection_threshold",
            "saddleSearch.gprDimer.rotremThreshold",
        ),
        (
            "max_midpoint_displacement",
            "saddleSearch.gprDimer.midpointMaxDispAngstrom",
        ),
        (
            "rotation_opt_method",
            "saddleSearch.gprDimer.rotationOptMethod",
        ),
        (
            "translation_opt_method",
            "saddleSearch.gprDimer.translationOptMethod",
        ),
        ("ratio_at_limit", "saddleSearch.gprDimer.ratioAtLimit"),
        (
            "nogp_initial_rotations",
            "saddleSearch.gprDimer.nogpInitialRotations",
        ),
        (
            "has_many_iterations",
            "saddleSearch.gprDimer.hasManyIterations",
        ),
        (
            "relaxation_converged_angle",
            "saddleSearch.gprDimer.relaxationConvergedAngleRad",
        ),
        ("es_dist_metric", "saddleSearch.gprDimer.esDistMetric"),
        ("es_threshold", "saddleSearch.gprDimer.esThreshold"),
        ("use_prune", "saddleSearch.gprDimer.usePrune"),
        ("scg_lambda_init", "saddleSearch.gprDimer.scgLambdaInit"),
    ];
    let mut indexed = 0usize;
    for ((format, section, _), targets) in &cat.alias_index {
        if format == "ini" && section == "GPR Dimer" {
            indexed += 1;
            assert_eq!(targets.len(), 1, "{section} alias fans out to {targets:?}");
            assert!(
                targets[0].starts_with("saddleSearch."),
                "{} is not scoped to saddle search",
                targets[0]
            );
        }
    }
    assert_eq!(indexed, expected.len());
    for (ini_key, canonical) in expected {
        let targets = cat
            .alias_index
            .get(&("ini".into(), "GPR Dimer".into(), ini_key.into()))
            .unwrap_or_else(|| panic!("missing [GPR Dimer] {ini_key}"));
        assert_eq!(targets, &vec![canonical.to_string()]);
    }
    let shared = cat
        .get("surrogateGp.covarianceNoiseVariance")
        .expect("shared gp noise");
    assert!(
        shared
            .aliases
            .iter()
            .any(|alias| alias.section == "GPR Dimer" && alias.key == "gpr_variance"),
        "GpConfig keeps the GPR Dimer alias on every embedding"
    );
    let ratio = match &cat
        .get("saddleSearch.gprDimer.ratioAtLimit")
        .expect("ratio")
        .default_value
    {
        ParamValue::Float(value) => *value,
        other => panic!("ratio default is {other}"),
    };
    assert!((ratio - (2.0 / 3.0)).abs() < 1e-15, "{ratio}");
    assert_eq!(
        field(
            &resolved(Profile::RgconfCanonical),
            "saddleSearch.gprDimer.rotationOptMethod"
        )
        .value,
        ParamValue::Text("cg".into())
    );
    assert_eq!(
        field(
            &resolved(Profile::RgconfCanonical),
            "saddleSearch.gprDimer.translationOptMethod"
        )
        .value,
        ParamValue::Text("lbfgs".into())
    );
    assert_eq!(
        field(
            &resolved(Profile::RgconfCanonical),
            "saddleSearch.gprDimer.esDistMetric"
        )
        .value,
        ParamValue::Text("max_atom".into())
    );
    assert_eq!(
        field(
            &resolved(Profile::RgconfCanonical),
            "saddleSearch.gprDimer.scgLambdaInit"
        )
        .value,
        ParamValue::Float(10.0)
    );
    assert_eq!(
        field(
            &resolved(Profile::RgconfCanonical),
            "saddleSearch.gprDimer.nogpInitialRotations"
        )
        .value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(
            &resolved(Profile::RgconfCanonical),
            "saddleSearch.gprDimer.usePrune"
        )
        .value,
        ParamValue::Bool(true)
    );
    assert_eq!(
        field(
            &resolved(Profile::RgconfCanonical),
            "saddleSearch.gprDimer.hasManyIterations"
        )
        .value,
        ParamValue::Bool(false)
    );

    let ini = "\
[GPR Dimer]\n\
rotation_opt_method = cg\n\
translation_opt_method = lbfgs\n\
divisor_t_dimer = 4\n\
gpr_variance = 0.02\n\
scg_lambda_limit = 1e12\n\
opt_lambda_limit = 1e12\n\
prior_mean = 0.5\n\
hyperparameter_opt_method = scg\n\
";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "gpr-dimer.ini")
        .expect("gpr dimer ini");
    let resolution = resolver.resolve().expect("gpr dimer resolve");
    assert_eq!(
        field(&resolution, "saddleSearch.gprDimer.rotationOptMethod").value,
        ParamValue::Text("cg".into())
    );
    assert_eq!(
        field(&resolution, "saddleSearch.gprDimer.rotationOptMethod").status,
        ValueStatus::ExplicitlySet
    );
    assert_eq!(
        field(&resolution, "saddleSearch.gprDimer.translationOptMethod").value,
        ParamValue::Text("lbfgs".into())
    );
    assert_eq!(
        field(&resolution, "saddleSearch.gprDimer.divisorT").value,
        ParamValue::Float(4.0)
    );
    assert_eq!(
        field(
            &resolution,
            "saddleSearch.gprDimer.gp.covarianceNoiseVariance"
        )
        .value,
        ParamValue::Float(0.02)
    );
    assert_eq!(
        field(&resolution, "saddleSearch.gprDimer.gp.lambdaLimit").value,
        ParamValue::Float(1e12)
    );
    assert_eq!(
        field(&resolution, "saddleSearch.gprDimer.gp.priorMean").value,
        ParamValue::Float(0.5)
    );
    assert_eq!(
        field(
            &resolution,
            "saddleSearch.gprDimer.gp.hyperparameterOptimizerAlgorithm"
        )
        .value,
        ParamValue::Text("scg".into())
    );
    assert_eq!(
        field(&resolution, "surrogateGp.covarianceNoiseVariance").value,
        ParamValue::Float(1e-4)
    );
    assert_eq!(
        field(&resolution, "surrogateGp.covarianceNoiseVariance").status,
        ValueStatus::DefaultValue
    );
    assert_eq!(
        field(&resolution, "surrogateGp.lambdaLimit").value,
        ParamValue::Float(1e17)
    );
}

#[test]
fn socket_nwchem_unix_socket_path_sets_unix_socket() {
    let cat = catalog().expect("catalog");
    for ini_key in ["unix_socket", "unix_socket_path"] {
        let targets = cat
            .alias_index
            .get(&("ini".into(), "SocketNWChemPot".into(), ini_key.into()))
            .unwrap_or_else(|| panic!("missing {ini_key}"));
        assert_eq!(
            targets,
            &vec!["eonLegacy.socketNwchem.unixSocket".to_string()]
        );
    }
    let ini = "\
[SocketNWChemPot]\n\
unix_socket_path = /tmp/nwchem.sock\n\
";
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "socket.ini")
        .expect("socket ini");
    let resolution = resolver.resolve().expect("socket resolve");
    assert_eq!(
        field(&resolution, "eonLegacy.socketNwchem.unixSocket").value,
        ParamValue::Text("/tmp/nwchem.sock".into())
    );
    assert_eq!(
        field(&resolution, "eonLegacy.socketNwchem.unixSocket").status,
        ValueStatus::ExplicitlySet
    );
}

#[test]
fn lineb_images_resolve_from_lineb_ini() {
    let resolution = resolve_lineb_ini_fields(Profile::EonLegacyIni, "[Lineb]\nimages = 3\n");
    assert_eq!(
        field(&resolution, "lineb.images").value,
        ParamValue::Uint(3)
    );
    assert_eq!(
        field(&resolution, "lineb.images").status,
        ValueStatus::ExplicitlySet
    );
    assert_eq!(
        resolution.lineb_values_json()["lineb.images"].as_u64(),
        Some(3)
    );
    let cat = catalog().expect("catalog");
    assert_eq!(
        cat.alias_index
            .get(&("ini".into(), "Lineb".into(), "images".into())),
        Some(&vec!["lineb.images".to_string()])
    );
    assert_eq!(
        cat.alias_index
            .get(&("ini".into(), "Nudged Elastic Band".into(), "images".into())),
        Some(&vec!["band.imageCount".to_string()])
    );
}

#[test]
fn band_mmf_use_mmf_and_force_norm_legacy_tokens() {
    let enabled = resolve_toml_fields(Profile::RgconfCanonical, "[band.mmf]\nuse_mmf = true\n");
    assert_eq!(
        field(&enabled, "band.refine.ociNeb.mode").value,
        ParamValue::Text("inlinePeakImage".into())
    );
    assert_eq!(
        field(&enabled, "band.refine.ociNeb.mode").status,
        ValueStatus::ExplicitlySet
    );
    let disabled = resolve_toml_fields(Profile::RgconfCanonical, "[band.mmf]\nuse_mmf = false\n");
    assert_eq!(
        field(&disabled, "band.refine.ociNeb.mode").value,
        ParamValue::Text("disabled".into())
    );
    assert_eq!(
        field(&disabled, "band.refine.ociNeb.mode").status,
        ValueStatus::ExplicitlySet
    );

    let norm_of = |token: &str| {
        resolve_toml_fields(
            Profile::RgconfCanonical,
            &format!("[band]\nconvergence_force_norm = \"{token}\"\n"),
        )
    };
    for token in ["auto", "AUTO"] {
        let resolution = norm_of(token);
        assert_eq!(
            field(&resolution, "band.convergence.norm").value,
            ParamValue::Text("maxAtomL2".into()),
            "{token}"
        );
        assert_eq!(
            field(&resolution, "band.convergence.norm").status,
            ValueStatus::ProfileDefault,
            "{token}"
        );
        assert_eq!(
            field(&resolution, "optimizer.convergence.norm").status,
            ValueStatus::ProfileDefault,
            "{token}"
        );
    }
    let l2 = norm_of("l2");
    assert_eq!(
        field(&l2, "band.convergence.norm").value,
        ParamValue::Text("l2Euclidean".into())
    );
    assert_eq!(
        field(&l2, "band.convergence.norm").status,
        ValueStatus::ExplicitlySet
    );
    assert_eq!(
        field(&norm_of("linf"), "band.convergence.norm").value,
        ParamValue::Text("maxComponentLinf".into())
    );
    let atom = norm_of("max_force_on_atom");
    assert_eq!(
        field(&atom, "band.convergence.norm").value,
        ParamValue::Text("maxAtomL2".into())
    );
    assert_eq!(
        field(&atom, "band.convergence.norm").status,
        ValueStatus::ExplicitlySet
    );
}

#[test]
fn gpridge_legacy_enum_tokens_leave_optimizer_lbfgs() {
    use rgconf::value::lookup_enum;

    let cat = catalog().expect("catalog");
    let optimizer = enum_names(cat, "optimizer.method");
    assert_eq!(lookup_enum(optimizer, "lbfgs").as_deref(), Some("lbfgs"));
    assert_eq!(lookup_enum(optimizer, "cg").as_deref(), Some("cg"));
    assert_eq!(lookup_enum(optimizer, "fire").as_deref(), Some("fire"));
    assert_eq!(lookup_enum(optimizer, "bb"), None);

    let workflow = enum_names(cat, "surrogateGp.hyperparameterWorkflow");
    assert_eq!(lookup_enum(workflow, "lbfgs").as_deref(), Some("mapLbfgs"));
    assert_eq!(lookup_enum(workflow, "bb").as_deref(), Some("mapLbfgs"));
    assert_eq!(
        lookup_enum(workflow, "map_lbfgs").as_deref(),
        Some("mapLbfgs")
    );

    let objective = enum_names(cat, "surrogateGp.hyperparameterObjective");
    assert_eq!(lookup_enum(objective, "loocv").as_deref(), Some("loo"));
    assert_eq!(lookup_enum(objective, "loo_cv").as_deref(), Some("loo"));
    assert_eq!(
        lookup_enum(objective, "local-loo").as_deref(),
        Some("blockLoo")
    );
    assert_eq!(
        lookup_enum(objective, "local_loo").as_deref(),
        Some("blockLoo")
    );
    assert_eq!(
        lookup_enum(objective, "block_loo").as_deref(),
        Some("blockLoo")
    );

    let acquisition = enum_names(cat, "acquisition.kind");
    assert_eq!(
        lookup_enum(acquisition, "ei").as_deref(),
        Some("expectedImprovement")
    );
    assert_eq!(
        lookup_enum(acquisition, "thompson").as_deref(),
        Some("thompsonSampling")
    );

    let variance = enum_names(cat, "uncertainty.varianceArm");
    assert_eq!(lookup_enum(variance, "psis").as_deref(), Some("psisRandom"));
    assert_eq!(
        lookup_enum(variance, "delta").as_deref(),
        Some("deltaMethod")
    );

    let algorithm = enum_names(cat, "surrogateGp.hyperparameterOptimizerAlgorithm");
    assert_eq!(lookup_enum(algorithm, "scg_opt").as_deref(), Some("scg"));
    assert_eq!(lookup_enum(algorithm, "scg").as_deref(), Some("scg"));

    let norm = enum_names(cat, "band.convergence.norm");
    assert_eq!(lookup_enum(norm, "l2").as_deref(), Some("l2Euclidean"));
    assert_eq!(lookup_enum(norm, "l2_norm").as_deref(), Some("l2Euclidean"));
    assert_eq!(
        lookup_enum(norm, "linf").as_deref(),
        Some("maxComponentLinf")
    );
    assert_eq!(
        lookup_enum(norm, "linf_norm").as_deref(),
        Some("maxComponentLinf")
    );
    assert_eq!(
        lookup_enum(norm, "max_force_on_atom").as_deref(),
        Some("maxAtomL2")
    );
    assert_eq!(lookup_enum(norm, "max_atom").as_deref(), Some("maxAtomL2"));

    let text_of = |toml: &str, key: &str| {
        field(&resolve_toml_fields(Profile::RgconfCanonical, toml), key)
            .value
            .to_string()
    };
    assert_eq!(
        text_of(
            "[gp]\nhyperparameter_mode = \"lbfgs\"\n",
            "surrogateGp.hyperparameterWorkflow"
        ),
        "mapLbfgs"
    );
    assert_eq!(
        text_of(
            "[gp]\nhyperparameter_mode = \"bb\"\n",
            "surrogateGp.hyperparameterWorkflow"
        ),
        "mapLbfgs"
    );
    assert_eq!(
        text_of(
            "[gp]\nhyperparameter_mode = \"lbfgs\"\n",
            "saddleSearch.gprDimer.gp.hyperparameterWorkflow"
        ),
        "inla"
    );
    assert_eq!(
        text_of(
            "[gp]\nhyperparameter_objective = \"loocv\"\n",
            "surrogateGp.hyperparameterObjective"
        ),
        "loo"
    );
    assert_eq!(
        text_of(
            "[gp]\nhyperparameter_objective = \"local-loo\"\n",
            "surrogateGp.hyperparameterObjective"
        ),
        "blockLoo"
    );
    assert_eq!(
        text_of("[acquisition]\nkind = \"ei\"\n", "acquisition.kind"),
        "expectedImprovement"
    );
    assert_eq!(
        text_of("[acquisition]\nkind = \"thompson\"\n", "acquisition.kind"),
        "thompsonSampling"
    );
    assert_eq!(
        text_of(
            "[uncertainty]\nvariance_arm = \"psis\"\n",
            "uncertainty.varianceArm"
        ),
        "psisRandom"
    );
    assert_eq!(
        text_of(
            "[uncertainty]\nvariance_arm = \"delta\"\n",
            "uncertainty.varianceArm"
        ),
        "deltaMethod"
    );
    assert_eq!(
        text_of(
            "[gp]\nopt_algorithm = \"scg_opt\"\n",
            "surrogateGp.hyperparameterOptimizerAlgorithm"
        ),
        "scg"
    );

    let ini = "\
[Optimizer]\n\
opt_method = lbfgs\n\
";
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_ini(ConfigLayer::JobConfigFile, ini, "optimizer.ini")
        .expect("optimizer ini");
    let resolution = resolver.resolve().expect("optimizer resolve");
    assert_eq!(
        field(&resolution, "optimizer.method").value,
        ParamValue::Text("lbfgs".into())
    );
    assert_eq!(
        field(&resolution, "optimizer.method").status,
        ValueStatus::ExplicitlySet
    );
}

#[test]
fn cli_refine_beats_a_lower_layer_ini_alias() {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Refine]\nopt_method = cg\nthreshold = 0.2\n",
            "job.ini",
        )
        .unwrap();
    resolver
        .merge_args(&[
            "--refine-method".into(),
            "fire".into(),
            "--refine-threshold".into(),
            "0.9".into(),
        ])
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    let method = field(&resolution, "optimizer.handoff.secondaryMethod");
    assert_eq!(method.value, ParamValue::Text("fire".into()));
    assert_eq!(method.layer, ConfigLayer::CliFlag);
    let threshold = field(&resolution, "optimizer.handoff.forceThresholdEvPerAngstrom");
    assert_eq!(threshold.value, ParamValue::Float(0.9));
    assert_eq!(threshold.layer, ConfigLayer::CliFlag);

    let mut upward = Resolver::new(Profile::EonLegacyIni);
    upward
        .merge_assignments(
            ConfigLayer::UserGlobalToml,
            vec![rgconf::input::Assignment {
                key: "optimizer.handoff.secondaryMethod".into(),
                value: ParamValue::Text("quickMin".into()),
                origin: "user.toml:1".into(),
                line: 1,
                column: 1,
                via: "user direct".into(),
                deprecated: false,
                deprecation_note: String::new(),
                refine_suffix: None,
            }],
        )
        .unwrap();
    upward
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Refine]\nopt_method = cg\n",
            "job.ini",
        )
        .unwrap();
    let raised = upward.resolve().unwrap();
    assert_eq!(
        field(&raised, "optimizer.handoff.secondaryMethod").value,
        ParamValue::Text("cg".into())
    );
    assert_eq!(
        field(&raised, "optimizer.handoff.secondaryMethod").layer,
        ConfigLayer::JobConfigFile
    );
}

#[test]
fn live_edit_refreshes_derived_band_force_and_rolls_back() {
    let mut resolution = resolved(Profile::EonLegacyIni);
    apply_edit(
        &mut resolution,
        "band.convergence.forceToleranceEvPerAngstrom",
        ParamValue::Float(0.04),
        EditOrigin::LiveCall,
    )
    .unwrap();
    apply_edit(
        &mut resolution,
        "optimizer.convergence.forceToleranceEvPerAngstrom",
        ParamValue::Float(0.03),
        EditOrigin::LiveCall,
    )
    .unwrap();
    assert_eq!(
        field(
            &resolution,
            "optimizer.convergence.forceToleranceEvPerAngstrom"
        )
        .value,
        ParamValue::Float(0.03)
    );
    assert_eq!(
        field(
            &resolution,
            "optimizer.convergence.forceToleranceEvPerAngstrom"
        )
        .status,
        ValueStatus::MutatedMidRun
    );
    assert_eq!(
        field(&resolution, "band.convergence.forceToleranceEvPerAngstrom").value,
        ParamValue::Float(0.04)
    );

    let mut derived = resolved(Profile::EonLegacyIni);
    apply_edit(
        &mut derived,
        "optimizer.convergence.forceToleranceEvPerAngstrom",
        ParamValue::Float(0.03),
        EditOrigin::LiveCall,
    )
    .unwrap();
    assert_eq!(
        field(&derived, "band.convergence.forceToleranceEvPerAngstrom").value,
        ParamValue::Float(0.03)
    );
    assert_eq!(
        field(&derived, "band.convergence.forceToleranceEvPerAngstrom").status,
        ValueStatus::DerivedFromUnset
    );
    let err = apply_edit(
        &mut derived,
        "optimizer.convergence.forceToleranceEvPerAngstrom",
        ParamValue::Float(0.0),
        EditOrigin::LiveCall,
    )
    .unwrap_err();
    assert!(err.to_string().contains("exclusive"), "{err}");
    assert_eq!(
        field(
            &derived,
            "optimizer.convergence.forceToleranceEvPerAngstrom"
        )
        .value,
        ParamValue::Float(0.03)
    );
    assert_eq!(
        field(&derived, "band.convergence.forceToleranceEvPerAngstrom").value,
        ParamValue::Float(0.03)
    );
}

#[test]
fn agreeing_potential_aliases_still_default_the_plugin_name() {
    let mut resolver = Resolver::new(Profile::EonLegacyIni);
    resolver
        .merge_ini(
            ConfigLayer::JobConfigFile,
            "[Potential]\npotential = plugin\n[RgpotPot]\nbackend = plugin\n",
            "both.ini",
        )
        .unwrap();
    let resolution = resolver.resolve().unwrap();
    assert_eq!(
        field(&resolution, "potential.arm").value,
        ParamValue::Text("plugin".into())
    );
    assert_eq!(
        field(&resolution, "potential.plugin.pluginName").value,
        ParamValue::Text("nwchemc".into())
    );
    assert_eq!(
        field(&resolution, "potential.plugin.pluginName").status,
        ValueStatus::ProfileDefault
    );
}

#[test]
fn mmf_bool_tokens_and_negative_infinity_sentinel() {
    let enabled = resolve_toml_fields(Profile::RgconfCanonical, "[band.mmf]\nuse_mmf = 1\n");
    assert_eq!(
        field(&enabled, "band.refine.ociNeb.mode").value,
        ParamValue::Text("inlinePeakImage".into())
    );
    let disabled = resolve_toml_fields(Profile::RgconfCanonical, "[band.mmf]\nuse_mmf = 0\n");
    assert_eq!(
        field(&disabled, "band.refine.ociNeb.mode").value,
        ParamValue::Text("disabled".into())
    );
    let mut ini = Resolver::new(Profile::EonLegacyIni);
    ini.merge_ini(
        ConfigLayer::JobConfigFile,
        "[Nudged Elastic Band]\nci_mmf = true\n",
        "mmf.ini",
    )
    .unwrap();
    let ini_resolution = ini.resolve().unwrap();
    assert_eq!(
        field(&ini_resolution, "band.refine.ociNeb.mode").value,
        ParamValue::Text("inlinePeakImage".into())
    );
    let named = resolve_toml_fields(
        Profile::RgconfCanonical,
        "[band.mmf]\nuse_mmf = \"postBandRefinement\"\n",
    );
    assert_eq!(
        field(&named, "band.refine.ociNeb.mode").value,
        ParamValue::Text("postBandRefinement".into())
    );

    let mut neg = Resolver::new(Profile::GpridgeLegacyToml);
    neg.merge_toml(
        ConfigLayer::JobConfigFile,
        "[band]\nspring_constant_min = -inf\n",
        "neg.toml",
    )
    .unwrap();
    let err = neg.resolve().unwrap_err();
    assert!(
        err.to_string().contains("finite") || err.to_string().contains("non finite"),
        "{err}"
    );
}
