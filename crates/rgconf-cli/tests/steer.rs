// Copyright 2023--present rgconf developers

//! `rgconf steer` at a run that computes nothing.

#![cfg(all(feature = "steer", unix))]

mod program;
#[path = "../../rgconf-core/tests/scratch/mod.rs"]
mod scratch;

use program::{log, refused, rgconf, run, said, signer, Said, MOVE, OFFSET, RUN};
use rgconf::archive::{Note, Position, RunInputs, RunRecord};
use rgconf::steer::{Host, Steering};
use rgconf::{ConfigLayer, Edit, EditAction, Error, Profile, Resolution, Resolver};
use scratch::Scratch;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;
use std::time::Duration;

/// An optional parameter without a default.
const ACCEPT: &str = "uncertainty.acceptTauRelative";

const START: &str = "step 0.0 after 0 force evaluations";

/// A program that only counts its steps.
#[derive(Default)]
struct Idle(u64);

impl Host for Idle {
    fn position(&self) -> Position {
        Position {
            outer_iteration: self.0,
            ..Position::default()
        }
    }

    fn can_change(&self, _: &str) -> bool {
        true
    }

    fn apply(&mut self, _: &[Edit], _: &Resolution) -> Result<Vec<EditAction>, Error> {
        Ok(Vec::new())
    }
}

/// Runs in `dir` until nobody holds the other end of `goes_on` any more. It is paused
/// before its first step, and tells `begun` the start of its log then.
fn idle(dir: &Path, begun: &mpsc::Sender<Note>, goes_on: &Receiver<()>) {
    let socket = dir.join("run.sock");
    let job = format!("[serve]\ncontrolUnixSocket = \"{}\"\n", socket.display());
    fs::write(dir.join("job.toml"), &job).unwrap();
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    let layer = ConfigLayer::JobConfigFile;
    resolver.merge_toml(layer, &job, "job.toml").unwrap();
    let parameters = resolver.resolve().unwrap();
    let inputs = RunInputs::new(RUN);
    let steering = Steering::begin(dir.join("run"), &inputs, parameters, signer(RUN, 1)).unwrap();
    let mut steering = steering.with_longest_pause(Duration::from_secs(60));
    let mut host = Idle::default();
    steering.serve(&host).unwrap();
    steering.pause().unwrap();
    begun.send(steering.archive().note().clone()).unwrap();
    loop {
        steering.boundary(&mut host).unwrap();
        if goes_on.try_recv() == Err(TryRecvError::Disconnected) {
            break;
        }
        host.0 += 1;
        thread::sleep(Duration::from_millis(1));
    }
    steering.finish().unwrap();
}

/// Calls `user` with the start of the log of a run in `dir`.
fn beside_a_run(dir: &Path, user: impl FnOnce(&Note)) {
    let (running, goes_on) = mpsc::channel();
    let (begun, begins) = mpsc::channel();
    thread::scope(|scope| {
        // The run ends when this goes, also when an assertion of the user fails.
        let running = running;
        scope.spawn(move || idle(dir, &begun, &goes_on));
        user(&begins.recv().unwrap());
        drop(running);
        steer(dir, &["resume"]);
    });
}

/// What the user says to the run in `dir`, and hears from it.
fn steer(dir: &Path, args: &[&str]) -> Said {
    let mut command = rgconf(dir);
    command.args(["steer", "run.sock"]).args(args);
    run(command.args(["--key", &signer(RUN, 1).verifier().to_text()]))
}

#[test]
fn a_snapshot_shows_where_a_run_is_and_what_is_not_the_default() {
    let dir = Scratch::new();
    beside_a_run(&dir, |begun| {
        let shown = steer(&dir, &["snapshot"]);
        assert_eq!((shown.code, shown.err.as_str()), (Some(0), ""));
        let key = signer(RUN, 1).verifier().to_text();
        let start = format!("paused at {START}\n{}key {key}\n", log(begun));
        let values = shown.out.strip_prefix(&start);
        let values = values.unwrap_or_else(|| panic!("{}", shown.out));

        let socket = format!("serve.controlUnixSocket={}", dir.join("run.sock").display());
        assert!(values.lines().any(|value| value == socket), "{values}");
        // `resolve` leaves out what is at its default too.
        let resolved = run(rgconf(&dir).args(["resolve", "--toml", "job.toml"]));
        for value in values.lines() {
            let value = format!("{value} ");
            let known = resolved.out.lines().any(|line| line.starts_with(&value));
            assert!(known, "`{value}` is not in {}", resolved.out);
        }
    });
}

