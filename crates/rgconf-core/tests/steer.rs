// Copyright 2023--present rgconf developers

//! A program that computes, and those who steer it: in threads, and as processes.

#![cfg(all(feature = "steer", unix))]

#[path = "../examples/steered_minimization/host.rs"]
mod host;
mod scratch;

use capnp::message::ReaderOptions;
use capnp_rpc::rpc_twoparty_capnp::Side;
use capnp_rpc::{twoparty, RpcSystem};
use ed25519_dalek::SigningKey;
use futures::{AsyncReadExt, FutureExt, TryStreamExt};
use host::{Minimization, MAX_MOVE, TOLERANCE};
use rgconf::archive::{
    hydrate, run_origin, ArtifactRole, Position, RecordedEdit, RunInputs, RunRecord, Signer,
    Verifier,
};
use rgconf::input::assign_key;
use rgconf::provenance_capnp::runtime_control;
use rgconf::provenance_capnp::EditOrigin as RecordedOrigin;
use rgconf::steer::{Client, Host, Outcome, Snapshot, Steering};
use rgconf::wire::patch_message;
use rgconf::{
    ConfigLayer, Edit, EditAction, EditOrigin, Error, ParamValue, Profile, Resolution, Resolver,
};
use scratch::Scratch;
use std::future::{ready, Future};
use std::io::{self, BufRead, BufReader, Lines};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use tokio::net::UnixStream;
use tokio::sync::oneshot;
use tokio::task::{self, LocalSet};
use tokio::time::sleep;
use tokio_util::compat::TokioAsyncReadCompatExt;

const RUN: &str = "0b7c1f7e-2f0a-4a52-9f53-6f2c5a1f0c11";

/// Follows from the longest move as long as nothing sets it.
const OFFSET: &str = "processSearch.minimizationOffsetAngstrom";

/// How long a test waits for something that has to happen.
const PATIENCE: Duration = Duration::from_secs(60);

/// The error of a move that is read off two positions, in Å. A coordinate is below 2 Å
/// and has an error of 1.1e-16 at most.
const ROUNDING: f64 = 1e-15;

/// The energy of 13 relaxed atoms, in eV: D. J. Wales and J. P. K. Doye,
/// J. Phys. Chem. A 101, 5111 (1997), doi:10.1021/jp970984n.
const MINIMUM: f64 = -44.326801;

/// How far above the minimum a run may end that has no force above 0.01 eV/Å. That is
/// 13 · 0.01² / 2k, with 42.65 eV/Å² for the softest mode k, and the last digit of the
/// minimum.
const RELAXED: f64 = 1.6e-5;

/// No atoms get as relaxed as this, because the forces have rounding errors.
const ENDLESS: &str = "[optimizer.convergence]\nforceToleranceEvPerAngstrom = 1e-30\n";

fn signer() -> Signer {
    let key = SigningKey::from_bytes(&[1; 32]);
    Signer::new(&run_origin(RUN).unwrap(), key).unwrap()
}

fn key() -> Verifier {
    signer().verifier()
}

fn resolution(job: &str) -> Result<Resolution, Error> {
    let mut resolver = Resolver::new(Profile::RgconfCanonical);
    resolver.merge_toml(ConfigLayer::JobConfigFile, job, "job.toml")?;
    resolver.resolve()
}

/// A patch whose assignments are the lines of `job.toml`.
fn patch(changes: &[(&str, ParamValue)]) -> Vec<u8> {
    let changes = changes.iter();
    let changes: Vec<_> = changes
        .map(|(key, value)| (key.to_string(), value.clone()))
        .collect();
    patch_message("job.toml", &changes).unwrap()
}

fn number(key: &'static str, value: f64) -> Vec<u8> {
    patch(&[(key, ParamValue::Float(value))])
}

fn applied(outcome: Outcome) -> Vec<RecordedEdit> {
    match outcome {
        Outcome::Applied(edits) => edits,
        Outcome::Refused(why) => panic!("{why}"),
    }
}

fn at_step(number: u64) -> Position {
    Position {
        outer_iteration: number,
        inner_step: 0,
        force_evaluations: number + 1,
    }
}

/// A program with its archive and its socket in a directory of its own.
struct Program {
    dir: Scratch,
    job: String,
}

impl Program {
    fn new(job: &str) -> Self {
        let dir = Scratch::new();
        let socket = dir.join("run.sock");
        let job = format!(
            "{job}\n[serve]\ncontrolUnixSocket = \"{}\"\n",
            socket.display()
        );
        Self { dir, job }
    }

    fn socket(&self) -> PathBuf {
        self.dir.join("run.sock")
    }

    fn archive(&self) -> PathBuf {
        self.dir.join("run")
    }

