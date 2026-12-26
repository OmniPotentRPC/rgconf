// Copyright 2023--present rgconf developers

//! The end of the socket that a run has.
//!
//! One thread listens and has all connections. It answers a snapshot from the [`View`]
//! that the program leaves here, so also in the middle of a long step. Everything else
//! it passes on to the program, and waits for the answer.

use super::answer::Answer;
use super::socket::{network, peer, runtime, user};
use crate::archive::Position;
use crate::canonical;
use crate::error::Error;
use crate::provenance_capnp::runtime_control::{
    self, ApplyPatchParams, ApplyPatchResults, CheckpointNowParams, CheckpointNowResults,
    GetSnapshotParams, GetSnapshotResults, PauseAtNextStepParams, PauseAtNextStepResults,
    ResumeParams, ResumeResults,
};
use crate::wire::text;
use capnp::capability::{Promise, Results};
use capnp::traits::Owned;
use capnp_rpc::rpc_twoparty_capnp::Side;
use capnp_rpc::{pry, RpcSystem};
use futures::future::{join, join_all, select, Either};
use futures::FutureExt;
use std::convert::Infallible;
use std::fs::{self, Metadata};
use std::io;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::os::unix::net::{UnixListener as StdListener, UnixStream as StdStream};
use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::mpsc::{self as std_mpsc, TrySendError};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;
use tokio::net::{UnixListener, UnixStream};
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{self, LocalSet};
use tokio::time::{sleep, timeout};

/// How long the thread waits before it listens again when a connection could not be
/// taken, for example because the program has too many files open.
const RETRY: Duration = Duration::from_millis(100);

/// How long the end of a run waits for callers that do not read their answers.
const LAST_ANSWERS: Duration = Duration::from_secs(2);

/// How many callers can be connected at once.
const MOST_CALLERS: usize = 64;

/// How many requests can wait for the program at once.
pub(super) const MOST_WAITING: usize = 64;

/// What only the program can do.
pub(super) enum Ask {
    Patch(Patch),
    Pause,
    Resume,
    Checkpoint(PathBuf),
}

/// The changes that a caller wants, as an `RgConfPatch` message.
pub(super) struct Patch {
    pub message: Vec<u8>,
    pub actor: String,
    pub reason: String,
    /// The iteration at whose boundary they are due.
    pub at: u64,
}

/// Where the answer to a request goes. Dropping it says that the run takes no
/// requests any more.
pub(super) type Reply = oneshot::Sender<Answer>;

pub(super) struct Request {
    pub ask: Ask,
    pub reply: Reply,
}

/// What can be seen of the run at any time.
#[derive(Clone)]
pub(super) struct View {
    pub position: Position,
    pub paused: bool,
    /// The parameters and the latest checkpoint, as the results of a call.
    pub snapshot: Result<Arc<Vec<u8>>, Error>,
}

/// The socket of a run and the thread that listens there.
pub(super) struct Server {
    // The order matters when this is dropped. A request that nobody has looked at is
    // refused. The file goes while the thread still has the socket open, because no other
    // file can have got its number before. Then the thread gives the last answers and stops.
    pub requests: std_mpsc::Receiver<Request>,
    socket: Socket,
    view: watch::Sender<View>,
    _thread: Listening,
}

impl Server {
    /// Listens at `path` from when this returns.
    pub fn start(path: &Path, view: View) -> io::Result<Self> {
        let runtime = runtime()?;
        let entered = runtime.enter();
        let owner = user()?;
        let (socket, listener) = Socket::bind(path, owner)?;
        let listener = UnixListener::from_std(listener)?;
        drop(entered);
        let (to_program, requests) = std_mpsc::sync_channel(MOST_WAITING);
        let (view, seen) = watch::channel(view);
        Ok(Self {
            requests,
            socket,
            view,
            _thread: Listening::start(runtime, listener, owner, to_program, seen)?,
        })
    }

    pub fn path(&self) -> &Path {
        &self.socket.path
    }

    /// Changes what can be seen of the run.
    pub fn show(&self, change: impl FnOnce(&mut View)) {
        self.view.send_modify(change);
    }
}

/// The socket in the file system.
struct Socket {
    path: PathBuf,
    /// The file system and the number of the file in it.
    file: (u64, u64),
}

