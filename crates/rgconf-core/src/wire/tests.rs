// Copyright 2023--present rgconf developers

use super::tree::{self, Found, ARM, UNSET};
use super::{config_message, config_values, fields, fields_mut, patch_assignments, patch_message};
use crate::canonical;
use crate::catalog::{catalog, Catalog, ParamSpec};
use crate::change::apply_change;
use crate::edit::EditOrigin;
use crate::input::ConfigLayer;
use crate::provenance_capnp::param_value;
use crate::resolve::{Profile, Resolution, Resolver, ValueStatus};
use crate::rgconf_capnp::{rg_conf, rg_conf_patch};
use crate::value::{ParamValue, ScalarKind};
use capnp::introspect::{Introspect, Type, TypeVariant};
use capnp::message::Builder;
use capnp::schema::{EnumSchema, Field, StructSchema};
use capnp::schema_capnp::node;
use capnp::{dynamic_struct, dynamic_value, serialize};
use std::collections::BTreeSet;

/// The domains of the companion schemas, which are no part of `RgConf`.
const COMPANIONS: [&str; 3] = ["descriptor", "gpridge", "pullback"];

fn resolve(profile: Profile, text: &str) -> Resolution {
    let mut resolver = Resolver::new(profile);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, text, "job.toml")
        .expect("job file");
    resolver.resolve().expect("resolution")
}

fn canonical_run(text: &str) -> Resolution {
    resolve(Profile::RgconfCanonical, text)
}

fn text(value: &str) -> ParamValue {
    ParamValue::Text(value.into())
}

fn is_companion(key: &str) -> bool {
    let domain = key.split('.').next();
    COMPANIONS.iter().any(|name| domain == Some(*name))
}

/// The unions that a key lies in, from the outside, with the member it lies in.
fn arms_of(cat: &Catalog, key: &str) -> Vec<(String, ParamValue)> {
    let names: Vec<&str> = key.split('.').collect();
    (1..names.len())
        .filter_map(|at| {
            let arm = format!("{}.{ARM}", names[..at].join("."));
            match &cat.get(&arm)?.kind {
                ScalarKind::Enum(members) if members.iter().any(|name| name == names[at]) => {
                    Some((arm, text(names[at])))
                }
                _ => None,
            }
        })
        .collect()
}

/// What a message has for a parameter of a run.
fn value_in(run: &Resolution, spec: &ParamSpec) -> ParamValue {
    let field = &run.fields[&spec.key];
    if spec.unset_by_default && field.status == ValueStatus::DefaultValue {
        ParamValue::Unset
    } else {
        field.value.clone()
    }
}

#[test]
fn the_defaults_of_the_catalog_are_those_of_a_message() {
    let cat = catalog().expect("catalog");
    for spec in &cat.params {
        let mut message = Builder::new_default();
        let mut root: rg_conf::Builder<'_> = message.init_root();
        for (arm, member) in arms_of(cat, &spec.key) {
            let placed = tree::place(fields_mut(root.reborrow()), &arm, &member).expect(&arm);
            assert_ne!(placed, is_companion(&spec.key), "{arm}");
        }
        let found = tree::find(fields(root.into_reader()), &spec.key).expect(&spec.key);
        let expected = if is_companion(&spec.key) {
            Found::Nowhere
        } else if spec.unset_by_default {
            Found::Value(ParamValue::Unset)
        } else {
            Found::Value(spec.default_value.clone())
        };
        assert_eq!(found, expected, "{}", spec.key);
    }
}