    fn client(&self) -> Client {
        let client = Client::connect(&self.socket(), &[key()]).unwrap();
        client.with_longest_wait(PATIENCE)
    }

    /// What the archive says after the run.
    fn record(&self) -> RunRecord {
        let record = RunRecord::open(self.archive(), &[key()]).unwrap();
        assert_eq!(record.later_entries, 0);
        record
    }

    /// Runs the program in a thread of its own, and `user` in this one as soon as the
    /// program can be steered.
    fn steered<T: Send>(
        &self,
        program: impl FnOnce(Steering, Minimization) -> T + Send,
        user: impl FnOnce(&mut Client),
    ) -> T {
        let (ready, listens) = mpsc::channel();
        thread::scope(|scope| {
            let running = scope.spawn(move || {
                let run = resolution(&self.job).unwrap();
                let host = Minimization::start(&run).unwrap();
                let inputs = RunInputs::new(RUN);
                let steering = Steering::begin(self.archive(), &inputs, run, signer()).unwrap();
                let mut steering = steering.with_longest_pause(PATIENCE);
                steering.serve(&host).unwrap();
                ready.send(()).unwrap();
                program(steering, host)
            });
            if listens.recv().is_ok() {
                user(&mut self.client());
            }
            running.join().unwrap()
        })
    }
}

/// What a run did.
struct Report {
    /// The longest way of an atom in each step.
    moves: Vec<f64>,
    energy: f64,
    atoms: String,
}

/// Steps until the atoms are relaxed. `before` is called in front of each boundary.
fn minimize(
    mut steering: Steering,
    mut host: Minimization,
    mut before: impl FnMut(&mut Steering, &mut Minimization),
) -> Report {
    let begun = Instant::now();
    let mut moves = Vec::new();
    loop {
        assert!(begun.elapsed() < 2 * PATIENCE, "the run does not end");
        before(&mut steering, &mut host);
        let arrived = Instant::now();
        steering.boundary(&mut host).unwrap();
        assert!(arrived.elapsed() < PATIENCE, "nobody has resumed the run");
        if host.is_relaxed() {
            break;
        }
        let from = coordinates(&host);
        host.step();
        moves.push(longest_way(&from, &coordinates(&host)));
    }
    steering.finish().unwrap();
    Report {
        moves,
        energy: host.energy(),
        atoms: host.text(),
    }
}

/// A `before` that stops the run at a step.
fn pause_at(step: u64) -> impl FnMut(&mut Steering, &mut Minimization) {
    move |steering, host| {
        if host.position() == at_step(step) {
            steering.pause().unwrap();
        }
    }
}

fn undisturbed(_: &mut Steering, _: &mut Minimization) {}

/// A `before` that says when the run is behind a step, and holds it there until `go_on`.
fn hold_behind(
    step: u64,
    arrived: mpsc::Sender<()>,
    go_on: mpsc::Receiver<()>,
) -> impl FnMut(&mut Steering, &mut Minimization) {
    move |_, host| {
        if host.position() == at_step(step) {
            arrived.send(()).unwrap();
            go_on.recv().unwrap();
        }
    }
}

fn coordinates(host: &Minimization) -> Vec<f64> {
    let text = host.text();
    let atoms = text.lines().skip(2);
    let numbers = atoms.flat_map(|line| line.split(' ').skip(1));
    numbers.map(|number| number.parse().unwrap()).collect()
}

fn longest_way(from: &[f64], to: &[f64]) -> f64 {
    let ways: Vec<f64> = from.iter().zip(to).map(|(from, to)| to - from).collect();
    let lengths = ways
        .chunks(3)
        .map(|way| way.iter().map(|x| x * x).sum::<f64>().sqrt());
    lengths.fold(0.0, f64::max)
}

/// Waits until the run has stopped by itself.
fn stopped(client: &mut Client) -> Snapshot {
    let begun = Instant::now();
    loop {
        let now = client.snapshot().unwrap();
        if now.paused {
            return now;
        }
        assert!(begun.elapsed() < PATIENCE, "the run does not stop");
        thread::sleep(Duration::from_millis(1));
    }
}

/// Calls `RuntimeControl` itself, as a program with a runtime of its own does.
fn directly<F: Future>(calls: F) -> F::Output {
    let mut runtime = tokio::runtime::Builder::new_current_thread();
    let runtime = runtime.enable_all().build().unwrap();
    LocalSet::new().block_on(&runtime, async {
        let calls = tokio::time::timeout(PATIENCE, calls);
        calls.await.unwrap()
    })
}

async fn connect(program: &Program) -> runtime_control::Client {
    connect_and_read(program, ready(())).await
}