impl Socket {
    /// Makes a socket that only `owner` can connect to. One that is there already is
    /// replaced only when an earlier run of the same user has left it behind.
    fn bind(path: &Path, owner: u32) -> io::Result<(Self, StdListener)> {
        let listener = match StdListener::bind(path) {
            Err(err) if err.kind() == io::ErrorKind::AddrInUse && left_behind(path, owner)? => {
                fs::remove_file(path)?;
                StdListener::bind(path)?
            }
            bound => bound?,
        };
        let socket = Self {
            path: path.to_path_buf(),
            file: number(&path.symlink_metadata()?),
        };
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        Ok((socket, listener))
    }
}

impl Drop for Socket {
    fn drop(&mut self) {
        // Somebody may have put another file there.
        let found = self.path.symlink_metadata();
        if found.is_ok_and(|found| number(&found) == self.file) {
            let _ = fs::remove_file(&self.path);
        }
    }
}

fn number(file: &Metadata) -> (u64, u64) {
    (file.dev(), file.ino())
}

/// Whether a file is a socket of `owner` where nobody listens.
fn left_behind(path: &Path, owner: u32) -> io::Result<bool> {
    let found = path.symlink_metadata()?;
    if !found.file_type().is_socket() || found.uid() != owner {
        return Ok(false);
    }
    let nobody = |err: io::Error| err.kind() == io::ErrorKind::ConnectionRefused;
    Ok(StdStream::connect(path).is_err_and(nobody))
}

/// The thread at the socket. Dropping this stops it, after the last answers.
struct Listening {
    stop: Option<oneshot::Sender<Infallible>>,
    thread: Option<JoinHandle<()>>,
}

impl Listening {
    fn start(
        runtime: Runtime,
        listener: UnixListener,
        owner: u32,
        requests: std_mpsc::SyncSender<Request>,
        view: watch::Receiver<View>,
    ) -> io::Result<Self> {
        let (stop, over) = oneshot::channel();
        let thread = thread::Builder::new().name("rgconf-steer".into());
        let thread = thread.spawn(move || {
            let connections = listen(listener, owner, requests, view, over);
            LocalSet::new().block_on(&runtime, connections);
        })?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        self.stop = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// Serves the connections of `owner` until the run is over.
async fn listen(
    listener: UnixListener,
    owner: u32,
    requests: std_mpsc::SyncSender<Request>,
    view: watch::Receiver<View>,
    mut over: oneshot::Receiver<Infallible>,
) {
    // Nothing is ever sent here. Each open call has a sender, so the channel is closed
    // when the last one has its answer.
    let (open, mut all_answered) = mpsc::channel(1);
    let control = Control {
        requests,
        view,
        open: open.downgrade(),
    };
    let mut connections: Vec<Connection> = Vec::new();
    loop {
        let accepted = match select(pin!(listener.accept()), &mut over).await {
            Either::Left((accepted, _)) => accepted,
            Either::Right(_) => break,
        };
        connections.retain(|connection| !connection.system.is_finished());
        match accepted {
            Ok((stream, _)) => {
                let is_owner = peer(&stream).is_ok_and(|user| user == owner);
                if is_owner && connections.len() < MOST_CALLERS {
                    connections.push(Connection::serve(stream, control.clone()));
                }
            }
            Err(_) => sleep(RETRY).await,
        }
    }
    drop((listener, open));
    let last_answers = async {
        let _: Option<Infallible> = all_answered.recv().await;
        // A connection that has just been accepted has to start before it can end.
        task::yield_now().await;
        join_all(connections.into_iter().map(Connection::close)).await;
    };
    let _ = timeout(LAST_ANSWERS, last_answers).await;
}

/// The connection of a caller, which has a task of its own.
struct Connection {
    system: task::JoinHandle<()>,
    stop: oneshot::Sender<Infallible>,
}

impl Connection {
    fn serve(stream: UnixStream, control: Control) -> Self {
        let control: runtime_control::Client = capnp_rpc::new_client(control);
        let system = RpcSystem::new(network(stream, Side::Server), Some(control.client));
        let disconnector = system.get_disconnector();
        let (stop, over) = oneshot::channel();
        // `RpcSystem` panics at some messages that make no sense.
        let system = AssertUnwindSafe(system).catch_unwind();
        let system = task::spawn_local(async move {
            match select(system, over).await {
                // A caller that goes away is not a failure of the run.
                Either::Left((Ok(_), _)) => {}
                Either::Left((Err(_), _)) => {
                    // The calls that are open keep the connection, until this ends them.
                    let _ = disconnector.now_or_never();
                }
                Either::Right((_, system)) => {
                    let _ = join(disconnector, system).await;
                }
            }
        });
        Self { system, stop }
    }

    /// Ends the connection behind everything that has been said on it.
    async fn close(self) {
        drop(self.stop);
        let _ = self.system.await;
    }
}

/// `RuntimeControl` as one connection has it.
#[derive(Clone)]
struct Control {
    requests: std_mpsc::SyncSender<Request>,
    view: watch::Receiver<View>,
    open: mpsc::WeakSender<Infallible>,
}

impl Control {
    /// Passes a request on to the program, and its answer back. When the caller takes
    /// the call back or goes away, the future is dropped, and with it the end where the
    /// program would leave the answer.
    fn ask<T: Owned + 'static>(
        &self,
        ask: Ask,
        mut results: Results<T>,
    ) -> Promise<(), capnp::Error> {
        let open = self.open.upgrade();
        let (reply, answer) = oneshot::channel();
        // A program that takes no requests any more drops this one with its reply.
        if let Err(TrySendError::Full(_)) = self.requests.try_send(Request { ask, reply }) {
            let why = format!("{MOST_WAITING} requests wait for the run already");
            return Promise::err(capnp::Error::overloaded(why));
        }
        Promise::from_future(async move {
            let answer = answer.await.map_err(|_| {
                capnp::Error::failed("the run takes no requests any more".to_string())
            })?;
            put(&answer.map_err(failed)?, &mut results)?;
            drop(open);
            Ok(())
        })
    }
}

impl runtime_control::Server for Control {
    fn get_snapshot(
        &mut self,
        _: GetSnapshotParams,
        mut results: GetSnapshotResults,
    ) -> Promise<(), capnp::Error> {
        let view = self.view.borrow().clone();
        let snapshot = pry!(view.snapshot.map_err(failed));
        pry!(put(&snapshot, &mut results));
        let mut to = results.get();
        to.set_outer_iteration(view.position.outer_iteration);
        to.set_inner_step(view.position.inner_step);
        to.set_force_eval_count(view.position.force_evaluations);
        to.set_paused(view.paused);
        Promise::ok(())
    }