/// A value of the same kind that is not the default.
fn another(spec: &ParamSpec) -> ParamValue {
    let count = matches!(spec.type_name.as_str(), "CountLimit" | "FeatureCount")
        || spec.type_name.ends_with(".CountLimit")
        || spec.type_name.ends_with(".FeatureCount");
    match (&spec.kind, &spec.default_value) {
        (ScalarKind::Bool, ParamValue::Bool(value)) => ParamValue::Bool(!value),
        (ScalarKind::Int, ParamValue::Int(0)) => ParamValue::Int(-3),
        (ScalarKind::Int, ParamValue::Int(value)) => ParamValue::Int(value - value.signum()),
        (ScalarKind::Uint, ParamValue::Uint(0)) => ParamValue::Uint(3),
        (ScalarKind::Uint, ParamValue::Uint(value)) => ParamValue::Uint(value - 1),
        (ScalarKind::Float, ParamValue::Float(value)) if value.is_finite() => {
            ParamValue::Float(value + 1.5)
        }
        (ScalarKind::Float, _) => ParamValue::Float(2.5),
        (ScalarKind::Text, _) if count => text("7"),
        (ScalarKind::Text, ParamValue::Text(value)) => ParamValue::Text(format!("{value}x")),
        (ScalarKind::Enum(names), ParamValue::Text(value)) => {
            text(names.iter().find(|name| *name != value).unwrap_or(value))
        }
        (ScalarKind::IntList, _) => ParamValue::IntList(vec![1, 2]),
        (ScalarKind::FloatList, _) => ParamValue::FloatList(vec![1.5, 0.0]),
        (ScalarKind::TextList, _) => ParamValue::TextList(vec!["a".into(), String::new()]),
        (kind, value) => panic!("{}: {value:?} is no {kind:?}", spec.key),
    }
}

#[test]
fn every_parameter_keeps_its_value_in_a_message() {
    let cat = catalog().expect("catalog");
    let mut run = canonical_run("");
    for spec in cat.params.iter().filter(|spec| spec.key != "activeProfile") {
        let value = another(spec);
        let mut before = Vec::new();
        let given = arms_of(cat, &spec.key)
            .into_iter()
            .chain([(spec.key.clone(), value.clone())]);
        for (key, value) in given {
            let field = run.fields.get_mut(&key).expect(&key);
            before.push(field.clone());
            field.value = value;
            field.status = ValueStatus::ExplicitlySet;
        }
        let message = config_message(&run).expect(&spec.key);
        let reader = canonical::read(&message.bytes).expect(&spec.key);
        let root: rg_conf::Reader<'_> = reader.get_root().expect(&spec.key);
        let found = tree::find(fields(root), &spec.key).expect(&spec.key);
        if is_companion(&spec.key) {
            assert_eq!(found, Found::Nowhere, "{}", spec.key);
        } else {
            assert_eq!(found, Found::Value(value), "{}", spec.key);
        }
        let left_out = message.unplaced.contains(&spec.key);
        assert_eq!(left_out, is_companion(&spec.key), "{}", spec.key);
        for field in before.into_iter().rev() {
            run.fields.insert(field.key.clone(), field);
        }
    }
}

#[test]
fn a_message_has_the_parameters_of_the_run() {
    const BAND: &str = r#"
[runtime]
job = "nudgedElasticBand"

[band]
imageCount = 9

[band.spring]
constantEvPerAngstrom2 = 4.0

[optimizer]
maxAtomMoveAngstrom = 0.05

[gpridge.run]
traceBandHistory = true

[ext.acme]
alpha = 1.5
names = ["a", "b"]
api_token = "abc"
"#;
    const PAFI: &str = r#"
[pafi]
targetError = 0.01

[pafi.estimator]
arm = "cartesianProjectedGradient"

[pafi.estimator.cartesianProjectedGradient]
samples = 400

[pafi.estimator.cartesianProjectedGradient.thermal]
arm = "temperatureK"
temperatureK = 300.0

[pafi.estimator.massWeightedMultiplier]
sampleSteps = 9000
"#;
    let cat = catalog().expect("catalog");
    for (profile, job, unplaced) in [
        (Profile::RgconfCanonical, "", &[][..]),
        (
            Profile::RgconfCanonical,
            BAND,
            &["ext.acme.api_token", "gpridge.run.traceBandHistory"],
        ),
        (
            Profile::GpridgePaper,
            PAFI,
            &["pafi.estimator.massWeightedMultiplier.sampleSteps"],
        ),
        (Profile::EonLegacyIni, "", &[]),
        (Profile::EonServerYaml, "", &[]),
        (Profile::GpridgeLegacyToml, "", &[]),
        (
            Profile::AseDropin,
            PAFI,
            &["pafi.estimator.massWeightedMultiplier.sampleSteps"],
        ),
    ] {
        let run = resolve(profile, job);
        let message = config_message(&run).expect("message");
        let user_set: Vec<_> = message
            .unplaced
            .iter()
            .filter(|key| crate::resolve::is_user(run.fields[*key].status))
            .collect();
        assert_eq!(user_set, unplaced, "{}", profile.name());

        let values = config_values(&message.bytes).expect("values");
        assert_eq!(values["activeProfile"], text(profile.name()));
        assert_eq!(
            values["rateSchema"],
            ParamValue::Uint(u64::from(job == PAFI))
        );
        for (key, value) in &values {
            match cat.get(key) {
                Some(_) if key == "activeProfile" || key == "rateSchema" => {}
                Some(spec) => assert_eq!(*value, value_in(&run, spec), "{key}"),
                None => assert_eq!(*value, run.fields[key].value, "{key}"),
            }
        }
        // What the message lacks is said to be missing, or lies in a union member
        // that is not selected.
        for field in run.fields.values() {
            let given = field.status != ValueStatus::DefaultValue;
            let expected = given && !message.unplaced.contains(&field.key);
            assert!(
                !expected || values.contains_key(&field.key),
                "{}",
                field.key
            );
        }
    }
}