#[test]
fn a_run_is_steered_from_its_directory() {
    let dir = Scratch::new();
    let [set, wrong] = [format!("{ACCEPT}=0.5"), format!("{MOVE}=-1")];
    beside_a_run(&dir, |_| {
        let shorter = format!("{MOVE}=0.1");
        assert_eq!(
            steer(&dir, &["set", &shorter, "--reason", "they jump\ntoo far"]),
            said(format!(
                "{START}: {MOVE} from 0.2 to 0.1 (userRpcControl, operator: they jump\\ntoo far)\n\
                 {START}: {OFFSET} from 0.2 to 0.1 (derived:{MOVE})\n"
            ))
        );
        assert_eq!(
            steer(&dir, &["snapshot", OFFSET, ACCEPT]),
            said(format!("{OFFSET}=0.1\n{ACCEPT}=unset\n"))
        );
        assert_eq!(
            steer(&dir, &["set", &set, &wrong]),
            refused(&format!(
                "CLI:2:1: {MOVE}: value -1 is not above the exclusive minimum 0"
            ))
        );
        assert_eq!(
            steer(&dir, &["set", &set]),
            said(format!(
                "{START}: {ACCEPT} from unset to 0.5 (userRpcControl, operator)\n"
            ))
        );
        let shown = steer(&dir, &["snapshot"]).out;
        for value in [&shorter, &format!("{OFFSET}=0.1"), &set] {
            assert!(shown.lines().any(|line| line == value), "{shown}");
        }
        let unset = steer(&dir, &["unset", ACCEPT]).out;
        let expected = format!("{START}: {ACCEPT} from 0.5 to unset (");
        assert!(unset.starts_with(&expected), "{unset}");

        let saved = steer(&dir, &["checkpoint", "saved"]);
        let record = RunRecord::open(dir.join("saved"), &[]).unwrap();
        assert_eq!(saved, said(log(&record.checkpoint)));
        assert_eq!(record.edits.len(), 4);
        let again = steer(&dir, &["checkpoint", "saved"]);
        // The command goes from its working directory, in whose path the system leaves no
        // link. The temporary directory of macOS is behind one.
        let there = dir.join("saved").canonicalize().unwrap();
        let why = format!("run archive: `{}` exists already", there.display());
        assert_eq!(again, refused(&why));
    });
    let record = RunRecord::open(dir.join("run"), &[]).unwrap();
    assert_eq!(record.edits.len(), 4);
    assert_eq!(
        steer(&dir, &["snapshot"]),
        refused("steering: no run listens at `run.sock`")
    );
}

#[test]
fn a_run_goes_on_and_is_paused_again() {
    let dir = Scratch::new();
    beside_a_run(&dir, |_| {
        assert_eq!(steer(&dir, &["resume"]), said("the run goes on\n"));
        assert_eq!(steer(&dir, &["resume"]), said("the run was not paused\n"));
        let paused = steer(&dir, &["pause"]).out;
        let step = paused.strip_prefix("paused at step ");
        let step = step.and_then(|rest| rest.strip_suffix(".0 after 0 force evaluations\n"));
        let step: u64 = step.expect(&paused).parse().unwrap();
        assert!(step > 0);

        // The step of this patch does not come while the run is paused.
        let (set, late) = (format!("{ACCEPT}=0.5"), (step + 1).to_string());
        assert_eq!(
            steer(&dir, &["set", &set, "--at", &late, "--wait", "0.05"]),
            refused(
                "steering: no answer within 50ms; the run will not do it any more, unless it has \
                 begun"
            )
        );
    });
    let record = RunRecord::open(dir.join("run"), &[]).unwrap();
    assert_eq!(record.edits, []);
}

#[test]
fn a_change_names_its_user_also_without_the_environment() {
    let dir = Scratch::new();
    beside_a_run(&dir, |_| {
        let user = fs::metadata(dir.join("run.sock")).unwrap().uid();
        for (name, actor) in [("cron", "cron"), ("", &format!("user {user}"))] {
            let mut set = rgconf(&dir);
            set.args(["steer", "run.sock", "set", &format!("{ACCEPT}=0.5")]);
            let shown = run(set.env("USER", "").env("LOGNAME", name)).out;
            let expected = format!(" (userRpcControl, {actor})\n");
            assert!(shown.ends_with(&expected), "{shown}");
        }
    });
}

#[test]
fn a_command_that_makes_no_sense_is_refused() {
    let dir = Scratch::new();
    let usage = "usage: rgconf steer SOCKET <snapshot [KEY]... | set KEY=VALUE... | \
                 unset KEY... | pause | resume | checkpoint DIR> [--reason TEXT] \
                 [--at ITERATION] [--wait SECONDS] [--key LINE]...";
    let no_run = "steering: no run listens at `run.sock`";
    let no_pair = "CLI:1:1: set: expected key=value";
    let no_change = "--reason and --at belong to `set` and `unset`";
    for (args, why) in [
        (&[][..], usage),
        (&["run.sock"], usage),
        (&["run.sock", "set"], usage),
        (&["run.sock", "unset"], usage),
        (&["run.sock", "pause", "now"], usage),
        (&["run.sock", "checkpoint"], usage),
        (&["run.sock", "stop"], usage),
        (&["run.sock", "set", MOVE], no_pair),
        (&["run.sock", "pause", "--reason", "lunch"], no_change),
        (&["run.sock", "pause", "--at", "7"], no_change),
        (
            &["run.sock", "unset", MOVE, "--at", "soon"],
            "--at soon: not a number",
        ),
        (
            &["run.sock", "pause", "--wait", "-1"],
            "--wait -1: not a time",
        ),
        (
            &["run.sock", "pause", "--force"],
            "unknown argument `--force`",
        ),
        (&["run.sock", "pause"], no_run),
    ] {
        let said = run(rgconf(&dir).arg("steer").args(args));
        assert_eq!(said, refused(why), "{args:?}");
    }
}
