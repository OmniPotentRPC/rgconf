// Copyright 2023--present rgconf developers

//! Steering a program while it runs.
//!
//! A program that computes in steps keeps its parameters and its archive in a
//! [`Steering`], and calls [`Steering::boundary`] between two steps. The user who
//! started it can then look at the parameters, change them, pause the run and have a
//! checkpoint written, through a Unix socket (`serve.controlUnixSocket`). [`Client`]
//! is the other end of the socket. What goes over it is `RuntimeControl` in
//! `provenance.capnp`, which every language with Cap'n Proto RPC can call.
//!
//! A change takes effect, a pause holds and a checkpoint is written at a step
//! boundary only. The socket has a thread of its own, but it calls nothing of the
//! program: the methods of [`Host`] run in the thread that calls [`Steering`].
//!
//! A change goes through [`apply_change`] first. It is refused for the reasons, and
//! with the message, that the same value gets in a configuration file. One that is
//! accepted is in the log of the run, signed, before the caller has the answer.
//!
//! ```
//! use rgconf::archive::{run_origin, Position, RunInputs, Signer};
//! use rgconf::steer::{Client, Host, Outcome, Steering};
//! use rgconf::wire::patch_message;
//! use rgconf::{Edit, EditAction, Error, ParamValue, Profile, Resolution, Resolver};
//!
//! const MAX_MOVE: &str = "optimizer.maxAtomMoveAngstrom";
//!
//! struct Solver {
//!     steps: u64,
//!     max_move: f64,
//! }
//!
//! impl Host for Solver {
//!     fn position(&self) -> Position {
//!         Position { outer_iteration: self.steps, ..Position::default() }
//!     }
//!
//!     fn can_change(&self, key: &str) -> bool {
//!         key == MAX_MOVE
//!     }
//!
//!     fn apply(&mut self, _: &[Edit], run: &Resolution) -> Result<Vec<EditAction>, Error> {
//!         match run.require(MAX_MOVE)?.value {
//!             ParamValue::Float(value) => self.max_move = value,
//!             ref other => return Err(Error::message(format!("{MAX_MOVE} is {other}"))),
//!         }
//!         Ok(Vec::new())
//!     }
//! }
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! # let dir = std::env::temp_dir().join(format!("rgconf-doc-steer-{}", std::process::id()));
//! # let secret = ed25519_dalek::SigningKey::from_bytes(&[1; 32]);
//! # let uuid = "0b7c1f7e-2f0a-4a52-9f53-6f2c5a1f0c11";
//! # let signer = Signer::new(&run_origin(uuid)?, secret)?;
//! # let key = signer.verifier();
//! let socket = dir.join("run.sock");
//! let mut resolver = Resolver::new(Profile::RgconfCanonical);
//! let listen = format!("serve.controlUnixSocket={}", socket.display());
//! resolver.merge_args(&["--set".into(), listen])?;
//! let mut solver = Solver { steps: 0, max_move: 0.2 };
//! let mut steering = Steering::begin(&dir, &RunInputs::new(uuid), resolver.resolve()?, signer)?;
//! steering.serve(&solver)?;
//!
//! // The user is in another process as a rule.
//! let user = std::thread::spawn(move || {
//!     let shorter = [(MAX_MOVE.to_string(), ParamValue::Float(0.05))];
//!     let patch = patch_message("terminal", &shorter)?;
//!     Client::connect(&socket, &[key])?.apply(&patch, "ada", "the atoms jump too far", 0)
//! });
//! while !user.is_finished() {
//!     steering.boundary(&mut solver)?;
//!     // One step of the computation.
//!     solver.steps += 1;
//! }
//! steering.finish()?;
//! assert!(matches!(user.join().unwrap()?, Outcome::Applied(_)));
//! assert_eq!(solver.max_move, 0.05);
//! # std::fs::remove_dir_all(&dir)?;
//! # Ok(())
//! # }
//! ```

mod answer;
mod client;
mod server;
mod socket;

pub use client::{Client, Outcome, Snapshot};

use crate::archive::{Artifact, Note, Occasion, Position, RunArchive, RunInputs, Signer};
use crate::change::{apply_change, Edit};
use crate::edit::{EditAction, EditOrigin};
use crate::error::Error;
use crate::input::{origin_path, Assignment};
use crate::resolve::Resolution;
use crate::validate::located;
use crate::wire::patch_assignments;
use server::{Ask, Patch, Reply, Request, Server, View, MOST_WAITING};
use std::path::{Path, PathBuf};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// A program that can be steered.
pub trait Host {
    /// How far the run has come. The outer iteration never goes back.
    fn position(&self) -> Position;

