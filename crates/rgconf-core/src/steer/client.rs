// Copyright 2023--present rgconf developers

//! The end of the socket that the user has.

use super::socket::{network, peer, runtime, user, LONGEST_PATCH};
use crate::archive::record::{grew, recorded_edit, signed, Entries, Signed};
use crate::archive::{Note, Position, RecordedEdit, Verifier};
use crate::error::Error;
use crate::provenance_capnp::{rfc9162_checkpoint_note, runtime_control};
use crate::value::ParamValue;
use crate::wire::{config_values, take_value, text};
use capnp::capability::{FromTypelessPipeline, Request, Response};
use capnp::traits::{Owned, Pipelined};
use capnp::ErrorKind;
use capnp_rpc::rpc_twoparty_capnp::Side;
use capnp_rpc::RpcSystem;
use rfc9162_tiles::Checkpoint;
use std::collections::BTreeMap;
use std::fmt;
use std::io;
use std::path::Path;
use std::time::Duration;
use tokio::net::UnixStream;
use tokio::runtime::Runtime;
use tokio::task::{self, LocalSet};
use tokio::time::timeout;

/// How long the thread at the other end may take for an answer that it has by itself.
const ROUND_TRIP: Duration = Duration::from_secs(1);

/// A connection to a run that can be steered.
///
/// Each call waits for its answer. The run answers a snapshot at once and everything
/// else at its next step boundary. A client does its work in the thread that calls it,
/// so it cannot be used inside of an asynchronous runtime; a program that has one calls
/// `RuntimeControl` directly.
///
/// What the run says about its log is checked: the signature of each checkpoint, that
/// the log does not get shorter, and that a change is in it. When nobody else has made
/// a change in between, it is also checked that the log is the one before the change
/// with nothing but new entries.
pub struct Client {
    // Dropped in this order: the connection ends in the runtime that it was made in.
    control: runtime_control::Client,
    tasks: LocalSet,
    runtime: Runtime,
    trusted: Vec<Verifier>,
    longest_wait: Duration,
    /// The latest checkpoint that the run has shown.
    seen: Option<Checkpoint>,
}

/// A run at its last step boundary.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Snapshot {
    pub position: Position,
    pub paused: bool,
    /// The latest checkpoint of its log, and the keys that signed it.
    pub checkpoint: Note,
    pub signers: Vec<Verifier>,
    /// The parameters. The value of a secret is `redacted`. One that is missing here is
    /// at its default and belongs to a companion schema, or to a union member that is not
    /// selected.
    pub values: BTreeMap<String, ParamValue>,
    /// The parameters as an `RgConf` message, as far as the message has a place for them.
    pub config: Vec<u8>,
}

/// What became of a patch.
#[derive(Debug, Clone, PartialEq)]
#[must_use]
pub enum Outcome {
    /// The changes as the log of the run has them.
    Applied(Vec<RecordedEdit>),
    /// Why nothing was changed, in the words that a configuration file would get.
    Refused(String),
}