/// A connection where nothing is read before `later` is over.
async fn connect_and_read(
    program: &Program,
    later: impl Future<Output = ()> + 'static,
) -> runtime_control::Client {
    let stream = UnixStream::connect(program.socket()).await.unwrap();
    let (from, to) = stream.compat().split();
    let nothing = later.map(|()| Ok::<&[u8], io::Error>(&[]));
    let from = Box::pin(nothing.into_stream())
        .into_async_read()
        .chain(from);
    let network = twoparty::VatNetwork::new(from, to, Side::Client, ReaderOptions::new());
    let mut system = RpcSystem::new(Box::new(network), None);
    let control = system.bootstrap(Side::Server);
    task::spawn_local(system);
    control
}

#[test]
fn a_change_in_the_middle_of_a_run_takes_effect() {
    let program = Program::new("[optimizer]\nmaxAtomMoveAngstrom = 0.02\n");
    let mut told = Vec::new();
    let report = program.steered(
        |steering, host| minimize(steering, host, pause_at(3)),
        |client| {
            let before = stopped(client);
            assert_eq!(before.position, at_step(3));
            assert_eq!(before.values[MAX_MOVE], ParamValue::Float(0.02));

            let shorter = number(MAX_MOVE, 0.005);
            let outcome = client.apply(&shorter, "operator", "they jump too far", 0);
            told = applied(outcome.unwrap());
            let after = client.snapshot().unwrap();
            assert!(after.paused);
            assert_eq!(after.position, at_step(3));
            assert_eq!(after.values[MAX_MOVE], ParamValue::Float(0.005));
            assert_eq!(after.values[OFFSET], ParamValue::Float(0.005));
            assert_ne!(after.checkpoint, before.checkpoint);
            assert!(client.resume().unwrap());
        },
    );

    // The force on an atom is so large that the longest move limits the first steps.
    let (before, after) = report.moves.split_at(3);
    for way in before {
        assert!((way - 0.02).abs() < ROUNDING, "{way}");
    }
    assert!((after[0] - 0.005).abs() < ROUNDING, "{}", after[0]);
    let longest = after.iter().copied().fold(0.0, f64::max);
    assert!(longest < 0.005 + ROUNDING, "{longest}");
    let above = report.energy - MINIMUM;
    assert!((-5e-7..RELAXED).contains(&above), "{}", report.energy);

    // The log has what the user was told.
    let record = program.record();
    assert_eq!(record.edits, told);
    assert_eq!(record.values[MAX_MOVE], ParamValue::Float(0.005));
    let [assigned, derived] = &record.edits[..] else {
        panic!("{:?}", record.edits);
    };
    assert_eq!(assigned.key, MAX_MOVE);
    assert_eq!(assigned.position, at_step(3));
    assert_eq!(assigned.previous, ParamValue::Float(0.02));
    assert_eq!(assigned.next, ParamValue::Float(0.005));
    assert_eq!(assigned.origin, RecordedOrigin::UserRpcControl);
    assert_eq!(assigned.actor, "operator");
    assert_eq!(assigned.reason, "they jump too far");
    assert_eq!(derived.key, OFFSET);
    assert!(derived.derived_from.is_some());

    // The state in the log is the one of the step that the change was made at.
    let mut same = Minimization::start(&resolution(&program.job).unwrap()).unwrap();
    (0..3).for_each(|_| same.step());
    let state = record.blob(assigned.state.as_deref().unwrap()).unwrap();
    assert_eq!(String::from_utf8(state).unwrap(), same.text());
}

#[test]
fn a_run_does_not_have_to_stop_for_a_change() {
    let program = Program::new(ENDLESS);
    let report = program.steered(
        |steering, host| minimize(steering, host, undisturbed),
        |client| {
            let enough = number(TOLERANCE, 0.01);
            let outcome = client.apply(&enough, "operator", "close enough", 0);
            assert_eq!(applied(outcome.unwrap()).len(), 1);
        },
    );
    let above = report.energy - MINIMUM;
    assert!((-5e-7..RELAXED).contains(&above), "{}", report.energy);
    let edits = program.record().edits;
    assert_eq!(edits[0].position, at_step(report.moves.len() as u64));
}