    /// Whether the program takes another value of this parameter while it runs. It is
    /// asked for each parameter that somebody outside assigns. The schema says which
    /// parameters may change at all; this says which ones the program looks at again.
    fn can_change(&self, key: &str) -> bool;

    /// Takes over a change before the next step. `edits` is what changed, and `run`
    /// has all parameters as they are now. The result is what the program did for it.
    ///
    /// An error refuses the change. The program must be as it was before then.
    fn apply(&mut self, edits: &[Edit], run: &Resolution) -> Result<Vec<EditAction>, Error>;

    /// The state of the program, which the log keeps with each change.
    fn state(&self) -> Option<Vec<u8>> {
        None
    }

    /// What the program can start again from. It goes into a checkpoint.
    fn restart_files(&mut self) -> Result<Vec<Artifact>, Error> {
        Ok(Vec::new())
    }
}

/// The parameters and the archive of a run that can be steered.
pub struct Steering {
    run: Resolution,
    archive: RunArchive,
    /// Since when the run waits at a boundary, or is to wait at the next one.
    paused: Option<Instant>,
    longest_pause: Duration,
    /// Whether the program has made a change that the archive does not have.
    incomplete: bool,
    /// The patches for a later iteration, the earliest one first.
    later: Vec<(Patch, Reply)>,
    server: Option<Server>,
}

impl Steering {
    /// Begins the archive of a run, as [`RunArchive::begin`] does, and keeps its
    /// parameters. Nobody can reach the run before [`Steering::serve`].
    pub fn begin(
        dir: impl Into<PathBuf>,
        inputs: &RunInputs,
        run: Resolution,
        signer: Signer,
    ) -> Result<Self, Error> {
        Ok(Self {
            archive: RunArchive::begin(dir, inputs, &run, signer)?,
            run,
            paused: None,
            longest_pause: Duration::MAX,
            incomplete: false,
            later: Vec::new(),
            server: None,
        })
    }

    /// Ends a pause after this time, whoever asked for it, and whatever else is asked for
    /// meanwhile. Without a limit a run waits until somebody lets it go on.
    pub fn with_longest_pause(mut self, limit: Duration) -> Self {
        self.longest_pause = limit;
        self
    }

    /// Listens at `serve.controlUnixSocket` until the run ends. When the parameter has
    /// no path, the run cannot be steered, and nothing happens here.
    ///
    /// Of a parallel program one process does this. It passes the changes on to the
    /// others in [`Host::apply`].
    ///
    /// A caller can say things that make the RPC library panic. That ends the connection
    /// of the caller only, but a program that is built with `panic = "abort"` ends too.
    pub fn serve(&mut self, host: &impl Host) -> Result<(), Error> {
        let field = self.run.require("serve.controlUnixSocket")?;
        let path = field.value.to_string();
        if path.is_empty() {
            return Ok(());
        }
        let view = View {
            position: host.position(),
            paused: false,
            snapshot: Ok(Arc::new(answer::snapshot(&self.run, &self.archive)?)),
        };
        let server = Server::start(Path::new(&path), view);
        self.server = Some(
            server.map_err(|err| located(field, format!("cannot listen at `{path}`: {err}")))?,
        );
        Ok(())
    }

    /// The parameters as they are now.
    pub fn run(&self) -> &Resolution {
        &self.run
    }

    pub fn archive(&self) -> &RunArchive {
        &self.archive
    }

    /// Where the run can be steered.
    pub fn socket(&self) -> Option<&Path> {
        self.server.as_ref().map(Server::path)
    }

    /// The point between two steps. Does what was asked for since the last one, and
    /// waits here for more while the run is paused. A resumed run takes one step
    /// before it looks at the next request.
    ///
    /// Requests that are refused are no error here. An error means that the archive
    /// does not have a change that the program has made, or that nobody can steer the
    /// run any more.
    pub fn boundary(&mut self, host: &mut impl Host) -> Result<(), Error> {
        self.check_complete()?;
        let position = host.position();
        let Some(server) = &self.server else {
            return Ok(());
        };
        server.show(|view| view.position = position);
        if self.paused.is_some() {
            // The program has asked for a pause, which begins here.
            self.set_paused(Some(Instant::now()));
        }
        let due = |(patch, _): &(Patch, Reply)| patch.at <= position.outer_iteration;
        let still_later = self.later.split_off(self.later.partition_point(due));
        for (patch, reply) in std::mem::replace(&mut self.later, still_later) {
            let ask = Ask::Patch(patch);
            self.answer(host, Request { ask, reply })?;
        }
        let mut answered = 0;
        loop {
            let held = self.paused.is_some();
            let Some(request) = self.next_request()? else {
                return Ok(());
            };
            self.answer(host, request)?;
            answered += 1;
            // Callers that never stop asking do not hold the run: what has come before the
            // boundary is done by now.
            let enough = held || answered == MOST_WAITING;
            if enough && self.paused.is_none() {
                return Ok(());
            }
        }
    }

