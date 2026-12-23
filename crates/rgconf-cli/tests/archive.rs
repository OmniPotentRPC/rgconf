// Copyright 2023--present rgconf developers

//! `rgconf archive` on the archive of a run that stopped.

#![cfg(feature = "archive")]

mod program;
#[path = "../../rgconf-core/tests/scratch/mod.rs"]
mod scratch;

use program::{log, refused, rgconf, run, said, signer, MOVE, OFFSET, RUN};
use rgconf::archive::{
    Artifact, ArtifactRole, Note, Occasion, Position, RunArchive, RunInputs, RunRecord,
};
use rgconf::input::assign_key;
use rgconf::{apply_change, EditOrigin, ParamValue, Profile, Resolver};
use scratch::Scratch;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

const NEXT_RUN: &str = "5d2f8f36-8f0e-4c55-8a53-9a7b7f5f8e02";

/// Its SHA-256 is from `sha256sum`.
const ATOMS: &str = "1\n\nAr 0 0 0\n";
const ATOMS_SHA256: &str = "740368a4654e83dbf63ccdfabcd9fc018f15f25568694c82bcebac3660e1ac03";

/// Leaves the archive of a run that ended behind a change without completing it. The
/// result is the checkpoint from its start.
fn stopped_run(dir: &Path) -> Note {
    let mut parameters = Resolver::new(Profile::RgconfCanonical).resolve().unwrap();
    let atoms = Artifact::bytes(ArtifactRole::ReactantStructure, "start.xyz", ATOMS.into());
    let inputs = RunInputs::new(RUN)
        .with_created_at(UNIX_EPOCH + Duration::from_secs(1_709_251_199))
        .with_artifacts(vec![atoms]);
    let mut archive = RunArchive::begin(dir, &inputs, &parameters, signer(RUN, 1)).unwrap();
    let begun = archive.note().clone();
    let hit = assign_key(MOVE, ParamValue::Float(0.1), "hook", 1).unwrap();
    let edits = apply_change(&mut parameters, &[hit], EditOrigin::BetweenStepHook).unwrap();
    let at = Position {
        outer_iteration: 4,
        inner_step: 0,
        force_evaluations: 5,
    };
    let why = Occasion::new(at, "controller", "they jump\ntoo far");
    archive.record(&edits, &why).unwrap();
    begun
}

#[test]
fn the_archive_of_a_run_that_stopped_is_completed_and_shown() {
    let dir = Scratch::new();
    let begun = stopped_run(&dir.join("run"));
    let key = signer(RUN, 1).verifier().to_text();
    let start = format!(
        "run {RUN}\nstarted 2024-02-29T23:59:59Z\nprofile rgconfCanonical\n\
         artifact reactantStructure start.xyz, 12 bytes, sha256 {ATOMS_SHA256}\n"
    );
    let verify = ["archive", "verify", "run"];
    let mut before = said(format!("{start}{}key {key}\n", log(&begun)));
    before.err = "rgconf: the log has 3 more entries; `rgconf archive hydrate run` takes them \
                  into the archive\n"
        .into();
    assert_eq!(run(rgconf(&dir).args(verify).args(["--key", &key])), before);

    let hydrated = run(rgconf(&dir).args(["archive", "hydrate", "run"]));
    let record = RunRecord::open(dir.join("run"), &[]).unwrap();
    assert_eq!(hydrated, said(log(&record.checkpoint)));

    let changed = "edit step 4.0 after 5 force evaluations: ";
    let mut after = said(format!(
        "{start}{changed}{MOVE} from 0.2 to 0.1 (betweenStepHook, controller: they jump\\ntoo \
         far)\n{changed}{OFFSET} from 0.2 to 0.1 (derived:{MOVE})\n{}key {key}\n",
        log(&record.checkpoint)
    ));
    assert_eq!(run(rgconf(&dir).args(verify).args(["--key", &key])), after);
    after.err = "rgconf: the key comes from the archive itself; `--key LINE` with the key that \
                 the run has shown says who wrote it\n"
        .into();
    assert_eq!(run(rgconf(&dir).args(verify)), after);

    let other = signer(RUN, 2).verifier().to_text();
    assert_eq!(
        run(rgconf(&dir).args(verify).args(["--key", &other])),
        refused("rfc9162 log: tiles: signature: no trusted key signed the note")
    );
}

#[test]
fn a_run_names_the_log_that_it_continues() {
    let dir = Scratch::new();
    stopped_run(&dir.join("run"));
    let parent = RunRecord::open(dir.join("run"), &[]).unwrap();
    let parameters = Resolver::new(Profile::RgconfCanonical).resolve().unwrap();
    let inputs = RunInputs::new(NEXT_RUN).with_parent(&parent);
    let signer = signer(NEXT_RUN, 1);
    let next = RunArchive::begin(dir.join("next"), &inputs, &parameters, signer);
    next.unwrap().finish().unwrap();
    let shown = run(rgconf(&dir).args(["archive", "verify", "next"]));
    let continues = format!("\ncontinues {}", log(&parent.checkpoint));
    assert!(shown.out.contains(&continues), "{shown:?}");
}

#[test]
fn a_command_that_makes_no_sense_is_refused() {
    let dir = Scratch::new();
    let key = signer(RUN, 1).verifier().to_text();
    let usage = "usage: rgconf archive <verify DIR [--key LINE]... | hydrate DIR>";
    for (args, why) in [
        (&[][..], usage),
        (&["verify"], usage),
        (&["verify", "run", "saved"], usage),
        (&["hydrate", "run", "--key", &key], usage),
        (&["verify", "run", "--key"], "--key needs a value"),
        (&["verify", "run", "--keys"], "unknown argument `--keys`"),
    ] {
        let said = run(rgconf(&dir).arg("archive").args(args));
        assert_eq!(said, refused(why), "{args:?}");
    }
    let said = run(rgconf(&dir).args(["archive", "verify", "run", "--key", "me"]));
    assert_eq!((said.code, said.out.as_str()), (Some(1), ""));
    assert!(said.err.starts_with("rgconf: --key me: "), "{}", said.err);
}