#[test]
fn a_union_member_from_a_later_schema_is_an_error() {
    let mut message = Builder::new_default();
    message
        .init_root::<param_value::Builder<'_>>()
        .set_bool_val(true);
    let mut bytes = serialize::write_message_to_words(&message);
    let schema: StructSchema = match param_value::Owned::introspect().which() {
        TypeVariant::Struct(raw) => raw.into(),
        _ => unreachable!(),
    };
    let node::Struct(layout) = schema.get_proto().which().expect("a struct") else {
        unreachable!()
    };
    // The data of the root lies behind the frame and the root pointer, of eight
    // bytes each, and the number of the member is one of its sixteen-bit words.
    let at = 16 + 2 * layout.get_discriminant_offset() as usize;
    bytes[at] = 99;
    let reader = canonical::read(&bytes).expect("message");
    let value: param_value::Reader<'_> = reader.get_root().expect("root");
    let refusal = tree::selected(fields(value))
        .err()
        .map(|err| err.to_string());
    assert_eq!(
        refusal.as_deref(),
        Some("Failed: a union has a member selected that this schema does not have")
    );
    assert!(super::take_value(value).is_err());
}

/// A patch that `write` fills.
fn patch(write: impl FnOnce(rg_conf_patch::Builder<'_>)) -> Vec<u8> {
    let mut message = Builder::new_default();
    write(message.init_root());
    serialize::write_message_to_words(&message)
}

/// The assignments of a patch as pairs.
fn pairs(patch: &[u8], run: &Resolution) -> Vec<(String, ParamValue)> {
    patch_assignments(patch, run)
        .expect("a patch")
        .into_iter()
        .map(|hit| (hit.key, hit.value))
        .collect()
}

#[test]
fn a_patch_of_keys_gives_back_its_values() {
    let run = canonical_run("");
    let changes: Vec<(String, ParamValue)> = [
        ("optimizer.maxAtomMoveAngstrom", ParamValue::Float(0.05)),
        (
            "optimizer.convergence.forceToleranceEvPerAngstrom",
            ParamValue::Unset,
        ),
        ("runtime.job", text("saddleSearch")),
        ("ext.acme.flag", ParamValue::Bool(true)),
        ("ext.acme.shift", ParamValue::Int(-4)),
        ("ext.acme.count", ParamValue::Uint(u64::MAX)),
        ("ext.acme.shifts", ParamValue::IntList(vec![-1, 0, 7])),
        ("ext.acme.weights", ParamValue::FloatList(vec![0.5, -0.25])),
        (
            "ext.acme.names",
            ParamValue::TextList(vec!["a".into(), String::new()]),
        ),
        ("ext.acme.nothing", ParamValue::TextList(Vec::new())),
    ]
    .into_iter()
    .map(|(key, value)| (key.to_string(), value))
    .collect();
    let bytes = patch_message("a controller", &changes).expect("a patch");
    assert_eq!(pairs(&bytes, &run), changes);
    let origins: Vec<String> = patch_assignments(&bytes, &run)
        .expect("a patch")
        .into_iter()
        .map(|hit| hit.origin)
        .collect();
    assert_eq!(origins[0], "a controller:1");
    assert_eq!(origins[9], "a controller:10");
}

#[test]
fn a_refusal_names_the_source_of_the_patch_like_a_file() {
    let mut run = canonical_run("");
    let too_small = [(
        "optimizer.maxAtomMoveAngstrom".to_string(),
        ParamValue::Float(-1.0),
    )];
    for (source, place) in [("", "patch:1:1"), ("tuning.toml", "tuning.toml:1:1")] {
        let bytes = patch_message(source, &too_small).expect("a patch");
        let change = patch_assignments(&bytes, &run).expect("assignments");
        let refusal = apply_change(&mut run, &change, EditOrigin::RpcControl).expect_err(source);
        assert_eq!(
            refusal.to_string(),
            format!(
                "{place}: optimizer.maxAtomMoveAngstrom: value -1 is not above the exclusive \
                 minimum 0"
            )
        );
    }
    let file = {
        let mut resolver = Resolver::new(Profile::RgconfCanonical);
        let job = "\n[optimizer]\nmaxAtomMoveAngstrom = -1.0\n";
        resolver
            .merge_toml(ConfigLayer::JobConfigFile, job, "job.toml")
            .and_then(|()| resolver.resolve())
            .expect_err("a file")
            .to_string()
    };
    assert_eq!(
        file,
        "job.toml:3:1: optimizer.maxAtomMoveAngstrom: value -1 is not above the exclusive minimum 0"
    );

    let unknown = [("optimizer.speed".to_string(), ParamValue::Float(1.0))];
    let bytes = patch_message("", &unknown).expect("a patch");
    assert_eq!(
        patch_assignments(&bytes, &run)
            .expect_err("unknown")
            .to_string(),
        "patch:1:1: [optimizer] speed: unknown parameter"
    );
}

const ESTIMATOR: &str = "pafi.estimator";

/// A run with values below both members of a union, of which one is selected.
fn pafi_run() -> Resolution {
    canonical_run(
        r#"
[pafi.estimator]
arm = "cartesianProjectedGradient"

[pafi.estimator.cartesianProjectedGradient]
samples = 400

[pafi.estimator.cartesianProjectedGradient.thermal]
arm = "temperatureK"
temperatureK = 300.0

[pafi.estimator.massWeightedMultiplier]
burnInSteps = 600
sampleSteps = 9000

[pafi.estimator.massWeightedMultiplier.placement]
arm = "adaptive"

[pafi.estimator.massWeightedMultiplier.placement.adaptive]
maxPlanes = 21
"#,
    )
}

#[test]
fn a_patch_of_the_selected_member_leaves_its_other_values() {
    let mut run = pafi_run();
    let bytes = patch(|mut root| {
        root.reborrow().init_rate_schema().set_value(1);
        root.init_pafi()
            .init_estimator()
            .init_cartesian_projected_gradient()
            .init_samples()
            .set_value(500);
    });
    let samples = format!("{ESTIMATOR}.cartesianProjectedGradient.samples");
    assert_eq!(pairs(&bytes, &run), [(samples, ParamValue::Uint(500))]);
    let change = patch_assignments(&bytes, &run).expect("a patch");
    apply_change(&mut run, &change, EditOrigin::RpcControl).expect("a live change");
    let temperature = format!("{ESTIMATOR}.cartesianProjectedGradient.thermal.temperatureK");
    assert_eq!(run.fields[&temperature].value, ParamValue::Float(300.0));
}

#[test]
fn a_union_member_that_a_patch_selects_starts_from_its_defaults() {
    let mut run = pafi_run();
    let bytes = patch(|mut root| {
        root.reborrow().init_rate_schema().set_value(1);
        let mut member = root
            .init_pafi()
            .init_estimator()
            .init_mass_weighted_multiplier();
        member.reborrow().init_burn_in_steps().set_value(700);
        member
            .init_placement()
            .init_adaptive()
            .init_initial_planes()
            .set_value(7);
    });
    let change = patch_assignments(&bytes, &run).expect("a patch");
    assert_eq!(
        apply_change(&mut run, &change, EditOrigin::RpcControl)
            .expect_err("a live change")
            .to_string(),
        "`pafi.estimator.arm` is restartOnly and cannot change during a live run"
    );
    apply_change(&mut run, &change, EditOrigin::CheckpointRestart).expect("a restart");
    let member = format!("{ESTIMATOR}.massWeightedMultiplier");
    for (key, value) in [
        (format!("{ESTIMATOR}.arm"), text("massWeightedMultiplier")),
        (format!("{member}.burnInSteps"), ParamValue::Uint(700)),
        (format!("{member}.sampleSteps"), ParamValue::Uint(4000)),
        (format!("{member}.placement.arm"), text("adaptive")),
        (
            format!("{member}.placement.adaptive.initialPlanes"),
            ParamValue::Uint(7),
        ),
        (
            format!("{member}.placement.adaptive.maxPlanes"),
            ParamValue::Uint(33),
        ),
    ] {
        assert_eq!(run.fields[&key].value, value, "{key}");
    }
    let values = config_values(&config_message(&run).expect("a message").bytes).expect("values");
    assert_eq!(
        values[&format!("{member}.sampleSteps")],
        ParamValue::Uint(4000)
    );
}

#[test]
fn a_whole_section_changes_what_is_different() {
    let run = canonical_run("[potential]\narm = \"lj\"\n\n[potential.lj]\nu0 = 0.5\npsi = 2.0\n");
    let whole = |write: &dyn Fn(crate::potential_capnp::potential_config::Builder<'_>)| {
        patch(|root| {
            let mut potential = root.init_potential();
            potential.set_has_backend_override(true);
            write(potential.init_backend_config());
        })
    };
    let bytes = whole(&|config| {
        let mut lj = config.init_lj();
        lj.set_u0(0.5);
        lj.set_cutoff(12.0);
    });
    // `psi` is at its default in the section, and the run has another value.
    assert_eq!(
        pairs(&bytes, &run),
        [
            ("potential.lj.psi".to_string(), ParamValue::Float(1.0)),
            ("potential.lj.cutoff".to_string(), ParamValue::Float(12.0)),
        ]
    );
    let bytes = whole(&|config| config.init_morse().set_a(1.7));
    assert_eq!(
        pairs(&bytes, &run),
        [
            ("potential.arm".to_string(), text("morse")),
            ("potential.morse.a".to_string(), ParamValue::Float(1.7)),
        ]
    );
}

#[test]
fn what_a_patch_says_about_one_parameter_comes_before_a_whole_section() {
    let mut run = canonical_run(
        "[potential]\narm = \"lj\"\n\n[potential.lj]\ncutoff = 9.0\n\n\
         [potential.common]\ncharge = 1\nspinMultiplicity = 3\n",
    );
    let bytes = patch(|mut root| {
        let mut potential = root.reborrow().init_potential();
        potential.set_has_backend_override(true);
        let mut config = potential.init_backend_config();
        config.reborrow().init_lj().set_cutoff(12.0);
        config.reborrow().init_common().set_spin_multiplicity(2);
        // The overlay of the section, and below an assignment by its key.
        config.init_common_patch().init_smearing_kind().set_value(2);
        let mut item = root.init_assignments(1).get(0);
        item.set_canonical_key("potential.common.spinMultiplicity");
        item.init_value().set_int64_val(4);
    });
    let expected = [
        ("potential.lj.cutoff", ParamValue::Float(12.0)),
        // The section has no charge, so the one of the run goes.
        ("potential.common.charge", ParamValue::Int(0)),
        ("potential.common.smearing.kind", text("gaussian")),
        ("potential.common.spinMultiplicity", ParamValue::Int(4)),
    ];
    let expected = expected.map(|(key, value)| (key.to_string(), value));
    assert_eq!(pairs(&bytes, &run), expected);
    let change = patch_assignments(&bytes, &run).expect("a patch");
    apply_change(&mut run, &change, EditOrigin::CheckpointRestart).expect("a restart");
    for (key, value) in expected {
        assert_eq!(run.fields[&key].value, value, "{key}");
    }
}

#[test]
fn a_rate_section_of_another_layout_is_refused() {
    let run = canonical_run("");
    let refusal = "Cap'n Proto message: its rate sections have the layout 0, and this schema has \
                   the layout 1";
    let bytes = patch(|root| root.init_pafi().init_max_rounds().set_value(2));
    let refused = patch_assignments(&bytes, &run).expect_err("a patch");
    assert_eq!(refused.to_string(), refusal);
    let mut message = Builder::new_default();
    message
        .init_root::<rg_conf::Builder<'_>>()
        .init_pafi()
        .set_max_rounds(2);
    let refused = config_values(&serialize::write_message_to_words(&message));
    assert_eq!(refused.expect_err("a message").to_string(), refusal);
}

#[test]
fn a_section_and_a_key_may_not_contradict_each_other() {
    let mut run = canonical_run("");
    let bytes = patch(|mut root| {
        root.reborrow()
            .init_optimizer()
            .init_max_atom_move_angstrom()
            .set_value(0.1);
        let mut item = root.init_assignments(1).get(0);
        item.set_canonical_key("optimizer.maxAtomMoveAngstrom");
        item.init_value().set_float64_val(0.3);
    });
    let change = patch_assignments(&bytes, &run).expect("a patch");
    assert_eq!(
        apply_change(&mut run, &change, EditOrigin::RpcControl)
            .expect_err("two values")
            .to_string(),
        "contradictory values for `optimizer.maxAtomMoveAngstrom`: `0.1` from [optimizer] \
         maxAtomMoveAngstrom and `0.3` from [optimizer] maxAtomMoveAngstrom"
    );
}

/// The paths to everything that a patch can say: its values and its words.
fn statements(schema: StructSchema, path: &[Field], out: &mut Vec<Vec<Field>>) {
    for field in schema.get_fields().expect("fields") {
        let name = tree::name_of(field).expect("a name");
        let kind = field.get_type().which();
        // `hasName` says whether `name` is set.
        if name.starts_with("has") && matches!(kind, TypeVariant::Bool) {
            continue;
        }
        let mut path = path.to_vec();
        path.push(field);
        match kind {
            TypeVariant::Struct(raw) if name != "backendConfig" => {
                statements(raw.into(), &path, out);
            }
            _ => out.push(path),
        }
    }
}

/// A value for a field, as it is in the message and as a parameter.
fn sample(kind: Type) -> Option<(dynamic_value::Reader<'static>, ParamValue)> {
    use dynamic_value::Reader;
    Some(match kind.which() {
        TypeVariant::Bool => (Reader::Bool(true), ParamValue::Bool(true)),
        TypeVariant::Int32 => (Reader::Int32(-5), ParamValue::Int(-5)),
        TypeVariant::Int64 => (Reader::Int64(-6), ParamValue::Int(-6)),
        TypeVariant::UInt8 => (Reader::UInt8(2), ParamValue::Uint(2)),
        TypeVariant::UInt16 => (Reader::UInt16(16), ParamValue::Uint(16)),
        TypeVariant::UInt32 => (Reader::UInt32(32), ParamValue::Uint(32)),
        TypeVariant::UInt64 => (Reader::UInt64(64), ParamValue::Uint(64)),
        TypeVariant::Float64 => (Reader::Float64(2.5), ParamValue::Float(2.5)),
        TypeVariant::Text => (Reader::Text("words".into()), text("words")),
        TypeVariant::Enum(raw) => {
            let schema: EnumSchema = raw.into();
            let last = schema.get_enumerants().ok()?.iter().last()?;
            let name = last.get_proto().get_name().ok()?.to_str().ok()?;
            let value = dynamic_value::Enum::new(last.get_ordinal(), schema);
            (Reader::Enum(value), text(name))
        }
        _ => return None,
    })
}

/// Says one thing in a patch, and gives the value it says.
fn say(mut at: dynamic_struct::Builder<'_>, path: &[Field]) -> ParamValue {
    let (field, rest) = path.split_first().expect("a path");
    let name = tree::name_of(*field).expect("a name");
    let flag = format!("has{}{}", name[..1].to_uppercase(), &name[1..]);
    if let Some(flag) = at.get_schema().find_field_by_name(&flag).expect(name) {
        at.set(flag, true.into()).expect(name);
    }
    if !rest.is_empty() {
        return match at.init(*field).expect(name) {
            dynamic_value::Builder::Struct(inner) => say(inner, rest),
            _ => unreachable!("{name}"),
        };
    }
    let kind = field.get_type();
    if matches!(kind.which(), TypeVariant::Void) {
        at.clear(*field).expect(name);
        return ParamValue::Unset;
    }
    if let TypeVariant::List(element) = kind.which() {
        let dynamic_value::Builder::List(mut list) = at.initn(*field, 1).expect(name) else {
            unreachable!("{name}")
        };
        let Some((value, item)) = sample(element) else {
            return ParamValue::Unset;
        };
        list.set(0, value).expect(name);
        return match item {
            ParamValue::Int(item) => ParamValue::IntList(vec![item]),
            ParamValue::Uint(item) => ParamValue::IntList(vec![item as i64]),
            ParamValue::Float(item) => ParamValue::FloatList(vec![item]),
            ParamValue::Text(item) => ParamValue::TextList(vec![item]),
            item => unreachable!("{name}: {item}"),
        };
    }
    let (value, said) = sample(kind).expect(name);
    at.set(*field, value).expect(name);
    said
}

/// The parameter that a path through a patch means, with the word that stands at
/// its end when that is a word.
fn meaning(cat: &Catalog, path: &str, is_word: bool) -> (String, Option<String>) {
    // Two sections call some of their parameters otherwise.
    let otherwise = [
        (
            "potential.commonPatch.smearingKind",
            "potential.common.smearing.kind",
        ),
        (
            "potential.commonPatch.smearingWidthEv",
            "potential.common.smearing.widthEv",
        ),
        ("potential.commonPatch", "potential.common"),
        (
            "eonLegacy.pathsMainDirectory",
            "eonLegacy.paths.mainDirectory",
        ),
        ("eonLegacy.communicatorKind", "eonLegacy.communicator.kind"),
        (
            "eonLegacy.communicatorClientPath",
            "eonLegacy.communicator.clientPath",
        ),
        (
            "eonLegacy.ranksPerImage",
            "eonLegacy.mpiLayout.ranksPerImage",
        ),
    ];
    let path = otherwise
        .iter()
        .find_map(|(patch, key)| Some(format!("{key}{}", path.strip_prefix(patch)?)))
        .unwrap_or_else(|| path.to_string());
    let mut names: Vec<&str> = path.split('.').collect();
    let word = if is_word { names.pop() } else { None };
    // `set` is what a patch calls the value of an optional parameter.
    for name in &mut names {
        if *name == "set" {
            *name = "value";
        }
    }
    let mut key = names.join(".");
    // The value of an optional, or the number in a count.
    if !is_word && cat.get(&key).is_none() {
        names.pop();
        let whole = names.join(".");
        if cat.get(&whole).is_some() {
            key = whole;
        }
    }
    (key, word.map(str::to_string))
}

#[test]
fn everything_that_a_patch_can_say_reaches_its_parameter() {
    let cat = catalog().expect("catalog");
    let run = canonical_run("");
    let schema: StructSchema = match rg_conf_patch::Owned::introspect().which() {
        TypeVariant::Struct(raw) => raw.into(),
        _ => unreachable!(),
    };
    let mut paths = Vec::new();
    for section in schema.get_fields().expect("sections") {
        match (
            tree::name_of(section).expect("a name"),
            section.get_type().which(),
        ) {
            ("rateSchema" | "extensions" | "assignments", _) => {}
            (_, TypeVariant::Struct(raw)) => statements(raw.into(), &[section], &mut paths),
            _ => {}
        }
    }
    let (mut refused, mut together) = (BTreeSet::new(), BTreeSet::new());
    for path in &paths {
        let names: Vec<&str> = path.iter().map(|at| tree::name_of(*at).unwrap()).collect();
        let said_path = names.join(".");
        if said_path == "potential.backendConfig" {
            continue;
        }
        let mut message = Builder::new_default();
        let mut root: rg_conf_patch::Builder<'_> = message.init_root();
        root.reborrow()
            .init_rate_schema()
            .set_value(super::RATE_SCHEMA);
        let said = say(fields_mut(root), path);
        let bytes = serialize::write_message_to_words(&message);
        let last = path.last().expect("a path").get_type();
        let is_word = matches!(last.which(), TypeVariant::Void);
        let (key, word) = meaning(cat, &said_path, is_word);
        let assignments = match patch_assignments(&bytes, &run) {
            Ok(assignments) => assignments,
            Err(refusal) => {
                let refusal = refusal.to_string();
                assert!(
                    refusal.ends_with("unknown parameter"),
                    "{said_path}: {refusal}"
                );
                refused.insert(said_path);
                continue;
            }
        };
        let given = |key: &str| {
            let mut hits = assignments.iter().filter(|hit| hit.key == key);
            let hit = hits.next().map(|hit| hit.value.clone());
            assert!(hits.next().is_none(), "{said_path} gives {key} twice");
            hit
        };
        let arm = format!("{key}.{ARM}");
        // To say something about a union member selects it.
        let mut expected = arms_of(cat, &arm);
        match word.as_deref() {
            Some(UNSET | "unchanged") => {}
            Some("clear") if cat.get(&arm).is_some() => expected.push((arm, text(UNSET))),
            Some("clear") => expected.push((key.clone(), ParamValue::Unset)),
            Some(word) if cat.get(&arm).is_some() => expected.push((arm, text(word))),
            Some(word) => expected.push((key.clone(), text(word))),
            None => {
                let spec = cat
                    .get(&key)
                    .unwrap_or_else(|| panic!("{said_path}: no {key}"));
                // The patch gives the number of a kind, and 2 is the third one.
                let said = match key.as_str() {
                    "potential.common.smearing.kind" => text("gaussian"),
                    _ => said,
                };
                expected.push((key.clone(), spec.kind.coerce(&said).expect(&said_path)));
            }
        }
        for (key, value) in &expected {
            match given(key) {
                Some(value_given) => assert_eq!(value_given, *value, "{said_path}: {key}"),
                // A member that is selected already needs no assignment.
                None => assert_eq!(run.fields[key].value, *value, "{said_path}: {key}"),
            }
        }
        for hit in &assignments {
            if !expected.iter().any(|(key, _)| *key == hit.key) {
                together.insert(format!("{said_path} gives {}", hit.key));
            }
        }
    }
    assert!(paths.len() > 600, "{} statements", paths.len());
    // What a patch can say but no key reaches, so that a file cannot say it either:
    // the overlays that one part of a run has over the settings of the whole, and two
    // lists.
    let without_key = [
        "bondConstraints",
        "cell.periodic",
        "secondaryOptimizerPatch",
        "thermostatOverride",
    ];
    let mut met = BTreeSet::new();
    for path in &refused {
        let member = without_key.iter().find(|name| path.contains(**name));
        met.insert(*member.unwrap_or_else(|| panic!("{path} is refused")));
    }
    assert_eq!(met.into_iter().collect::<Vec<_>>(), without_key);
    // An axis mask has a value for each of its axes, so to give one gives them all.
    // And a charge says that there is one.
    let axes = "pafi.estimator.massWeightedMultiplier.translationInvariance";
    let mut expected: BTreeSet<String> = ["xy", "xz", "yx", "yz", "zx", "zy"]
        .iter()
        .map(|pair| {
            let (given, other) = pair.split_at(1);
            format!("{axes}.set.{given} gives {axes}.value.{other}")
        })
        .collect();
    expected
        .insert("potential.commonPatch.charge.value gives potential.common.hasCharge".to_string());
    assert_eq!(together, expected);
}