    /// Makes a change that comes from the program itself, such as from a hook between
    /// two steps. `actor` names it. The change is checked, taken over by the host and
    /// logged like one from outside, but [`Host::can_change`] is not asked.
    pub fn change(
        &mut self,
        host: &mut impl Host,
        assignments: &[Assignment],
        origin: EditOrigin,
        actor: &str,
        reason: &str,
    ) -> Result<Vec<Edit>, Error> {
        self.check_complete()?;
        let mut run = self.run.clone();
        let edits = apply_change(&mut run, assignments, origin)?;
        self.take_over(host, run, &edits, actor, reason)?;
        Ok(edits)
    }

    /// Pauses the run at the next boundary, until somebody lets it go on through the
    /// socket.
    pub fn pause(&mut self) -> Result<(), Error> {
        if self.server.is_none() {
            return Err(Error::message(
                "steering: a run without a socket cannot pause, because nobody could resume it",
            ));
        }
        self.paused = Some(Instant::now());
        Ok(())
    }

    /// Writes a complete archive of the run so far to `to`, with what the program can
    /// start again from. See [`RunArchive::checkpoint`].
    pub fn checkpoint(&mut self, host: &mut impl Host, to: &Path) -> Result<Note, Error> {
        self.check_complete()?;
        let files = host.restart_files()?;
        let written = self.archive.checkpoint(to, &files);
        // The log can have grown even when the archive was not written.
        self.publish(host);
        written
    }

    /// Ends the run: tells everybody who still waits, closes the socket and completes
    /// the archive.
    pub fn finish(mut self) -> Result<Note, Error> {
        self.close();
        self.check_complete()?;
        self.archive.finish()
    }

    fn close(&mut self) {
        // The callers are told when the replies are dropped, so these go first.
        self.later.clear();
        self.server = None;
    }

    fn check_complete(&mut self) -> Result<(), Error> {
        if self.incomplete {
            self.close();
            return Err(Error::message(
                "steering: the archive of the run lacks a change, so the run cannot be recorded \
                 any further",
            ));
        }
        Ok(())
    }

    /// The next request. A paused run waits for one.
    fn next_request(&mut self) -> Result<Option<Request>, Error> {
        let Some(server) = &self.server else {
            return Ok(None);
        };
        let wait = self.paused.map_or(Duration::ZERO, |since| {
            self.longest_pause.saturating_sub(since.elapsed())
        });
        if self.paused.is_some() && wait.is_zero() {
            // The requests that are there already do not make the pause longer.
            self.set_paused(None);
            return Ok(None);
        }
        match server.requests.recv_timeout(wait) {
            Ok(request) => Ok(Some(request)),
            Err(RecvTimeoutError::Timeout) => {
                self.set_paused(None);
                Ok(None)
            }
            Err(RecvTimeoutError::Disconnected) => {
                self.paused = None;
                self.close();
                Err(Error::message(
                    "steering: the thread that listens at the socket has stopped, so nobody can \
                     steer the run any more",
                ))
            }
        }
    }

    /// Does what a request asks for, and answers it.
    fn answer(&mut self, host: &mut impl Host, request: Request) -> Result<(), Error> {
        let Request { ask, reply } = request;
        // The caller has taken the request back, or is gone.
        if reply.is_closed() {
            return Ok(());
        }
        // From here on a caller that goes away is no reason to undo anything, but for a
        // pause that nobody knows of.
        match ask {
            Ask::Patch(patch) => return self.answer_patch(host, patch, reply),
            Ask::Pause => {
                let before = self.paused;
                self.set_paused(before.or_else(|| Some(Instant::now())));
                let answer = answer::paused(host.position(), &self.archive);
                if reply.send(answer).is_err() {
                    self.set_paused(before);
                }
            }
            Ask::Resume => {
                let held = self.paused.is_some();
                self.set_paused(None);
                let _ = reply.send(answer::resumed(held));
            }
            Ask::Checkpoint(to) => {
                let written = self.checkpoint(host, &to);
                let _ = reply.send(answer::checkpoint(written, &self.archive));
            }
        }
        Ok(())
    }

