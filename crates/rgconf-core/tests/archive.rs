// Copyright 2023--present rgconf developers

//! The archive of a run: written while the run goes on, read back, and refused
//! when a part of it has changed.

#![cfg(feature = "capnp-wire")]

mod scratch;

use capnp::message::{Builder, ReaderOptions};
use capnp::serialize::{read_message, write_message_to_words};
use ed25519_dalek::SigningKey;
use rfc9162_tiles::index::identity;
use rfc9162_tiles::{Cosigner, PackStore, TileStore};
use rgconf::archive::{
    cyclonedx_manifest, hydrate, run_origin, Artifact, ArtifactRole, Occasion, Position,
    RunArchive, RunInputs, RunRecord, Signer, Verifier,
};
use rgconf::canonical::{canonicalize, framed};
use rgconf::catalog::catalog;
use rgconf::input::assign_key;
use rgconf::provenance_capnp::{
    hydrated_run_archive, sbom_manifest, PackageEcosystem, StateTransitionAction,
};
use rgconf::resolve::ResolvedField;
use rgconf::{
    apply_change, ConfigLayer, Edit, EditAction, EditOrigin, ParamValue, Profile, ProvenanceLog,
    Resolution, Resolver, ValueStatus,
};
use scratch::Scratch;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

const RUN: &str = "0b7c1f7e-2f0a-4a52-9f53-6f2c5a1f0c11";
const NEXT_RUN: &str = "5d2f8f36-8f0e-4c55-8a53-9a7b7f5f8e02";

const MOVE: &str = "optimizer.maxAtomMoveAngstrom";
/// Follows from `MOVE` as long as nothing sets it.
const OFFSET: &str = "processSearch.minimizationOffsetAngstrom";
const TOLERANCE: &str = "optimizer.convergence.forceToleranceEvPerAngstrom";
const SECRET: &str = "ext.acme.apiKey";

const JOB: &str = "[optimizer]\nmaxAtomMoveAngstrom = 0.2\n\n[ext.acme]\napiKey = \"hunter2\"\n";
const REACTANT: &[u8] = b"2 atoms\nPt 0 0 0\nPt 0 0 2.7\n";
const MESSAGE: &str = "repro/archive.bin";
const PACK: &str = "repro/.sidecar/pack";

fn signer(run: &str, seed: u8) -> Signer {
    let key = SigningKey::from_bytes(&[seed; 32]);
    Signer::new(&run_origin(run).unwrap(), key).unwrap()
}

fn key() -> Verifier {
    signer(RUN, 1).verifier()
}

fn resolution(job: &str) -> Resolution {
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver
        .merge_toml(ConfigLayer::JobConfigFile, job, "job.toml")
        .unwrap();
    resolver.resolve().unwrap()
}

fn change(run: &mut Resolution, pairs: &[(&str, ParamValue)]) -> Vec<Edit> {
    let assign = |(key, value): &(&str, ParamValue)| assign_key(key, value.clone(), "patch", 1);
    let change: Result<Vec<_>, _> = pairs.iter().map(assign).collect();
    apply_change(run, &change.unwrap(), EditOrigin::RpcControl).unwrap()
}

fn step(number: u64) -> Position {
    Position {
        outer_iteration: number,
        inner_step: 0,
        force_evaluations: 10 * number,
    }
}

fn occasion(number: u64) -> Occasion {
    Occasion::new(step(number), "controller", "a test")
}

/// A software manifest with a length from which on an artifact is a file.
fn threshold(bytes: u64) -> Vec<u8> {
    let mut message = Builder::new_default();
    let mut manifest: sbom_manifest::Builder<'_> = message.init_root();
    manifest.set_inline_artifact_threshold_bytes(bytes);
    write_message_to_words(&message)
}

/// What the archive of a run has to say about its parameters.
fn expected(run: &Resolution) -> BTreeMap<String, ParamValue> {
    let cat = catalog().unwrap();
    let value = |key: &str, field: &ResolvedField| {
        let optional = cat.get(key).is_some_and(|spec| spec.unset_by_default);
        if key == SECRET {
            ParamValue::Text("redacted".into())
        } else if optional && field.status == ValueStatus::DefaultValue {
            ParamValue::Unset
        } else {
            field.value.clone()
        }
    };
    let fields = run.fields.iter();
    fields
        .map(|(key, field)| (key.clone(), value(key, field)))
        .collect()
}

