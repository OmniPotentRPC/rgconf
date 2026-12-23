// Copyright 2023--present rgconf developers

//! What both ends of the socket need.

use capnp::message::ReaderOptions;
use capnp::Word;
use capnp_rpc::rpc_twoparty_capnp::Side;
use capnp_rpc::{twoparty, VatNetwork};
use futures::io::{AsyncReadExt, BufReader, BufWriter};
use std::io;
use tokio::net::UnixStream;
use tokio::runtime::{Builder, Runtime};
use tokio_util::compat::TokioAsyncReadCompatExt;

/// How many bytes a patch may have, together with the name and the reason of the caller.
pub(super) const LONGEST_PATCH: usize = 1 << 20;

/// How many words a run takes in one message. A patch is the longest thing that a caller
/// has to say, and there is something around it.
pub(super) const LONGEST_MESSAGE: usize = 2 * LONGEST_PATCH / size_of::<Word>();

/// A runtime that works in the thread that waits for it.
pub(super) fn runtime() -> io::Result<Runtime> {
    Builder::new_current_thread()
        .enable_io()
        .enable_time()
        .build()
}

/// The user at the other end of a connection, as the system knows it.
pub(super) fn peer(stream: &UnixStream) -> io::Result<u32> {
    Ok(stream.peer_cred()?.uid())
}

/// The user that this program runs as, in the terms of [`peer`].
pub(super) fn user() -> io::Result<u32> {
    let (end, _other) = UnixStream::pair()?;
    peer(&end)
}

/// The messages of a connection. `side` is this end of it.
pub(super) fn network(stream: UnixStream, side: Side) -> Box<dyn VatNetwork<Side>> {
    let (from, to) = stream.compat().split();
    let mut limits = ReaderOptions::new();
    if side == Side::Server {
        // A message that is only announced gets all of its room at once.
        limits.traversal_limit_in_words(Some(LONGEST_MESSAGE));
    }
    Box::new(twoparty::VatNetwork::new(
        BufReader::new(from),
        BufWriter::new(to),
        side,
        limits,
    ))
}