#[test]
fn an_invalid_change_gets_the_message_of_a_file() {
    let program = Program::new("");
    let unknown = ("optimizer.speed", ParamValue::Float(3.0), "speed = 3.0");
    let invalid = [
        (
            MAX_MOVE,
            ParamValue::Float(-1.0),
            "maxAtomMoveAngstrom = -1",
        ),
        (
            MAX_MOVE,
            ParamValue::Text("far".into()),
            "maxAtomMoveAngstrom = \"far\"",
        ),
        (
            MAX_MOVE,
            ParamValue::Float(f64::NAN),
            "maxAtomMoveAngstrom = nan",
        ),
        unknown,
    ];
    let mut messages = Vec::new();
    program.steered(
        |steering, host| minimize(steering, host, pause_at(0)),
        |client| {
            let before = stopped(client);
            for (key, value, line) in invalid {
                let job = format!("[optimizer]\n{line}\n");
                let expected = resolution(&job).unwrap_err().to_string();
                // The bad value is the second assignment, as it is on the second line. The
                // first one is good, but a patch is applied as a whole or not at all.
                let patch = patch(&[(TOLERANCE, ParamValue::Float(0.02)), (key, value)]);
                let outcome = client.apply(&patch, "operator", "", 0).unwrap();
                assert_eq!(outcome, Outcome::Refused(expected.clone()));
                messages.push(expected);
            }
            let after = client.snapshot().unwrap();
            assert_eq!(after.values, before.values);
            assert_eq!(after.checkpoint, before.checkpoint);
            assert!(client.resume().unwrap());
        },
    );
    assert_eq!(
        messages[0],
        "job.toml:2:1: optimizer.maxAtomMoveAngstrom: value -1 is not above the exclusive \
         minimum 0"
    );
    assert!(program.record().edits.is_empty());
}

#[test]
fn a_patch_can_have_a_mebibyte_with_its_reason() {
    let program = Program::new("");
    program.steered(
        |steering, host| minimize(steering, host, pause_at(0)),
        |client| {
            stopped(client);
            let patch = number(MAX_MOVE, 0.1);
            let mut reason = "r".repeat((1 << 20) - patch.len() - "operator".len());
            let edits = applied(client.apply(&patch, "operator", &reason, 0).unwrap());
            assert_eq!(edits[0].reason, reason);
            reason.push('r');
            let why = client.apply(&patch, "operator", &reason, 0).unwrap_err();
            assert_eq!(
                why.to_string(),
                "steering: the patch has 1048577 bytes, and a run takes 1048576 at most"
            );
            assert!(client.resume().unwrap());
        },
    );
    assert_eq!(program.record().values[MAX_MOVE], ParamValue::Float(0.1));
}

/// A program that cannot do what a change asks for.
struct Unable(Minimization);

impl Host for Unable {
    fn position(&self) -> Position {
        self.0.position()
    }

    fn can_change(&self, key: &str) -> bool {
        self.0.can_change(key)
    }

    fn apply(&mut self, _: &[Edit], _: &Resolution) -> Result<Vec<EditAction>, Error> {
        Err(Error::message("the atoms are frozen"))
    }
}

#[test]
fn a_change_that_the_program_does_not_take_is_refused() {
    let program = Program::new("");
    let atoms = program.steered(
        |mut steering, host| {
            let mut host = Unable(host);
            steering.pause().unwrap();
            steering.boundary(&mut host).unwrap();
            steering.finish().unwrap();
            host.0
        },
        |client| {
            let before = stopped(client);
            for (change, why) in [
                (
                    patch(&[("runtime.job", ParamValue::Text("neb".into()))]),
                    "`runtime.job` is restartOnly and cannot change during a live run",
                ),
                (
                    patch(&[("optimizer.convergence.maxIterations", ParamValue::Uint(7))]),
                    "job.toml:1:1: optimizer.convergence.maxIterations: this program does not \
                     take another value of the parameter while it runs",
                ),
                (number(MAX_MOVE, 0.01), "the atoms are frozen"),
            ] {
                let outcome = client.apply(&change, "operator", "", 0).unwrap();
                assert_eq!(outcome, Outcome::Refused(why.into()));
            }
            let after = client.snapshot().unwrap();
            assert_eq!(after.values, before.values);
            assert_eq!(after.checkpoint, before.checkpoint);
            assert!(client.resume().unwrap());
        },
    );
    assert_eq!(atoms.position(), at_step(0));
    assert!(program.record().edits.is_empty());
}

#[test]
fn a_patch_for_a_later_iteration_waits_for_it() {
    let program = Program::new("[optimizer]\nmaxAtomMoveAngstrom = 0.02\n");
    let report = program.steered(
        |steering, host| minimize(steering, host, pause_at(0)),
        |client| {
            stopped(client);
            directly(async {
                let control = connect(&program).await;
                let change = |far, at| {
                    let mut request = control.apply_patch_request();
                    let mut to = request.get();
                    to.set_patch_bytes(&number(MAX_MOVE, far));
                    to.set_apply_at_iteration(at);
                    request.send().promise
                };
                // The calls of one connection arrive in their order.
                let changes = [change(0.005, 7), change(0.01, 4), change(-1.0, 9)];
                let resumed = control.resume_request().send().promise.await.unwrap();
                assert!(resumed.get().unwrap().get_ok());
                let [last, first, invalid] = changes;
                for (change, position) in [(first, at_step(4)), (last, at_step(7))] {
                    let answer = change.await.unwrap();
                    let answer = answer.get().unwrap();
                    assert!(answer.get_accepted());
                    let edit = answer.get_applied_edits().unwrap().get(0);
                    assert_eq!(edit.get_outer_iteration(), position.outer_iteration);
                }
                // A patch that is wrong now is not kept for later.
                let answer = invalid.await.unwrap();
                assert!(!answer.get().unwrap().get_accepted());
            });
        },
    );
    let limits = [0.02; 4].into_iter().chain([0.01; 3]).chain([0.005]);
    for (step, (way, limit)) in report.moves.iter().zip(limits).enumerate() {
        assert!((way - limit).abs() < ROUNDING, "step {step}: {way}");
    }
    let edits = program.record().edits;
    let edits = edits.iter().filter(|edit| edit.key == MAX_MOVE);
    let edits: Vec<_> = edits.map(|edit| (edit.position, &edit.next)).collect();
    assert_eq!(
        edits,
        [
            (at_step(4), &ParamValue::Float(0.01)),
            (at_step(7), &ParamValue::Float(0.005))
        ]
    );
}

