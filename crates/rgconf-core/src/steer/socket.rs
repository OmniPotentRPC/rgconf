// Copyright 2023--present rgconf developers

//! What both ends of the socket need.

use capnp::message::ReaderOptions;
use capnp_rpc::rpc_twoparty_capnp::Side;
use capnp_rpc::{twoparty, VatNetwork};
use futures::io::{AsyncReadExt, BufReader, BufWriter};
use std::io;
use tokio::net::UnixStream;
use tokio::runtime::{Builder, Runtime};
use tokio_util::compat::TokioAsyncReadCompatExt;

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
    Box::new(twoparty::VatNetwork::new(
        BufReader::new(from),
        BufWriter::new(to),
        side,
        ReaderOptions::new(),
    ))
}