    fn apply_patch(
        &mut self,
        params: ApplyPatchParams,
        results: ApplyPatchResults,
    ) -> Promise<(), capnp::Error> {
        let from = pry!(params.get());
        let patch = Patch {
            message: pry!(from.get_patch_bytes()).to_vec(),
            actor: pry!(text(from.get_actor())).to_string(),
            reason: pry!(text(from.get_reason())).to_string(),
            at: from.get_apply_at_iteration(),
        };
        self.ask(Ask::Patch(patch), results)
    }

    fn pause_at_next_step(
        &mut self,
        _: PauseAtNextStepParams,
        results: PauseAtNextStepResults,
    ) -> Promise<(), capnp::Error> {
        self.ask(Ask::Pause, results)
    }

    fn resume(&mut self, _: ResumeParams, results: ResumeResults) -> Promise<(), capnp::Error> {
        self.ask(Ask::Resume, results)
    }

    fn checkpoint_now(
        &mut self,
        params: CheckpointNowParams,
        results: CheckpointNowResults,
    ) -> Promise<(), capnp::Error> {
        let path = pry!(text(pry!(params.get()).get_path())).into();
        self.ask(Ask::Checkpoint(path), results)
    }
}

fn failed(err: Error) -> capnp::Error {
    capnp::Error::failed(err.to_string())
}

/// Copies results that were written elsewhere.
fn put<T: Owned>(answer: &[u8], results: &mut Results<T>) -> capnp::Result<()> {
    let message = canonical::read(answer).map_err(failed)?;
    results.set(message.get_root()?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{
        Listening, Request, Server, Socket, View, LAST_ANSWERS, MOST_CALLERS, MOST_WAITING,
    };
    use crate::archive::Position;
    use crate::error::Error;
    use crate::provenance_capnp::runtime_control;
    use crate::steer::answer;
    use crate::steer::client::Client;
    use crate::steer::scratch::Scratch;
    use crate::steer::socket::{runtime, user, LONGEST_MESSAGE};
    use capnp::message::{Builder, ReaderOptions};
    use capnp::serialize;
    use capnp::traits::HasTypeId;
    use capnp_rpc::rpc_capnp::{message, return_};
    use std::fs;
    use std::io::{self, Read, Write};
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::sync::mpsc;
    use std::thread;
    use std::time::{Duration, Instant};
    use tokio::sync::watch;

    /// How long a test waits for something that has to happen.
    const PATIENCE: Duration = Duration::from_secs(60);

    /// What a client gets that asks for a snapshot of [`view`].
    const NOTHING: &str = "steering: nothing to see yet";

    fn view() -> View {
        View {
            position: Position::default(),
            paused: false,
            snapshot: Err(Error::message("nothing to see yet")),
        }
    }

    fn owner() -> u32 {
        let runtime = runtime().expect("runtime");
        let _entered = runtime.enter();
        user().expect("user")
    }

    fn is_taken(path: &Path, owner: u32) -> bool {
        match Socket::bind(path, owner) {
            Ok(_) => false,
            Err(err) => {
                assert_eq!(err.kind(), io::ErrorKind::AddrInUse);
                true
            }
        }
    }

    /// A socket at `path` where `allowed` is served, without a program behind it.
    fn listening(path: &Path, allowed: u32) -> (Socket, Listening, mpsc::Receiver<Request>) {
        let (socket, listener) = Socket::bind(path, owner()).expect("socket");
        let runtime = runtime().expect("runtime");
        let entered = runtime.enter();
        let listener = tokio::net::UnixListener::from_std(listener).expect("listener");
        drop(entered);
        let (to_program, requests) = mpsc::sync_channel(MOST_WAITING);
        let (_, seen) = watch::channel(view());
        let thread = Listening::start(runtime, listener, allowed, to_program, seen);
        (socket, thread.expect("thread"), requests)
    }

    /// A connection that carries bytes and not calls.
    fn connection(path: &Path) -> UnixStream {
        let stream = UnixStream::connect(path).expect("a connection");
        if let Err(err) = stream.set_read_timeout(Some(PATIENCE)) {
            // macOS takes no limit when the run has hung up, and no read waits then.
            assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
        }
        stream
    }

    /// Why there is no snapshot. The run can hang up before the client has connected or
    /// after that.
    fn refusal(path: &Path) -> String {
        let answer = Client::connect(path, &[]).and_then(|mut client| client.snapshot());
        answer.expect_err("no snapshot").to_string()
    }

    /// Whether the run hangs up on somebody who says this.
    fn is_hung_up(path: &Path, saying: &[u8]) -> bool {
        let mut stream = connection(path);
        stream.write_all(saying).expect("a connection");
        let end = stream.read_to_end(&mut Vec::new());
        // It is a reset when the run has not read all of it.
        end.map_or_else(|err| err.kind() == io::ErrorKind::ConnectionReset, |_| true)
    }

    fn message(write: impl FnOnce(message::Builder<'_>)) -> Vec<u8> {
        let mut message = Builder::new_default();
        write(message.init_root());
        serialize::write_message_to_words(&message)
    }

    /// Asks for what the socket of a run has to offer.
    fn first_question() -> Vec<u8> {
        message(|message| message.init_bootstrap().set_question_id(0))
    }

    /// Asks the run to go on.
    fn resume(question: u32) -> Vec<u8> {
        message(|message| {
            let mut call = message.init_call();
            call.set_question_id(question);
            call.set_interface_id(runtime_control::Client::TYPE_ID);
            call.set_method_id(3);
            let target = call.reborrow().init_target();
            target.init_promised_answer().set_question_id(0);
            call.init_params();
        })
    }

    #[test]
    fn a_message_that_is_too_long_is_not_waited_for() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let _server = listening(&path, owner());
        // The number of segments less one, and the words in the only one.
        let words = u32::try_from(LONGEST_MESSAGE + 1).expect("a length");
        let announced = [0, words].map(u32::to_le_bytes).concat();
        assert!(is_hung_up(&path, &announced));
    }

    #[test]
    fn a_caller_too_many_is_hung_up() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let _server = listening(&path, owner());
        let silent: Vec<_> = (0..MOST_CALLERS).map(|_| connection(&path)).collect();
        assert!(is_hung_up(&path, &[]));
        drop(silent);
        // There is room again as soon as the run has noticed that they are gone.
        let begun = Instant::now();
        loop {
            if refusal(&path) == NOTHING {
                break;
            }
            assert!(begun.elapsed() < PATIENCE, "nobody gets an answer");
            thread::sleep(Duration::from_millis(1));
        }
    }

    #[test]
    fn what_makes_no_sense_ends_its_own_connection_only() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let (_socket, listening, _requests) = listening(&path, owner());
        let mut other = Client::connect(&path, &[]).expect("a connection");
        // The run has not asked anything.
        let answer = message(|message| message.init_return().set_answer_id(7));
        let in_a_call = [first_question(), resume(1), answer.clone()].concat();
        for nonsense in [b"GET / HTTP/1.1\r\n\r\n".to_vec(), answer, in_a_call] {
            assert!(is_hung_up(&path, &nonsense), "{nonsense:?}");
            let refusal = other.snapshot().expect_err("no snapshot");
            assert_eq!(refusal.to_string(), NOTHING);
        }
        // The end of the run does not wait for those connections.
        let begun = Instant::now();
        drop(listening);
        assert!(begun.elapsed() < LAST_ANSWERS, "{:?}", begun.elapsed());
    }