#[test]
fn who_waits_for_a_run_that_ends_is_told() {
    let program = Program::new("");
    program.steered(
        |steering, host| minimize(steering, host, pause_at(0)),
        |client| {
            stopped(client);
            let why = directly(async {
                let control = connect(&program).await;
                let mut never = control.apply_patch_request();
                never.get().set_patch_bytes(&number(MAX_MOVE, 0.01));
                never.get().set_apply_at_iteration(1_000_000);
                let never = never.send().promise;
                control.resume_request().send().promise.await.unwrap();
                never.await.err().unwrap().to_string()
            });
            assert!(why.ends_with("the run takes no requests any more"), "{why}");
        },
    );
    assert!(program.record().edits.is_empty());
    assert!(!program.socket().exists());
    let gone = Client::connect(&program.socket(), &[]).err().unwrap();
    let socket = program.socket();
    let expected = format!("steering: no run listens at `{}`", socket.display());
    assert_eq!(gone.to_string(), expected);
}

/// Has a run end while a caller has not read an answer yet that is longer than the
/// socket has room for. The caller reads on when `later` is over, which gets the path of
/// the socket and what is ready when the run has ended. The result is whether the whole
/// answer arrives.
fn last_answer_arrives<F: Future<Output = ()> + 'static>(
    later: impl FnOnce(PathBuf, oneshot::Receiver<()>) -> F,
) -> bool {
    let notes = "n".repeat(1 << 20);
    let program = Program::new(&format!("{ENDLESS}[ext.acme]\nnotes = \"{notes}\"\n"));
    let (ended, end) = oneshot::channel();
    let mut arrives = false;
    program.steered(
        |steering, host| {
            minimize(steering, host, undisturbed);
            // Nobody has to wait for this.
            let _ = ended.send(());
        },
        |_| {
            arrives = directly(async {
                let control = connect_and_read(&program, later(program.socket(), end)).await;
                let snapshot = control.get_snapshot_request().send().promise;
                let mut enough = control.apply_patch_request();
                enough.get().set_patch_bytes(&number(TOLERANCE, 0.01));
                let _enough = enough.send();
                snapshot.await.is_ok()
            });
        },
    );
    arrives
}

#[test]
fn a_run_that_ends_waits_for_a_caller_that_reads_slowly() {
    let slowly = |socket: PathBuf, _| async move {
        // This file is the first thing that goes.
        while socket.exists() {
            sleep(Duration::from_millis(1)).await;
        }
        sleep(Duration::from_millis(100)).await;
    };
    assert!(last_answer_arrives(slowly));
}

#[test]
fn a_run_that_ends_does_not_wait_for_a_caller_that_reads_nothing() {
    let too_late = |_, end: oneshot::Receiver<()>| async { end.await.unwrap() };
    assert!(!last_answer_arrives(too_late));
}

#[test]
fn a_call_can_be_taken_back_while_a_step_takes_long() {
    let program = Program::new("[optimizer]\nmaxAtomMoveAngstrom = 0.02\n");
    let (in_a_step, step) = mpsc::channel();
    let (go_on, wait) = mpsc::channel();
    let report = program.steered(
        move |steering, host| minimize(steering, host, hold_behind(2, in_a_step, wait)),
        |client| {
            step.recv_timeout(PATIENCE).unwrap();
            // The run is behind its second step, but not at the boundary yet.
            let now = client.snapshot().unwrap();
            assert_eq!((now.position, now.paused), (at_step(1), false));

            let mut hasty = program.client();
            hasty = hasty.with_longest_wait(Duration::from_millis(50));
            let expected = "steering: no answer within 50ms; the run will not do it any more, \
                            unless it has begun";
            let shorter = number(MAX_MOVE, 0.005);
            let late = hasty.apply(&shorter, "in a hurry", "", 0).unwrap_err();
            assert_eq!(late.to_string(), expected);
            let late = hasty.pause().unwrap_err();
            assert_eq!(late.to_string(), expected);

            go_on.send(()).unwrap();
        },
    );
    assert!((report.moves[2] - 0.02).abs() < ROUNDING);
    assert!(program.record().edits.is_empty());
}