impl Client {
    /// Connects to the run that listens at `path`. `trusted` has the keys that may sign
    /// its log. Without any, the first key that the run names is taken for the right one.
    /// The run belongs to the same user in any case; the system says so.
    pub fn connect(path: &Path, trusted: &[Verifier]) -> Result<Self, Error> {
        let shown = path.display();
        let runtime = runtime().map_err(|err| failed(format!("no connection: {err}")))?;
        let tasks = LocalSet::new();
        let connected = tasks.block_on(&runtime, async {
            let stream = UnixStream::connect(path).await?;
            if peer(&stream)? != user()? {
                let why = "the run belongs to another user";
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, why));
            }
            let mut system = RpcSystem::new(network(stream, Side::Client), None);
            let control = system.bootstrap(Side::Server);
            task::spawn_local(async {
                // A call that is open then has the error too.
                let _ = system.await;
            });
            Ok(control)
        });
        let control = connected.map_err(|err| match err.kind() {
            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused => {
                failed(format!("no run listens at `{shown}`"))
            }
            // macOS does not say who was at the other end once that is closed (#21).
            io::ErrorKind::NotConnected => hung_up(),
            _ => failed(format!("no connection to `{shown}`: {err}")),
        })?;
        Ok(Self {
            control,
            tasks,
            runtime,
            trusted: trusted.to_vec(),
            longest_wait: Duration::MAX,
            seen: None,
        })
    }

    /// Gives up on a call after this time, and takes it back. Without a limit a call
    /// waits for as long as a step of the run takes.
    pub fn with_longest_wait(mut self, limit: Duration) -> Self {
        self.longest_wait = limit;
        self
    }

    pub fn snapshot(&mut self) -> Result<Snapshot, Error> {
        let answer = self.call(self.control.get_snapshot_request())?;
        let from = answer.get()?;
        let config = from.get_rgconf_bytes()?.to_vec();
        let mut values = config_values(&config)?;
        for param in from.get_other_params()? {
            let key = text(param.get_canonical_key())?.to_string();
            values.insert(key, take_value(param.get_value()?)?);
        }
        let Signed { note, signers, .. } = self.see(from.get_checkpoint_note()?)?;
        Ok(Snapshot {
            position: Position {
                outer_iteration: from.get_outer_iteration(),
                inner_step: from.get_inner_step(),
                force_evaluations: from.get_force_eval_count(),
            },
            paused: from.get_paused(),
            checkpoint: note,
            signers,
            values,
            config,
        })
    }

    /// Has parameters changed at the next step boundary, or at the one of iteration `at`
    /// when that comes later. [`crate::wire::patch_message`] writes a patch. `actor` and
    /// `reason` go into the log with the change. All three together can have 1 MiB.
    pub fn apply(
        &mut self,
        patch: &[u8],
        actor: &str,
        reason: &str,
        at: u64,
    ) -> Result<Outcome, Error> {
        let length = patch.len() + actor.len() + reason.len();
        if length > LONGEST_PATCH {
            // The run hangs up on a longer one.
            return Err(failed(format!(
                "the patch has {length} bytes, and a run takes {LONGEST_PATCH} at most"
            )));
        }
        if self.seen.is_none() {
            self.snapshot()?;
        }
        let mut request = self.control.apply_patch_request();
        let mut to = request.get();
        to.set_patch_bytes(patch);
        to.set_actor(actor);
        to.set_reason(reason);
        to.set_apply_at_iteration(at);
        let answer = self.call(request)?;
        let from = answer.get()?;
        if !from.get_accepted() {
            return Ok(Outcome::Refused(text(from.get_message())?.to_string()));
        }
        let now = self.check(from.get_new_checkpoint_note()?)?;
        let proof = from.get_consistency_from_previous()?;
        // When somebody else has changed something meanwhile, the proof starts there.
        let before = self.seen.as_ref();
        if let Some(before) = before.filter(|before| before.size == proof.get_old_size()) {
            if !grew(proof, before, &now.tree)? {
                return Err(shrunk());
            }
        }
        let mut log = Entries::of(&now.tree);
        let edits = from.get_applied_edits()?.iter();
        let edits = edits.map(|edit| recorded_edit(edit, &mut log));
        let edits = edits.collect::<Result<_, _>>()?;
        self.seen = Some(now.tree);
        Ok(Outcome::Applied(edits))
    }

    /// Stops the run at its next step boundary, and says where that is.
    pub fn pause(&mut self) -> Result<Position, Error> {
        let answer = self.call(self.control.pause_at_next_step_request())?;
        let from = answer.get()?;
        self.see(from.get_checkpoint_note()?)?;
        Ok(Position {
            outer_iteration: from.get_paused_iteration(),
            inner_step: from.get_paused_inner_step(),
            force_evaluations: from.get_paused_force_eval_count(),
        })
    }

    /// Lets a paused run go on. The result says whether it was paused.
    pub fn resume(&mut self) -> Result<bool, Error> {
        let answer = self.call(self.control.resume_request())?;
        Ok(answer.get()?.get_ok())
    }

    /// Has a complete archive of the run so far written to `to`, an absolute path where
    /// nothing is yet. [`crate::archive::RunRecord::open`] reads it.
    pub fn checkpoint(&mut self, to: &Path) -> Result<Note, Error> {
        let Some(path) = to.to_str() else {
            let to = to.display();
            return Err(failed(format!("`{to}` is not a path in UTF-8")));
        };
        let mut request = self.control.checkpoint_now_request();
        request.get().set_path(path);
        let answer = self.call(request)?;
        let from = answer.get()?;
        if !from.get_ok() {
            return Err(Error::message(text(from.get_message())?));
        }
        Ok(self.see(from.get_checkpoint_note()?)?.note)
    }

    /// Sends a call and waits for the answer.
    fn call<P, R>(&self, request: Request<P, R>) -> Result<Response<R>, Error>
    where
        R: Pipelined + Owned + Unpin + 'static,
        R::Pipeline: FromTypelessPipeline,
    {
        let answer = self.tasks.block_on(&self.runtime, async {
            let answer = request.send().promise;
            if let Ok(answer) = timeout(self.longest_wait, answer).await {
                return Some(answer);
            }
            // The call is taken back now. The message about it leaves with the next one at
            // the latest, so when the one after that has an answer, the run knows of it.
            for _ in 0..2 {
                let next = self.control.get_snapshot_request().send().promise;
                let _ = timeout(ROUND_TRIP, next).await;
            }
            None
        });
        match answer {
            Some(Ok(answer)) => Ok(answer),
            Some(Err(err)) if err.kind == ErrorKind::Disconnected => Err(hung_up()),
            Some(Err(err)) => {
                // Where the error comes from is no news to a caller.
                Err(failed(err.extra.trim_start_matches("remote exception: ")))
            }
            None => Err(failed(format!(
                "no answer within {:?}; the run will not do it any more, unless it has begun",
                self.longest_wait
            ))),
        }
    }

    /// Checks a checkpoint, and remembers it for the next one.
    fn see(&mut self, from: rfc9162_checkpoint_note::Reader<'_>) -> Result<Signed, Error> {
        let now = self.check(from)?;
        if self.trusted.is_empty() {
            self.trusted.clone_from(&now.signers);
        }
        self.seen = Some(now.tree.clone());
        Ok(now)
    }

    /// Checks a checkpoint by itself and against the last one.
    fn check(&self, from: rfc9162_checkpoint_note::Reader<'_>) -> Result<Signed, Error> {
        let now = signed(from, &self.trusted)?;
        if let Some(before) = &self.seen {
            let tree = &now.tree;
            if tree.origin != before.origin
                || tree.size < before.size
                || tree.size == before.size && tree.root != before.root
            {
                return Err(shrunk());
            }
        }
        Ok(now)
    }
}