    fn answer_patch(
        &mut self,
        host: &mut impl Host,
        patch: Patch,
        reply: Reply,
    ) -> Result<(), Error> {
        let (run, edits) = match self.check(host, &patch) {
            Ok(change) => change,
            Err(refusal) => {
                let _ = reply.send(answer::refused(&refusal));
                return Ok(());
            }
        };
        if patch.at > host.position().outer_iteration {
            // Whoever is gone does not wait any more.
            self.later.retain(|(_, reply)| !reply.is_closed());
            if self.later.len() == MOST_WAITING {
                let why = format!("{MOST_WAITING} patches wait for a later iteration already");
                let _ = reply.send(answer::refused(&Error::message(why)));
                return Ok(());
            }
            let before = |(other, _): &(Patch, Reply)| other.at <= patch.at;
            let place = self.later.partition_point(before);
            self.later.insert(place, (patch, reply));
            return Ok(());
        }
        let old = self.archive.note().clone();
        let taken = self.take_over(host, run, &edits, &patch.actor, &patch.reason);
        let _ = reply.send(match &taken {
            Ok(()) => answer::applied(&self.archive, &old),
            Err(failure) if self.incomplete => Err(failure.clone()),
            Err(refusal) => answer::refused(refusal),
        });
        if self.incomplete {
            return taken;
        }
        Ok(())
    }

    /// What a patch comes to when all of it is valid and the program takes it.
    fn check(&self, host: &impl Host, patch: &Patch) -> Result<(Resolution, Vec<Edit>), Error> {
        let assignments = patch_assignments(&patch.message, &self.run)?;
        let mut run = self.run.clone();
        let edits = apply_change(&mut run, &assignments, EditOrigin::RpcControl)?;
        for hit in &assignments {
            if !host.can_change(&hit.key) {
                return Err(Error::located(
                    origin_path(&hit.origin),
                    hit.line,
                    hit.column,
                    &hit.key,
                    "this program does not take another value of the parameter while it runs",
                ));
            }
        }
        Ok((run, edits))
    }

    /// Gives the program a change that has been checked, and logs it.
    fn take_over(
        &mut self,
        host: &mut impl Host,
        run: Resolution,
        edits: &[Edit],
        actor: &str,
        reason: &str,
    ) -> Result<(), Error> {
        if edits.is_empty() {
            return Ok(());
        }
        let mut occasion = Occasion::new(host.position(), actor, reason);
        occasion.actions = host.apply(edits, &run)?;
        occasion.state = host.state();
        self.run = run;
        let recorded = self.archive.record(edits, &occasion);
        self.publish(host);
        if let Err(err) = recorded {
            self.incomplete = true;
            return Err(Error::message(format!(
                "steering: the program has made a change that the archive of the run does not \
                 have: {err}"
            )));
        }
        Ok(())
    }

    fn set_paused(&mut self, since: Option<Instant>) {
        self.paused = since;
        if let Some(server) = &self.server {
            server.show(|view| view.paused = since.is_some());
        }
    }

    /// Shows the callers what the run is like now.
    fn publish(&self, host: &impl Host) {
        if let Some(server) = &self.server {
            let snapshot = answer::snapshot(&self.run, &self.archive).map(Arc::new);
            server.show(|view| {
                view.position = host.position();
                view.snapshot = snapshot;
            });
        }
    }
}

#[cfg(test)]
#[path = "../tests/scratch/mod.rs"]
mod scratch;

#[cfg(test)]
mod tests {
    use super::answer::{self, Answer};
    use super::scratch::Scratch;
    use super::server::{Ask, Patch, Request, MOST_WAITING};
    use super::{Host, Steering};
    use crate::archive::{run_origin, Position, RunInputs, RunRecord, Signer};
    use crate::change::Edit;
    use crate::edit::{EditAction, EditOrigin};
    use crate::error::Error;
    use crate::input::{assign_key, ConfigLayer};
    use crate::resolve::{Profile, Resolution, Resolver};
    use crate::value::ParamValue;
    use crate::wire::patch_message;
    use ed25519_dalek::SigningKey;
    use std::cell::RefCell;
    use std::sync::mpsc;
    use std::time::Duration;
    use tokio::sync::oneshot::{self, Receiver};