#[test]
fn a_caller_that_is_gone_does_not_stop_the_run() {
    let program = Program::new("");
    let (in_a_step, step) = mpsc::channel();
    let (go_on, wait) = mpsc::channel();
    program.steered(
        move |steering, host| minimize(steering, host, hold_behind(2, in_a_step, wait)),
        |client| {
            step.recv_timeout(PATIENCE).unwrap();
            directly(async {
                let control = connect(&program).await;
                let _pause = control.pause_at_next_step_request().send();
                // The run has the call when the one behind it has its answer.
                let snapshot = control.get_snapshot_request().send();
                snapshot.promise.await.unwrap();
            });
            // The run has seen the end of that connection when it takes the next ones.
            for _ in 0..2 {
                program.client().snapshot().unwrap();
            }
            client.snapshot().unwrap();
            go_on.send(()).unwrap();
        },
    );
}

#[test]
fn several_users_steer_a_run_at_once() {
    const USERS: u32 = 4;
    const CHANGES: u32 = 5;
    let program = Program::new(ENDLESS);
    program.steered(
        |steering, host| minimize(steering, host, undisturbed),
        |client| {
            thread::scope(|scope| {
                for user in 1..=USERS {
                    let program = &program;
                    scope.spawn(move || {
                        let mut client = program.client();
                        let actor = format!("user {user}");
                        for turn in 1..=CHANGES {
                            let far = f64::from(10 * user + turn) / 1000.0;
                            let change = number(MAX_MOVE, far);
                            let outcome = client.apply(&change, &actor, "", 0);
                            let edits = applied(outcome.unwrap());
                            assert_eq!(edits.len(), 2);
                            assert_eq!(edits[0].actor, actor);
                            assert_eq!(edits[0].next, ParamValue::Float(far));
                        }
                    });
                }
            });
            applied(client.apply(&number(TOLERANCE, 0.01), "", "", 0).unwrap());
        },
    );
    // Reading the archive checks that each change starts from the one before.
    let edits = program.record().edits;
    for user in 1..=USERS {
        let actor = format!("user {user}");
        let theirs = edits
            .iter()
            .filter(|edit| edit.key == MAX_MOVE && edit.actor == actor);
        assert_eq!(theirs.count(), CHANGES as usize);
    }
    assert_eq!(edits.len() as u32, 2 * USERS * CHANGES + 1);
}

#[test]
fn a_pause_belongs_to_the_run_and_not_to_who_asked_for_it() {
    let program = Program::new(ENDLESS);
    program.steered(
        |steering, host| minimize(steering, host, undisturbed),
        |client| {
            assert!(!client.resume().unwrap(), "the run was not paused");
            let stopped_at = program.client().pause().unwrap();
            // That client is gone now, and the run still waits.
            for _ in 0..2 {
                let now = client.snapshot().unwrap();
                assert_eq!((now.position, now.paused), (stopped_at, true));
            }
            assert_eq!(client.pause().unwrap(), stopped_at, "it is paused already");

            // Everything else works during a pause.
            let edits = client.apply(&number(MAX_MOVE, 0.1), "operator", "", 0);
            assert_eq!(applied(edits.unwrap())[0].position, stopped_at);
            // Nothing at all is a change too, but not one that the log has.
            let before = client.snapshot().unwrap().checkpoint;
            let nothing = client.apply(&patch(&[]), "operator", "", 0).unwrap();
            assert_eq!(nothing, Outcome::Applied(Vec::new()));
            assert_eq!(client.snapshot().unwrap().checkpoint, before);

            // One step after the other: the run looks at the pause behind the next step.
            assert!(client.resume().unwrap());
            let next = client.pause().unwrap();
            assert!(next.outer_iteration > stopped_at.outer_iteration);
            applied(client.apply(&number(TOLERANCE, 0.01), "", "", 0).unwrap());
            assert!(client.resume().unwrap());
        },
    );
}

#[test]
fn a_pause_ends_by_itself_when_the_program_says_so() {
    let program = Program::new("");
    let limit = Duration::from_millis(100);
    let held = program.steered(
        |steering, host| {
            let mut steering = steering.with_longest_pause(limit);
            let mut host = host;
            steering.pause().unwrap();
            let begun = Instant::now();
            steering.boundary(&mut host).unwrap();
            let held = begun.elapsed();
            minimize(steering, host, undisturbed);
            held
        },
        |_| (),
    );
    assert!((limit..PATIENCE).contains(&held), "{held:?}");
}