fn failed(why: impl fmt::Display) -> Error {
    Error::message(format!("steering: {why}"))
}

fn hung_up() -> Error {
    failed("the run has closed the connection")
}

fn shrunk() -> Error {
    failed("the log of the run is not the one before with entries added")
}

#[cfg(test)]
mod tests {
    use super::{Client, Outcome};
    use crate::archive::{run_origin, Occasion, RunArchive, RunInputs, Signer};
    use crate::canonical;
    use crate::change::apply_change;
    use crate::edit::EditOrigin;
    use crate::input::assign_key;
    use crate::provenance_capnp::runtime_control::apply_patch_results;
    use crate::resolve::{Profile, Resolution, Resolver};
    use crate::steer::answer::{self, Answer};
    use crate::steer::scratch::Scratch;
    use crate::steer::server::{Server, View};
    use crate::value::ParamValue;
    use crate::wire::{finished, patch_message};
    use capnp::message::Builder;
    use ed25519_dalek::SigningKey;
    use std::path::Path;
    use std::sync::Arc;
    use std::thread;
    use std::time::Duration;

    const RUN: &str = "0b7c1f7e-2f0a-4a52-9f53-6f2c5a1f0c11";
    const MOVE: &str = "optimizer.maxAtomMoveAngstrom";
    const UNSIGNED: &str = "rfc9162 log: tiles: signature: no trusted key signed the note";
    const REWRITTEN: &str = "steering: the log of the run is not the one before with entries added";

    fn signer(seed: u8) -> Signer {
        let origin = run_origin(RUN).expect("origin");
        Signer::new(&origin, SigningKey::from_bytes(&[seed; 32])).expect("signer")
    }

    /// A run that nobody computes.
    struct Run {
        parameters: Resolution,
        archive: RunArchive,
    }

    impl Run {
        fn begin(dir: &Path, seed: u8) -> Self {
            let resolver = Resolver::new(Profile::RgconfCanonical);
            let parameters = resolver.resolve().expect("parameters");
            let inputs = RunInputs::new(RUN);
            let archive = RunArchive::begin(dir, &inputs, &parameters, signer(seed));
            Self {
                archive: archive.expect("archive"),
                parameters,
            }
        }

        fn change(&mut self, far: f64) {
            let hit = assign_key(MOVE, ParamValue::Float(far), "patch", 1).expect(MOVE);
            let edits = apply_change(&mut self.parameters, &[hit], EditOrigin::RpcControl);
            let edits = edits.expect("a change");
            let recorded = self.archive.record(&edits, &Occasion::default());
            recorded.expect("a record");
        }