    #[test]
    fn a_request_too_many_is_refused_at_once() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let (_socket, _listening, requests) = listening(&path, owner());
        let mut stream = connection(&path);
        stream.write_all(&first_question()).expect("a question");
        let last = u32::try_from(MOST_WAITING + 1).expect("a number");
        for question in 1..=last {
            stream.write_all(&resume(question)).expect("a call");
        }
        // Nobody answers the others.
        let refusal = loop {
            let answer = serialize::read_message(&mut stream, ReaderOptions::new());
            let answer = answer.expect("an answer");
            let answer: message::Reader<'_> = answer.get_root().expect("a message");
            let Ok(message::Return(Ok(answer))) = answer.which() else {
                continue;
            };
            if answer.get_answer_id() == 0 {
                continue;
            }
            assert_eq!(answer.get_answer_id(), last);
            let Ok(return_::Exception(Ok(refusal))) = answer.which() else {
                panic!("the request was taken");
            };
            break refusal.get_reason().expect("a reason").to_string();
        };
        let expected = "64 requests wait for the run already";
        assert_eq!(refusal.expect("a text"), expected);
        assert_eq!(requests.try_iter().count(), MOST_WAITING);
    }

    #[test]
    fn another_user_gets_no_answer() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        for (allowed, expected) in [
            (owner(), NOTHING),
            (owner() + 1, "steering: the run has closed the connection"),
        ] {
            let _server = listening(&path, allowed);
            assert_eq!(refusal(&path), expected);
        }
    }

    #[test]
    fn an_answer_that_is_still_open_at_the_end_arrives() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let (_socket, listening, requests) = listening(&path, owner());
        thread::scope(|scope| {
            let caller = scope.spawn(|| {
                let client = Client::connect(&path, &[]);
                client.and_then(|mut client| client.resume())
            });
            let request = requests.recv_timeout(PATIENCE);
            let request = request.expect("a request");
            scope.spawn(move || drop(listening));
            thread::sleep(Duration::from_millis(50));
            let answer = answer::resumed(true);
            request.reply.send(answer).expect("the caller");
            assert_eq!(caller.join().expect("the caller"), Ok(true));
        });
    }

    #[test]
    fn a_socket_belongs_to_one_run_of_its_owner_and_goes_with_it() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let server = Server::start(&path, view()).expect("server");
        let mode = fs::metadata(&path).expect("socket").permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert!(is_taken(&path, owner()));
        drop(server);
        assert!(!path.exists());
    }

    #[test]
    fn only_a_socket_that_a_dead_run_has_left_is_replaced() {
        let dir = Scratch::new();
        let (path, file) = (dir.join("run.sock"), dir.join("results"));
        // A listener of the standard library leaves its file behind.
        drop(UnixListener::bind(&path).expect("socket"));
        assert!(path.exists());
        assert!(is_taken(&path, owner() + 1));
        assert!(!is_taken(&path, owner()));

        fs::write(&file, "energies").expect("file");
        assert!(is_taken(&file, owner()));
        assert_eq!(fs::read(&file).expect("file"), b"energies");
    }

    #[test]
    fn a_file_that_has_taken_the_place_of_the_socket_stays() {
        let dir = Scratch::new();
        let path = dir.join("run.sock");
        let server = Server::start(&path, view()).expect("server");
        fs::remove_file(&path).expect("socket");
        fs::write(&path, "energies").expect("file");
        drop(server);
        assert_eq!(fs::read(&path).expect("file"), b"energies");
    }
}