#[test]
fn a_run_goes_on_from_a_checkpoint_as_if_nothing_had_happened() {
    let program = Program::new("[optimizer]\nmaxAtomMoveAngstrom = 0.02\n");
    let saved = program.dir.join("saved");
    let report = program.steered(
        |steering, host| minimize(steering, host, pause_at(5)),
        |client| {
            stopped(client);
            let shorter = number(MAX_MOVE, 0.01);
            applied(client.apply(&shorter, "operator", "", 0).unwrap());
            let relative = client.checkpoint(Path::new("saved")).unwrap_err();
            let expected = "run archive: `saved` is not an absolute path";
            assert_eq!(relative.to_string(), expected);
            let note = client.checkpoint(&saved).unwrap();
            assert_eq!(client.snapshot().unwrap().checkpoint, note);
            let again = client.checkpoint(&saved).unwrap_err().to_string();
            assert!(again.ends_with("exists already"), "{again}");
            assert!(client.resume().unwrap());
        },
    );

    let checkpoint = RunRecord::open(&saved, &[key()]).unwrap();
    assert_eq!(checkpoint.values[MAX_MOVE], ParamValue::Float(0.01));
    let mut resolver = Resolver::new(checkpoint.profile);
    let before = checkpoint.assignments().unwrap();
    resolver
        .merge_assignments(ConfigLayer::UserGlobalToml, before)
        .unwrap();
    let [atoms] = &checkpoint.artifacts[..] else {
        panic!("{:?}", checkpoint.artifacts);
    };
    assert_eq!(atoms.role, ArtifactRole::CheckpointState);
    let atoms = String::from_utf8(checkpoint.bytes(atoms).unwrap()).unwrap();
    let mut next = Minimization::restart(&atoms, &resolver.resolve().unwrap()).unwrap();
    while !next.is_relaxed() {
        next.step();
    }
    assert_eq!(next.text(), report.atoms);
    assert_eq!(
        next.position().outer_iteration,
        report.moves.len() as u64 - 5
    );
}

#[test]
fn a_hook_of_the_program_changes_parameters_too() {
    let program = Program::new("[optimizer]\nmaxAtomMoveAngstrom = 0.02\n");
    let report = program.steered(
        |steering, host| {
            let mut refused = None;
            let report = minimize(steering, host, |steering, host| {
                if host.position() != at_step(4) {
                    return;
                }
                let mut change = |far| {
                    let hit = assign_key(MAX_MOVE, ParamValue::Float(far), "hook", 1).unwrap();
                    let origin = EditOrigin::BetweenStepHook;
                    steering.change(host, &[hit], origin, "halving", "the forces are large")
                };
                refused = Some(change(-0.01).unwrap_err().to_string());
                assert_eq!(change(0.01).unwrap()[0].key, MAX_MOVE);
                assert_eq!(
                    steering.run().fields[MAX_MOVE].value,
                    ParamValue::Float(0.01)
                );
            });
            assert_eq!(
                refused.unwrap(),
                "hook:1:1: optimizer.maxAtomMoveAngstrom: value -0.01 is not above the \
                 exclusive minimum 0"
            );
            report
        },
        |_| (),
    );
    assert!((report.moves[3] - 0.02).abs() < ROUNDING);
    assert!((report.moves[4] - 0.01).abs() < ROUNDING);
    let edits = program.record().edits;
    assert_eq!(edits.len(), 2);
    assert_eq!(edits[0].origin, RecordedOrigin::BetweenStepHook);
    assert_eq!(edits[0].actor, "halving");
    assert_eq!(edits[0].position, at_step(4));
}

#[test]
fn a_run_without_a_socket_cannot_be_steered() {
    let dir = Scratch::new();
    let run = resolution("").unwrap();
    let mut host = Minimization::start(&run).unwrap();
    let inputs = RunInputs::new(RUN);
    let mut steering = Steering::begin(dir.join("run"), &inputs, run, signer()).unwrap();
    steering.serve(&host).unwrap();
    assert_eq!(steering.socket(), None);
    assert_eq!(
        steering.pause().unwrap_err().to_string(),
        "steering: a run without a socket cannot pause, because nobody could resume it"
    );
    steering.boundary(&mut host).unwrap();
    // It can still write its own checkpoints.
    let saved = dir.join("saved");
    let note = steering.checkpoint(&mut host, &saved).unwrap();
    assert_eq!(RunRecord::open(&saved, &[key()]).unwrap().checkpoint, note);
    steering.finish().unwrap();
}

/// The example as a process of its own.
struct Example {
    process: Child,
    lines: Lines<BufReader<ChildStdout>>,
}