/// A run with three parameters, an artifact in the pack and one that is a file, and
/// a change with the state behind it.
fn small_run(dir: &Path) -> RunArchive {
    let mut run = resolution(JOB);
    let edits = change(&mut run, &[(MOVE, ParamValue::Float(0.05))]);
    let mut start = resolution(JOB);
    start
        .fields
        .retain(|key, _| [MOVE, OFFSET, TOLERANCE].contains(&key.as_str()));
    let inputs = RunInputs::new(RUN)
        .with_config_files(["job.toml"])
        .with_sbom(threshold(100))
        .with_artifacts(vec![
            Artifact::bytes(
                ArtifactRole::ReactantStructure,
                "reactant.con",
                REACTANT.into(),
            ),
            Artifact::bytes(ArtifactRole::PotentialModel, "model.pt", vec![7; 5000]),
        ]);
    let mut archive = RunArchive::begin(dir, &inputs, &start, signer(RUN, 1)).unwrap();
    let with_state = occasion(3).with_state(b"velocities".to_vec());
    archive.record(&edits, &with_state).unwrap();
    archive
}

/// Changes the message of an archive and writes it in canonical form again.
fn rewrite(dir: &Path, change: impl FnOnce(hydrated_run_archive::Builder<'_>)) {
    let path = dir.join(MESSAGE);
    let bytes = fs::read(&path).unwrap();
    let message = read_message(bytes.as_slice(), ReaderOptions::new()).unwrap();
    let mut changed = Builder::new_default();
    let root: hydrated_run_archive::Reader<'_> = message.get_root().unwrap();
    changed.set_root(root).unwrap();
    change(changed.get_root().unwrap());
    let canonical = canonicalize(&write_message_to_words(&changed)).unwrap();
    fs::write(&path, framed(&canonical).unwrap()).unwrap();
}

fn refusal(dir: &Path, trusted: &[Verifier]) -> String {
    match RunRecord::open(dir, trusted) {
        Ok(_) => panic!("{} was taken for intact", dir.display()),
        Err(err) => err.to_string(),
    }
}

fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(files_below(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn a_finished_run_comes_back_from_its_archive() {
    let scratch = Scratch::new();
    let model = scratch.join("model.pt");
    fs::write(&model, [7; 5000]).unwrap();
    let inputs = RunInputs::new(RUN)
        .with_created_at(UNIX_EPOCH + Duration::from_secs(1_709_251_199))
        .with_config_files(["site.toml", "job.toml"])
        .with_sbom(threshold(4096))
        .with_artifacts(vec![
            Artifact::bytes(
                ArtifactRole::ReactantStructure,
                "reactant.con",
                REACTANT.into(),
            )
            .with_media_type("chemical/x-con"),
            Artifact::file(ArtifactRole::PotentialModel, "model.pt", &model),
        ]);
    let mut run = resolution(JOB);
    let dir = scratch.join("run");
    let mut archive = RunArchive::begin(&dir, &inputs, &run, signer(RUN, 1)).unwrap();

    let edits = change(
        &mut run,
        &[
            (TOLERANCE, ParamValue::Float(0.02)),
            (MOVE, ParamValue::Float(0.05)),
        ],
    );
    let why = Occasion::new(step(3), "controller", "smaller steps")
        .with_actions(vec![EditAction::ResetLbfgsHistory])
        .with_state(b"velocities".to_vec());
    // The run, its software, two artifacts and their manifest come first.
    assert_eq!(archive.record(&edits, &why).unwrap(), 5..8);
    let edits = change(&mut run, &[(MOVE, ParamValue::Unset)]);
    assert_eq!(archive.record(&edits, &occasion(7)).unwrap(), 9..11);
    let note = archive.finish().unwrap();

    let record = RunRecord::open(&dir, &[key()]).unwrap();
    assert!(record.trusted);
    assert_eq!(record.run_uuid, RUN);
    assert_eq!(record.created_at, "2024-02-29T23:59:59Z");
    assert_eq!(record.profile, Profile::RgconfCanonical);
    assert_eq!(record.parent, None);
    assert_eq!(record.checkpoint, note);
    assert_eq!(record.later_entries, 0);
    assert_eq!(record.values, expected(&run));

    let lines: Vec<String> = record.edits.iter().map(ToString::to_string).collect();
    let default = &run.fields[MOVE];
    assert_eq!(
        lines,
        [
            format!(
                "step 3.0 after 30 force evaluations: {TOLERANCE} from 0.01 to 0.02 \
                 (userRpcControl, controller: smaller steps)"
            ),
            format!(
                "step 3.0 after 30 force evaluations: {MOVE} from 0.2 to 0.05 \
                 (userRpcControl, controller: smaller steps)"
            ),
            format!(
                "step 3.0 after 30 force evaluations: {OFFSET} from 0.2 to 0.05 (derived:{MOVE})"
            ),
            format!(
                "step 7.0 after 70 force evaluations: {MOVE} from 0.05 to {} ({})",
                default.value, default.origin
            ),
            format!(
                "step 7.0 after 70 force evaluations: {OFFSET} from 0.05 to {} (derived:{MOVE})",
                default.value
            ),
        ]
    );
    let entries: Vec<u64> = record.edits.iter().map(|edit| edit.entry).collect();
    assert_eq!(entries, [5, 6, 7, 9, 10]);
    assert_eq!(
        record.edits[0].actions,
        [StateTransitionAction::ResetLbfgsHistory]
    );
    assert!(record.edits[0].elapsed <= record.edits[3].elapsed);
    let state = record.edits[2].state.as_deref().unwrap();
    assert_eq!(record.blob(state).unwrap(), b"velocities");
    assert_eq!(record.edits[3].state, None);

    let [reactant, model] = &record.artifacts[..] else {
        panic!("{:?}", record.artifacts)
    };
    assert_eq!((reactant.entry, model.entry), (2, 3));
    assert_eq!(reactant.role, ArtifactRole::ReactantStructure);
    assert_eq!(reactant.media_type, "chemical/x-con");
    assert_eq!(reactant.file, None);
    assert_eq!(record.bytes(reactant).unwrap(), REACTANT);
    assert_eq!((model.name.as_str(), model.size), ("model.pt", 5000));
    assert_eq!(model.sha256, rfc9162::hex(&identity(&[7; 5000])));
    let file = Path::new("artifacts/sha256").join(&model.sha256);
    assert_eq!(model.file.as_ref(), Some(&file));
    assert_eq!(record.bytes(model).unwrap(), [7; 5000]);
}

#[test]
fn a_message_alone_says_the_same_without_the_bytes() {
    let scratch = Scratch::new();
    small_run(&scratch).finish().unwrap();
    let message = fs::read(scratch.join(MESSAGE)).unwrap();
    let alone = RunRecord::read(&message, &[key()]).unwrap();
    let whole = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!(alone.values, whole.values);
    assert_eq!(alone.edits, whole.edits);
    assert_eq!(alone.artifacts, whole.artifacts);
    assert_eq!(
        alone.bytes(&alone.artifacts[0]).unwrap_err().to_string(),
        "run archive: a message alone does not have the bytes of its files"
    );
}

#[test]
fn a_run_that_stopped_is_complete_after_hydrate() {
    let scratch = Scratch::new();
    let mut run = resolution(JOB);
    let inputs = RunInputs::new(RUN);
    let mut archive = RunArchive::begin(&*scratch, &inputs, &run, signer(RUN, 1)).unwrap();
    let begun = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!((begun.later_entries, begun.edits.len()), (0, 0));

    let edits = change(&mut run, &[(MOVE, ParamValue::Float(0.05))]);
    archive.record(&edits, &occasion(3)).unwrap();
    let note = archive.note().clone();
    // The process is gone, and the lock of its log still lies there.
    std::mem::forget(archive);
    assert!(scratch.join("repro/.sidecar/pack.lock").exists());

    // Two edits and their manifest.
    let stopped = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!((stopped.later_entries, stopped.edits.len()), (3, 0));
    assert_eq!(hydrate(&scratch).unwrap(), note);
    let whole = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!((whole.later_entries, whole.edits.len()), (0, 2));
    assert_eq!(whole.values, expected(&run));
    assert_eq!(whole.checkpoint, note);

    let message = fs::read(scratch.join(MESSAGE)).unwrap();
    assert_eq!(hydrate(&scratch).unwrap(), note);
    assert_eq!(fs::read(scratch.join(MESSAGE)).unwrap(), message);
}

#[test]
fn a_checkpoint_is_an_archive_that_a_run_can_start_from() {
    let scratch = Scratch::new();
    let mut run = resolution(JOB);
    let inputs = RunInputs::new(RUN)
        .with_sbom(threshold(100))
        .with_artifacts(vec![Artifact::bytes(
            ArtifactRole::PotentialModel,
            "model.pt",
            vec![7; 5000],
        )]);
    let mut archive =
        RunArchive::begin(scratch.join("run"), &inputs, &run, signer(RUN, 1)).unwrap();
    let edits = change(&mut run, &[(MOVE, ParamValue::Float(0.05))]);
    archive.record(&edits, &occasion(3)).unwrap();

    let at = scratch.join("step-4");
    let refused = [
        (PathBuf::from("step-4"), "is not an absolute path"),
        (
            PathBuf::from("/"),
            "is not the path of a directory to be made",
        ),
        (scratch.join("run"), "exists already"),
        (
            scratch.join("none/step-4"),
            "is in a directory that does not exist",
        ),
    ];
    for (path, why) in refused {
        let refusal = archive.checkpoint(&path, &[]).unwrap_err().to_string();
        assert_eq!(refusal, format!("run archive: `{}` {why}", path.display()));
    }
    let positions = Artifact::bytes(ArtifactRole::ReactantStructure, "positions", vec![1; 200]);
    let note = archive.checkpoint(&at, &[positions]).unwrap();
    assert_eq!(*archive.note(), note);
    let again = archive.checkpoint(&at, &[]).unwrap_err().to_string();
    assert!(again.ends_with("exists already"), "{again}");
    let there = expected(&run);

    // The run goes on, and the checkpoint stays what it is.
    let edits = change(&mut run, &[(MOVE, ParamValue::Float(0.1))]);
    archive.record(&edits, &occasion(5)).unwrap();
    archive.finish().unwrap();
    let whole = RunRecord::open(scratch.join("run"), &[key()]).unwrap();
    assert_eq!((whole.edits.len(), whole.artifacts.len()), (4, 2));

    let record = RunRecord::open(&at, &[key()]).unwrap();
    assert_eq!(record.checkpoint, note);
    assert_eq!((record.edits.len(), record.later_entries), (2, 0));
    assert_eq!(record.values, there);
    let state = record.artifacts.last().unwrap();
    assert_eq!(state.role, ArtifactRole::CheckpointState);
    assert_eq!(record.bytes(state).unwrap(), [1; 200]);
    assert_eq!(record.bytes(&record.artifacts[0]).unwrap(), [7; 5000]);
    let left: Vec<_> = fs::read_dir(&*scratch).unwrap().collect();
    assert_eq!(left.len(), 2, "{left:?}");

    // The next run has the same parameters, but for the secret, which nobody has.
    let restart = |job: &str| {
        let mut resolver = Resolver::new(record.profile);
        let old = record.assignments().unwrap();
        resolver
            .merge_assignments(ConfigLayer::UserGlobalToml, old)
            .unwrap();
        resolver
            .merge_toml(ConfigLayer::JobConfigFile, job, "next.toml")
            .unwrap();
        resolver.resolve().unwrap()
    };
    let next = restart("");
    let mut values = record.values.clone();
    values.remove(SECRET);
    assert_eq!(expected(&next), values);
    assert_eq!(next.fields[MOVE].origin, format!("run {RUN}:1"));
    let next = restart("[optimizer]\nmaxAtomMoveAngstrom = 0.07\n");
    for key in [MOVE, OFFSET] {
        assert_eq!(next.fields[key].value, ParamValue::Float(0.07), "{key}");
    }

    let inputs = RunInputs::new(NEXT_RUN).with_parent(&record);
    let dir = scratch.join("next");
    let archive = RunArchive::begin(&dir, &inputs, &next, signer(NEXT_RUN, 2)).unwrap();
    archive.finish().unwrap();
    let child = RunRecord::open(&dir, &[signer(NEXT_RUN, 2).verifier()]).unwrap();
    assert_eq!(child.parent, Some(note));
}

#[test]
fn no_byte_of_the_message_can_change() {
    let scratch = Scratch::new();
    small_run(&scratch).finish().unwrap();
    let path = scratch.join(MESSAGE);
    let intact = fs::read(&path).unwrap();
    RunRecord::open(&*scratch, &[key()]).unwrap();
    let stride = intact.len() / 151;
    for (count, at) in (0..intact.len()).step_by(stride).enumerate() {
        let mut changed = intact.clone();
        changed[at] ^= 1 << (count % 8);
        fs::write(&path, &changed).unwrap();
        let opened = RunRecord::open(&*scratch, &[key()]);
        assert!(opened.is_err(), "bit {} of byte {at}", count % 8);
    }
}

#[test]
fn a_message_that_says_something_else_than_its_log_is_refused() {
    let scratch = Scratch::new();
    small_run(&scratch).finish().unwrap();
    let path = scratch.join(MESSAGE);
    let intact = fs::read(&path).unwrap();
    type Change = fn(hydrated_run_archive::Builder<'_>);
    let changes: [(Change, &str); 8] = [
        (
            |mut to| to.set_created_at_iso8601("2026-12-22T00:00:00Z"),
            "entry 0 of its log is not what the message says",
        ),
        (
            |to| to.get_sbom().unwrap().set_mpi_library_version("5.0"),
            "entry 1 of its log is not what the message says",
        ),
        (
            |to| {
                let artifacts = to.get_sbom().unwrap().get_artifacts().unwrap();
                artifacts.get(0).set_logical_name("product.con");
            },
            "entry 2 of its log is not what the message says",
        ),
        (
            |to| to.get_edit_log().unwrap().get(0).set_reason("none"),
            "entry 5 of its log is not what the message says",
        ),
        (
            |to| {
                to.init_edit_log(0);
            },
            "its log has entries that the message does not have",
        ),
        (
            |to| {
                let mut end = to.get_final_checkpoint_note().unwrap();
                end.reborrow().get_head().unwrap().set_size(5);
            },
            "the head of a checkpoint is not the one that was signed",
        ),
        (
            |mut to| {
                let mut proof = to.reborrow().get_init_to_final_consistency().unwrap();
                proof.set_old_size(4);
            },
            "its log did not only grow since the run started",
        ),
        (
            |mut to| to.set_archive_version(2),
            "its layout has the version 2, and this program reads 1",
        ),
    ];
    for (change, why) in changes {
        rewrite(&scratch, change);
        assert_eq!(refusal(&scratch, &[key()]), format!("run archive: {why}"));
        fs::write(&path, &intact).unwrap();
    }
    // The message by itself cannot tell which entries are manifests, but the log can.
    rewrite(&scratch, |to| {
        let edit = to.get_edit_log().unwrap().get(0);
        let mut proof = edit.get_inclusion_proof().unwrap();
        let mut path = proof.reborrow().get_run_manifest_path().unwrap();
        path.set(0, &[0; 32]);
    });
    RunRecord::read(&fs::read(&path).unwrap(), &[key()]).unwrap();
    assert_eq!(
        refusal(&scratch, &[key()]),
        "run archive: the message says something else than the log"
    );
}

#[test]
fn no_file_of_the_archive_can_change() {
    let scratch = Scratch::new();
    small_run(&scratch).finish().unwrap();
    let pack = PackStore::open(scratch.join(PACK)).unwrap();
    let mut only_for_lookups = Vec::new();
    for path in pack.list("").unwrap() {
        let intact = pack.get(&path).unwrap().unwrap();
        let mut changed = intact.clone();
        *changed.last_mut().unwrap() ^= 1;
        pack.put(&path, &changed).unwrap();
        if RunRecord::open(&*scratch, &[key()]).is_ok() {
            only_for_lookups.push(path.clone());
        }
        pack.put(&path, &intact).unwrap();
    }
    // They make lookups fast. Nothing that the archive says depends on them.
    assert_eq!(
        only_for_lookups,
        [
            ".state/treeState",
            "runs/00000000000000000000-00000000000000000003",
            "runs/00000000000000000004-00000000000000000006",
            "runs/live",
        ]
    );
    let record = RunRecord::open(&*scratch, &[key()]).unwrap();

    let model = scratch.join(record.artifacts[1].file.as_ref().unwrap());
    fs::write(&model, [8; 5000]).unwrap();
    assert_eq!(
        refusal(&scratch, &[key()]),
        format!(
            "run archive: `{}` does not have the hash in its record",
            model.display()
        )
    );
    assert!(record.bytes(&record.artifacts[1]).is_err());
}

#[test]
fn an_archive_is_checked_with_the_keys_of_the_caller() {
    let scratch = Scratch::new();
    small_run(&scratch).finish().unwrap();
    let by_itself = RunRecord::open(&*scratch, &[]).unwrap();
    assert!(!by_itself.trusted);
    assert_eq!(by_itself.signers, [key()]);
    let other = signer(RUN, 2).verifier();
    assert!(refusal(&scratch, std::slice::from_ref(&other)).contains("signature"));
    assert!(RunRecord::open(&*scratch, &[other, key()]).unwrap().trusted);
}

#[test]
fn a_witness_can_sign_the_last_checkpoint_later() {
    let scratch = Scratch::new();
    let mut note = small_run(&scratch).finish().unwrap();
    let witness = |seed: u8| {
        let key = SigningKey::from_bytes(&[seed; 32]);
        Cosigner::new(&format!("witness-{seed}.example"), key).unwrap()
    };
    witness(3).cosign(&mut note, 1_771_800_000);
    let attach = |witnesses: &[u8]| {
        let lines: Vec<String> = witnesses
            .iter()
            .map(|seed| witness(*seed).verifier().to_text())
            .collect();
        rewrite(&scratch, |to| {
            let mut end = to.get_final_checkpoint_note().unwrap();
            end.set_note_text(note.to_text());
            end.set_witness_key_lines(lines.as_slice()).unwrap();
        });
    };
    attach(&[3]);
    let record = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!(record.checkpoint.signatures.len(), 2);
    assert_eq!(record.signers, [key()]);
    attach(&[3, 4]);
    assert_eq!(
        refusal(&scratch, &[key()]),
        "run archive: a checkpoint names a witness that did not sign it"
    );
}

#[test]
fn an_edit_that_does_not_follow_the_log_is_refused() {
    let scratch = Scratch::new();
    let mut run = resolution(JOB);
    let inputs = RunInputs::new(RUN);
    let mut archive = RunArchive::begin(&*scratch, &inputs, &run, signer(RUN, 1)).unwrap();
    let note = archive.note().clone();
    let forgotten = change(&mut run, &[(MOVE, ParamValue::Float(0.1))]);
    let edits = change(&mut run, &[(MOVE, ParamValue::Float(0.05))]);
    assert_eq!(
        archive
            .record(&edits, &occasion(2))
            .unwrap_err()
            .to_string(),
        format!("run archive: an edit changes `{MOVE}` from 0.1, and the log has 0.2 there")
    );
    assert_eq!(*archive.note(), note);
    archive.record(&forgotten, &occasion(1)).unwrap();
    archive.record(&edits, &occasion(2)).unwrap();
    archive.finish().unwrap();
    let record = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!(record.edits.len(), 4);
    assert_eq!(record.values, expected(&run));
}

#[test]
fn no_part_of_an_archive_has_a_secret() {
    let scratch = Scratch::new();
    let mut run = resolution(JOB);
    let inputs = RunInputs::new(RUN)
        .with_args(["engine", "--set", "ext.acme.apiKey=hunter2", "--verbose"])
        .with_environment([
            ("RGCONF_EXT_ACME_API_KEY", "hunter2"),
            ("RGCONF_OPTIMIZER_MAX_ATOM_MOVE_ANGSTROM", "0.2"),
            ("HOME", "/home/user"),
        ]);
    let mut archive = RunArchive::begin(&*scratch, &inputs, &run, signer(RUN, 1)).unwrap();
    let edits = change(&mut run, &[(SECRET, ParamValue::Text("hunter3".into()))]);
    archive.record(&edits, &occasion(3)).unwrap();
    archive.finish().unwrap();

    let record = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!(record.values, expected(&run));
    let restart = record.assignments().unwrap();
    assert!(restart.iter().all(|hit| hit.key != SECRET), "{restart:?}");

    let message = fs::read(scratch.join(MESSAGE)).unwrap();
    let pack = PackStore::open_read(scratch.join(PACK)).unwrap();
    let paths = pack.list("").unwrap();
    let mut parts: Vec<_> = paths
        .iter()
        .map(|path| (path.as_str(), pack.get(path).unwrap().unwrap()))
        .collect();
    parts.push((MESSAGE, message.clone()));
    for (path, bytes) in &parts {
        let found = bytes.windows(6).any(|window| window == b"hunter");
        assert!(!found, "{path}");
    }

    let message = read_message(message.as_slice(), ReaderOptions::new()).unwrap();
    let archive: hydrated_run_archive::Reader<'_> = message.get_root().unwrap();
    let args = archive.get_redacted_cli_argv().unwrap();
    let args: Vec<&str> = args
        .iter()
        .map(|arg| arg.unwrap().to_str().unwrap())
        .collect();
    assert_eq!(
        args,
        ["engine", "--set", "ext.acme.apiKey=redacted", "--verbose"]
    );
    let variables = archive.get_environment_vars().unwrap();
    let variables: Vec<_> = variables
        .iter()
        .map(|item| {
            let text =
                |text: capnp::Result<capnp::text::Reader<'_>>| text.unwrap().to_string().unwrap();
            let flags = (item.get_consumed_by_layer(), item.get_redacted());
            (text(item.get_name()), text(item.get_value()), flags)
        })
        .collect();
    assert_eq!(
        variables,
        [
            (
                "RGCONF_EXT_ACME_API_KEY".to_string(),
                "redacted".to_string(),
                (false, true)
            ),
            (
                "RGCONF_OPTIMIZER_MAX_ATOM_MOVE_ANGSTROM".to_string(),
                "0.2".to_string(),
                (true, false)
            ),
        ]
    );
}

#[test]
fn the_software_comes_from_a_cyclonedx_document() {
    const DOCUMENT: &str = r#"{
      "bomFormat": "CycloneDX",
      "specVersion": "1.6",
      "serialNumber": "urn:uuid:3e671687-395b-41f5-a30f-a58921a69b79",
      "metadata": {
        "timestamp": "2026-12-01T10:00:00Z",
        "component": {"type": "application", "name": "engine", "version": "2.1.0"}
      },
      "components": [
        {
          "type": "library", "name": "openblas", "version": "0.3.33",
          "purl": "pkg:conda/openblas@0.3.33", "bom-ref": "blas",
          "hashes": [{"alg": "SHA-512", "content": "00ff"}],
          "externalReferences": [
            {"type": "website", "url": "https://www.openblas.net"},
            {"type": "vcs", "url": "https://github.com/OpenMathLib/OpenBLAS"}
          ]
        },
        {
          "type": "library", "name": "capnp", "version": "0.20.6",
          "purl": "pkg:cargo/capnp@0.20.6",
          "pedigree": {"commits": [{"uid": "c0ffee"}]}
        }
      ]
    }"#;
    let bytes = cyclonedx_manifest(DOCUMENT).unwrap();
    let message = read_message(bytes.as_slice(), ReaderOptions::new()).unwrap();
    let manifest: sbom_manifest::Reader<'_> = message.get_root().unwrap();
    let text = |text: capnp::Result<capnp::text::Reader<'_>>| text.unwrap().to_string().unwrap();
    assert_eq!(text(manifest.get_cyclonedx_spec_version()), "1.6");
    assert_eq!(
        text(manifest.get_timestamp_iso8601()),
        "2026-12-01T10:00:00Z"
    );
    assert_eq!(text(manifest.get_cyclonedx_json()), DOCUMENT);
    let components: Vec<_> = manifest
        .get_components()
        .unwrap()
        .iter()
        .map(|item| {
            (
                text(item.get_name()),
                text(item.get_version()),
                item.get_ecosystem().unwrap(),
                text(item.get_vcs_url()),
                text(item.get_git_commit_sha()),
                item.get_hashes().unwrap().len(),
            )
        })
        .collect();
    let none = String::new;
    assert_eq!(
        components,
        [
            (
                "engine".to_string(),
                "2.1.0".to_string(),
                PackageEcosystem::GenericNative,
                none(),
                none(),
                0
            ),
            (
                "openblas".to_string(),
                "0.3.33".to_string(),
                PackageEcosystem::CondaPixi,
                "https://github.com/OpenMathLib/OpenBLAS".to_string(),
                none(),
                1
            ),
            (
                "capnp".to_string(),
                "0.20.6".to_string(),
                PackageEcosystem::Cargo,
                none(),
                "c0ffee".to_string(),
                0
            ),
        ]
    );

    let scratch = Scratch::new();
    let inputs = RunInputs::new(RUN).with_sbom(bytes);
    let archive = RunArchive::begin(&*scratch, &inputs, &resolution(""), signer(RUN, 1)).unwrap();
    archive.finish().unwrap();
    RunRecord::open(&*scratch, &[key()]).unwrap();
}

#[test]
fn the_software_can_name_bytes_only_when_the_archive_gets_them() {
    let scratch = Scratch::new();
    let diff = b"--- a/engine.f90\n+++ b/engine.f90\n";
    let hex = rfc9162::hex(&identity(diff));
    let mut message = Builder::new_default();
    let manifest: sbom_manifest::Builder<'_> = message.init_root();
    let mut component = manifest.init_components(1).get(0);
    component.set_name("engine");
    component.set_git_tree_dirty(true);
    component.set_git_diff_blob_hex(&hex);
    let inputs = RunInputs::new(RUN).with_sbom(write_message_to_words(&message));
    let run = resolution("");
    let begin = |inputs: &RunInputs| RunArchive::begin(&*scratch, inputs, &run, signer(RUN, 1));
    let refused = begin(&inputs).map(|_| ()).unwrap_err().to_string();
    assert_eq!(
        refused,
        format!("run archive: the software manifest names the bytes `{hex}`, which nobody gave")
    );
    assert_eq!(files_below(&scratch), Vec::<PathBuf>::new());
    begin(&inputs.with_blob(diff.to_vec()))
        .unwrap()
        .finish()
        .unwrap();
    let record = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!(record.blob(&hex).unwrap(), diff);
}

#[test]
fn a_run_that_cannot_begin_leaves_no_file() {
    let scratch = Scratch::new();
    let run = resolution("");
    let begin = |inputs: &RunInputs, signer: Signer| {
        let begun = RunArchive::begin(&*scratch, inputs, &run, signer);
        begun.map(|_| ()).map_err(|err| err.to_string())
    };
    let refused = begin(&RunInputs::new(RUN), signer(NEXT_RUN, 1)).unwrap_err();
    assert_eq!(
        refused,
        format!(
            "run archive: the key has the name `rgconf.omnipotent.rpc/run/{NEXT_RUN}`, and the \
             log of the run is `rgconf.omnipotent.rpc/run/{RUN}`"
        )
    );
    // The second artifact is missing, and the first is a file of the archive by then.
    let model = scratch.join("model.pt");
    let inputs = RunInputs::new(RUN)
        .with_sbom(threshold(100))
        .with_artifacts(vec![
            Artifact::bytes(ArtifactRole::ReactantStructure, "band.con", vec![1; 5000]),
            Artifact::file(ArtifactRole::PotentialModel, "model.pt", &model),
        ]);
    let refused = begin(&inputs, signer(RUN, 1)).unwrap_err();
    let expected = format!("run archive: {}: ", model.display());
    assert!(refused.starts_with(&expected), "{refused}");
    assert_eq!(files_below(&scratch), Vec::<PathBuf>::new());

    fs::write(&model, [7; 50]).unwrap();
    begin(&inputs, signer(RUN, 1)).unwrap();
    let taken = format!(
        "run archive: `{}` has an archive already",
        scratch.display()
    );
    assert_eq!(begin(&inputs, signer(RUN, 1)).unwrap_err(), taken);
    // The files of an archive are enough of it.
    fs::remove_dir_all(scratch.join("repro")).unwrap();
    assert_eq!(begin(&inputs, signer(RUN, 1)).unwrap_err(), taken);
    assert_eq!(files_below(&scratch.join("artifacts")).len(), 1);
}

#[test]
fn a_foreign_entry_in_the_log_is_seen() {
    let scratch = Scratch::new();
    let note = small_run(&scratch).finish().unwrap();
    let mut log = ProvenanceLog::on(PackStore::open(scratch.join(PACK)).unwrap()).unwrap();
    log.append_record("config", "runtime.job", b"minimization")
        .unwrap();
    log.checkpoint(&signer(RUN, 1)).unwrap();
    drop(log);
    let record = RunRecord::open(&*scratch, &[key()]).unwrap();
    assert_eq!((record.checkpoint, record.later_entries), (note, 2));
    assert_eq!(
        hydrate(&scratch).unwrap_err().to_string(),
        "run archive: entry 8 of the log is not a record of a run"
    );
}

#[test]
fn an_older_log_under_a_newer_message_is_refused() {
    let scratch = Scratch::new();
    let archive = small_run(&scratch.join("run"));
    let old = fs::read(scratch.join("run").join(PACK)).unwrap();
    let mut archive = archive;
    let mut run = resolution(JOB);
    change(&mut run, &[(MOVE, ParamValue::Float(0.05))]);
    let edits = change(&mut run, &[(MOVE, ParamValue::Float(0.1))]);
    archive.record(&edits, &occasion(4)).unwrap();
    archive.finish().unwrap();
    RunRecord::open(scratch.join("run"), &[key()]).unwrap();
    fs::write(scratch.join("run").join(PACK), old).unwrap();
    refusal(&scratch.join("run"), &[key()]);
}

/// `capnp convert` is the reference implementation of the canonical form.
#[test]
fn the_message_has_the_canonical_form_of_the_reference_tool() {
    use std::process::{Command, Stdio};
    let scratch = Scratch::new();
    small_run(&scratch).finish().unwrap();
    let path = scratch.join(MESSAGE);
    let tool = std::env::var_os("CAPNP").unwrap_or_else(|| "capnp".into());
    let output = Command::new(tool)
        .args(["convert", "binary:canonical"])
        // capnp warns on stderr when PWD names another directory than its own.
        .env_remove("PWD")
        .stdin(Stdio::from(fs::File::open(&path).unwrap()))
        .output()
        .unwrap();
    let messages = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success() && messages.is_empty(), "{messages}");
    // The message has one segment, so its table is one word.
    assert_eq!(output.stdout, fs::read(&path).unwrap()[8..]);
}