    const RUN: &str = "0b7c1f7e-2f0a-4a52-9f53-6f2c5a1f0c11";
    const MOVE: &str = "optimizer.maxAtomMoveAngstrom";

    /// A program that takes every change.
    #[derive(Default)]
    struct Program {
        step: u64,
        /// Goes away when the program is asked for its position.
        caller: RefCell<Option<Receiver<Answer>>>,
    }

    impl Host for Program {
        fn position(&self) -> Position {
            self.caller.take();
            Position {
                outer_iteration: self.step,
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

    fn steering(dir: &Scratch) -> Steering {
        let path = ParamValue::Text(dir.join("run.sock").display().to_string());
        let socket = assign_key("serve.controlUnixSocket", path, "job", 1).expect("socket");
        let mut resolver = Resolver::new(Profile::RgconfCanonical);
        let job = resolver.merge_assignments(ConfigLayer::JobConfigFile, vec![socket]);
        job.expect("job");
        let run = resolver.resolve().expect("parameters");
        let origin = run_origin(RUN).expect("origin");
        let signer = Signer::new(&origin, SigningKey::from_bytes(&[1; 32])).expect("signer");
        let steering = Steering::begin(dir.join("run"), &RunInputs::new(RUN), run, signer);
        let mut steering = steering.expect("archive");
        steering.serve(&Program::default()).expect("server");
        steering
    }

    fn patch(far: f64, at: u64) -> Ask {
        let message = patch_message("patch", &[(MOVE.into(), ParamValue::Float(far))]);
        Ask::Patch(Patch {
            message: message.expect("patch"),
            actor: String::new(),
            reason: String::new(),
            at,
        })
    }

    #[test]
    fn patches_that_are_due_together_come_in_the_order_of_their_iterations() {
        let dir = Scratch::new();
        let mut steering = steering(&dir);
        let mut program = Program::default();
        let mut callers = Vec::new();
        for (far, at) in [(0.7, 7), (0.4, 4), (0.8, 7), (0.5, 5)] {
            let (reply, caller) = oneshot::channel();
            let ask = patch(far, at);
            let kept = steering.answer(&mut program, Request { ask, reply });
            kept.expect("a patch for later");
            callers.push(caller);
        }
        // The program has steps of three iterations.
        for (step, far) in [(3, 0.2), (6, 0.5), (9, 0.8)] {
            program.step = step;
            steering.boundary(&mut program).expect("a boundary");
            let field = &steering.run().fields[MOVE];
            assert_eq!(field.value, ParamValue::Float(far), "step {step}");
        }
        for caller in callers {
            let answer = caller.blocking_recv().expect("an answer");
            answer.expect("a change");
        }
        steering.finish().expect("the end");
        let record = RunRecord::open(dir.join("run"), &[]).expect("a record");
        let edits = record.edits.iter().filter(|edit| edit.key == MOVE);
        let edits: Vec<_> = edits
            .map(|edit| (edit.position.outer_iteration, edit.next.to_string()))
            .collect();
        let expected = [(6, "0.4"), (6, "0.5"), (9, "0.7"), (9, "0.8")];
        assert_eq!(edits, expected.map(|(step, far)| (step, far.to_string())));
    }

    #[test]
    fn a_resumed_run_takes_a_step_before_the_next_request() {
        let dir = Scratch::new();
        let mut steering = steering(&dir);
        let mut program = Program::default();
        let (callers, requests) = mpsc::channel();
        steering.server.as_mut().expect("a server").requests = requests;
        let _answers = [Ask::Pause, Ask::Resume, patch(0.1, 0)].map(|ask| {
            let (reply, caller) = oneshot::channel();
            callers.send(Request { ask, reply }).expect("the run");
            caller
        });
        for far in [0.2, 0.1] {
            steering.boundary(&mut program).expect("a boundary");
            assert_eq!(steering.run().fields[MOVE].value, ParamValue::Float(far));
        }
    }

    /// Lets `steering` find these requests at its next boundary, and nobody else's.
    fn ask(steering: &mut Steering, asks: Vec<Ask>) -> Vec<Receiver<Answer>> {
        let (callers, requests) = mpsc::channel();
        steering.server.as_mut().expect("a server").requests = requests;
        let asks = asks.into_iter().map(|ask| {
            let (reply, caller) = oneshot::channel();
            callers.send(Request { ask, reply }).expect("the run");
            caller
        });
        let answers = asks.collect();
        // The run goes on listening although nobody can say anything here any more.
        std::mem::forget(callers);
        answers
    }

    #[test]
    fn callers_that_never_stop_asking_do_not_hold_the_run() {
        let dir = Scratch::new();
        let mut steering = steering(&dir);
        let mut program = Program::default();
        let asks = (0..2 * MOST_WAITING + 1).map(|_| Ask::Resume).collect();
        let mut waiting = ask(&mut steering, asks);
        for left in [MOST_WAITING + 1, 1, 0] {
            steering.boundary(&mut program).expect("a boundary");
            waiting.retain_mut(|caller| caller.try_recv().is_err());
            assert_eq!(waiting.len(), left);
        }
    }

    #[test]
    fn a_pause_ends_in_time_while_others_go_on_asking() {
        let dir = Scratch::new();
        let mut steering = steering(&dir).with_longest_pause(Duration::ZERO);
        let mut program = Program::default();
        let _answers = ask(&mut steering, vec![Ask::Pause, patch(0.1, 0)]);
        for far in [0.2, 0.1] {
            steering.boundary(&mut program).expect("a boundary");
            assert!(steering.paused.is_none());
            assert_eq!(steering.run().fields[MOVE].value, ParamValue::Float(far));
        }
    }

    #[test]
    fn a_patch_too_many_for_a_later_iteration_is_refused() {
        let dir = Scratch::new();
        let mut steering = steering(&dir);
        let mut program = Program::default();
        let mut one_more = || {
            let (reply, mut caller) = oneshot::channel();
            let ask = patch(0.1, 7);
            let kept = steering.answer(&mut program, Request { ask, reply });
            kept.expect("a run that goes on");
            match caller.try_recv() {
                Ok(refusal) => Err(refusal.expect("an answer")),
                Err(_) => Ok(caller),
            }
        };
        let waiting = (0..MOST_WAITING).map(|_| one_more());
        let mut waiting: Vec<_> = waiting.collect::<Result<_, _>>().expect("room for all");
        let why = Error::message("64 patches wait for a later iteration already");
        assert_eq!(one_more().err(), answer::refused(&why).ok());
        // The place of a caller that is gone is free.
        waiting.pop();
        assert!(one_more().is_ok());
    }

    #[test]
    fn a_pause_that_its_caller_does_not_learn_of_is_none() {
        let dir = Scratch::new();
        let mut steering = steering(&dir);
        let mut program = Program::default();
        for hears_of_it in [false, true] {
            let (reply, caller) = oneshot::channel();
            let caller = RefCell::new(Some(caller));
            if !hears_of_it {
                program.caller.swap(&caller);
            }
            let ask = Ask::Pause;
            let paused = steering.answer(&mut program, Request { ask, reply });
            paused.expect("an answer");
            assert_eq!(steering.paused.is_some(), hears_of_it);
        }
    }

    #[test]
    fn a_change_that_the_log_cannot_have_is_the_last_one() {
        let dir = Scratch::new();
        let mut steering = steering(&dir);
        let mut program = Program::default();
        // As after a change that was not logged: the log refuses one that does not start
        // from the value that it has.
        let field = steering.run.fields.get_mut(MOVE).expect(MOVE);
        field.value = ParamValue::Float(0.3);
        let (reply, caller) = oneshot::channel();
        let ask = patch(0.1, 0);
        let failure = steering.answer(&mut program, Request { ask, reply });
        let failure = failure.expect_err("a failure").to_string();
        let expected = "steering: the program has made a change that the archive of the run does \
                        not have: ";
        assert!(failure.starts_with(expected), "{failure}");
        let told = caller.blocking_recv().expect("an answer");
        assert_eq!(told.expect_err("a failure").to_string(), failure);

        let end = "steering: the archive of the run lacks a change, so the run cannot be \
                   recorded any further";
        let hit = assign_key(MOVE, ParamValue::Float(0.2), "hook", 1).expect(MOVE);
        let origin = EditOrigin::BetweenStepHook;
        let change = steering.change(&mut program, &[hit], origin, "", "");
        assert_eq!(change.expect_err("no change").to_string(), end);
        let boundary = steering.boundary(&mut program);
        assert_eq!(boundary.expect_err("no boundary").to_string(), end);
        assert_eq!(steering.socket(), None);
        let checkpoint = steering.checkpoint(&mut program, &dir.join("saved"));
        assert_eq!(checkpoint.expect_err("no checkpoint").to_string(), end);
        assert_eq!(steering.finish().expect_err("no end").to_string(), end);
    }
}