        /// The answer to a patch that makes this change.
        fn changed(&mut self, far: f64) -> Answer {
            let before = self.archive.note().clone();
            self.change(far);
            answer::applied(&self.archive, &before)
        }

        fn view(&self) -> View {
            View {
                position: Default::default(),
                paused: false,
                snapshot: answer::snapshot(&self.parameters, &self.archive).map(Arc::new),
            }
        }
    }

    fn refusal<T>(answer: Result<T, crate::Error>) -> String {
        answer.err().expect("a refusal").to_string()
    }

    #[test]
    fn a_log_that_was_rewritten_is_noticed() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let mut run = Run::begin(&dir.join("run"), 1);
        let server = Server::start(&path, run.view()).expect("server");
        let show = |view: View| server.show(|shown| *shown = view);
        let mut client = Client::connect(&path, &[]).expect("a connection");
        client.snapshot().expect("the start");
        let start = run.view();
        run.change(0.1);
        show(run.view());
        client.snapshot().expect("a longer log");

        show(start);
        assert_eq!(refusal(client.snapshot()), REWRITTEN, "a shorter log");
        let mut other = Run::begin(&dir.join("other"), 1);
        other.change(0.3);
        assert_eq!(
            other.archive.note().text.lines().nth(1),
            run.archive.note().text.lines().nth(1),
            "the logs have the same length"
        );
        show(other.view());
        assert_eq!(refusal(client.snapshot()), REWRITTEN, "another log");
        show(run.view());
        client.snapshot().expect("the log as it was");
    }

    #[test]
    fn a_checkpoint_needs_the_signature_of_a_trusted_key() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let [first, second] = [1, 2].map(|seed| Run::begin(&dir.join(format!("run-{seed}")), seed));
        let server = Server::start(&path, first.view()).expect("server");
        let connect = |trusted: &[_]| Client::connect(&path, trusted).expect("a connection");
        let mut knows = connect(&[signer(1).verifier()]);
        let mut knows_another = connect(&[signer(2).verifier()]);
        let mut knows_none = connect(&[]);
        knows.snapshot().expect("its key");
        assert_eq!(refusal(knows_another.snapshot()), UNSIGNED);
        assert_eq!(
            knows_none.snapshot().expect("any key").signers,
            [signer(1).verifier()]
        );
        // From then on it is the only one.
        server.show(|shown| *shown = second.view());
        assert_eq!(refusal(knows_none.snapshot()), UNSIGNED);
    }

    #[test]
    fn an_answer_has_to_prove_the_change() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let mut run = Run::begin(&dir.join("run"), 1);
        let mut other = Run::begin(&dir.join("other"), 1);
        let mut server = Server::start(&path, run.view()).expect("server");
        let mut client = Client::connect(&path, &[]).expect("a connection");
        let patch = patch_message("patch", &[(MOVE.into(), ParamValue::Float(0.1))]);
        let patch = patch.expect("patch");
        let mut apply = |answer: Answer| {
            let requests = &mut server.requests;
            thread::scope(|scope| {
                scope.spawn(move || {
                    let request = requests.recv_timeout(Duration::from_secs(60));
                    let reply = request.expect("a request").reply;
                    reply.send(answer).expect("the caller");
                });
                client.apply(&patch, "", "", 0)
            })
        };

        let applied = |outcome: Outcome| match outcome {
            Outcome::Applied(edits) => edits,
            Outcome::Refused(why) => panic!("{why}"),
        };
        let edits = applied(apply(run.changed(0.1)).expect("an answer"));
        assert_eq!(edits[0].next, ParamValue::Float(0.1));

        // Another log, with the same length before the change.
        other.change(0.3);
        assert_eq!(refusal(apply(other.changed(0.1))), REWRITTEN);

        // The right log, but a change that it has in other words.
        let honest = run.changed(0.2).expect("an answer");
        let honest = canonical::read(&honest).expect("a message");
        let honest: apply_patch_results::Reader<'_> = honest.get_root().expect("results");
        let mut message = Builder::new_default();
        message.set_root(honest).expect("results");
        let answer: apply_patch_results::Builder<'_> = message.get_root().expect("results");
        let edits = answer.get_applied_edits().expect("edits");
        edits.get(0).set_reason("nobody asked for this");
        assert_eq!(
            refusal(apply(finished(&message))),
            "run archive: entry 6 of its log is not what the message says"
        );

        // What was wrong does not count for what comes after it.
        let edits = applied(apply(run.changed(0.4)).expect("an answer"));
        assert_eq!(edits[0].next, ParamValue::Float(0.4));
    }
}