impl Example {
    fn start(args: &[&str]) -> Self {
        // Cargo builds the examples with the tests, into `examples` of the profile. How deep
        // below the profile a test is depends on the version of Cargo.
        let tests = std::env::current_exe().unwrap();
        let example = tests
            .ancestors()
            .map(|above| above.join("examples/steered_minimization"))
            .find(|example| example.is_file())
            .expect("cargo build --features steer --example steered_minimization comes first");
        let mut process = Command::new(example)
            .args(args)
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(process.stdout.take().unwrap()).lines();
        Self { process, lines }
    }

    /// The rest of the next line, which has to begin with `word`.
    fn says(&mut self, word: &str) -> String {
        let line = self.lines.next().expect(word).unwrap();
        let rest = line
            .strip_prefix(word)
            .and_then(|rest| rest.strip_prefix(' '));
        rest.unwrap_or_else(|| panic!("`{line}` instead of {word}"))
            .to_string()
    }
}

impl Drop for Example {
    fn drop(&mut self) {
        // It has ended already unless a test failed.
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

#[test]
fn a_process_is_steered_from_outside_and_continued_by_another() {
    let dir = Scratch::new();
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let socket = format!("serve.controlUnixSocket={}", path("run.sock"));
    let mut run = Example::start(&["--archive", &path("run"), "--pause", "--set", &socket]);
    let uuid = run.says("run");
    let key = Verifier::parse(&run.says("key")).unwrap();
    assert_eq!(run.says("socket"), path("run.sock"));

    let mut client = Client::connect(&dir.join("run.sock"), std::slice::from_ref(&key))
        .unwrap()
        .with_longest_wait(PATIENCE);
    let signers = client.snapshot().unwrap().signers;
    assert_eq!(signers, std::slice::from_ref(&key));
    let shorter = number(MAX_MOVE, 0.02);
    let edits = applied(client.apply(&shorter, "operator", "", 0).unwrap());
    client.checkpoint(&dir.join("saved")).unwrap();
    assert!(client.resume().unwrap());
    // An independent program needs 48 steps with this limit, and 45 without it.
    assert_eq!(run.says("steps"), "48");
    let energy = run.says("energy");
    assert!(run.process.wait().unwrap().success());
    assert!(!dir.join("run.sock").exists());
    let gone = client.snapshot().unwrap_err().to_string();
    assert_eq!(gone, "steering: the run has closed the connection");
    let record = RunRecord::open(dir.join("run"), std::slice::from_ref(&key)).unwrap();
    assert_eq!((record.run_uuid, record.edits), (uuid, edits));

    let mut next = Example::start(&["--archive", &path("next"), "--restart", &path("saved")]);
    next.says("run");
    next.says("key");
    next.says("socket");
    assert_eq!(next.says("steps"), "48");
    assert_eq!(next.says("energy"), energy);
    assert!(next.process.wait().unwrap().success());
    let saved = RunRecord::open(dir.join("saved"), &[key]).unwrap();
    let next = RunRecord::open(dir.join("next"), &[]).unwrap();
    assert_eq!(next.parent, Some(saved.checkpoint));
    assert_eq!(next.values[MAX_MOVE], ParamValue::Float(0.02));
    assert!(next.edits.is_empty());
}

#[test]
fn a_run_that_was_killed_leaves_every_change_and_blocks_nobody() {
    let dir = Scratch::new();
    let path = |name: &str| dir.join(name).to_str().unwrap().to_string();
    let socket = format!("serve.controlUnixSocket={}", path("run.sock"));
    let mut run = Example::start(&["--archive", &path("run"), "--pause", "--set", &socket]);
    run.says("run");
    let key = Verifier::parse(&run.says("key")).unwrap();
    run.says("socket");
    let client = Client::connect(&dir.join("run.sock"), std::slice::from_ref(&key)).unwrap();
    let mut client = client.with_longest_wait(PATIENCE);
    let change = number(MAX_MOVE, 0.05);
    let edits = applied(client.apply(&change, "operator", "", 0).unwrap());
    run.process.kill().unwrap();
    run.process.wait().unwrap();
    assert!(client.pause().is_err());

    let keys = [key];
    let written = RunRecord::open(dir.join("run"), &keys).unwrap();
    assert!(written.edits.is_empty());
    assert!(written.later_entries >= edits.len() as u64);
    hydrate(&dir.join("run")).unwrap();
    let whole = RunRecord::open(dir.join("run"), &keys).unwrap();
    assert_eq!((whole.later_entries, whole.edits), (0, edits));

    // The socket is still there, but nobody listens.
    assert!(dir.join("run.sock").exists());
    let mut next = Example::start(&["--archive", &path("next"), "--set", &socket]);
    next.says("run");
    next.says("key");
    assert_eq!(next.says("socket"), path("run.sock"));
    assert_eq!(next.says("steps"), "45");
    assert!(next.process.wait().unwrap().success());
}
