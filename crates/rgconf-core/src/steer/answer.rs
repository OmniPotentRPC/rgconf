// Copyright 2023--present rgconf developers

//! The answers of a run, each as the results of its call.
//!
//! The thread of the program writes them, because it has the run and its log. They go
//! to the thread at the socket as bytes.

use crate::archive::message::{consistency, put_edits, Entry};
use crate::archive::{Note, Position, RunArchive};
use crate::catalog::catalog;
use crate::error::Error;
use crate::provenance::{each_entry, reader_at, tiles_error};
use crate::provenance_capnp::runtime_control::{
    apply_patch_results, checkpoint_now_results, get_snapshot_results, pause_at_next_step_results,
    resume_results,
};
use crate::resolve::Resolution;
use crate::wire::records::{put_consistency, put_note, put_resolved};
use crate::wire::{config_message, finished};
use capnp::message::Builder;
use rfc9162_tiles::Checkpoint;

/// The answer to a call, or why the run cannot give one.
pub(super) type Answer = Result<Vec<u8>, Error>;

/// The parameters and the latest checkpoint. The thread at the socket adds how far the
/// run is.
pub(super) fn snapshot(run: &Resolution, archive: &RunArchive) -> Answer {
    let cat = catalog()?;
    let config = config_message(run)?;
    let mut message = Builder::new_default();
    let mut to: get_snapshot_results::Builder<'_> = message.init_root();
    let note = to.reborrow().init_checkpoint_note();
    put_note(note, archive.note(), &[archive.key()])?;
    to.set_rgconf_bytes(&config.bytes);
    let mut others = to.init_other_params(config.unplaced.len() as u32);
    for (index, key) in (0..).zip(&config.unplaced) {
        put_resolved(others.reborrow().get(index), cat, run, run.require(key)?)?;
    }
    finished(&message)
}

/// The changes that the log has behind the checkpoint `before`.
pub(super) fn applied(archive: &RunArchive, before: &Note) -> Answer {
    let tree = |note: &Note| Checkpoint::parse(&note.text).map_err(tiles_error);
    let (old, new) = (tree(before)?, tree(archive.note())?);
    let log = reader_at(archive.pack(), new.size, new.root)?;
    let (mut edits, mut seals) = (Vec::new(), Vec::new());
    each_entry(&log, old.size, |index, entry| {
        match Entry::read(log.store(), index, entry)? {
            Entry::Record(_, edit) => edits.push(edit),
            Entry::Seal(seal) => seals.push(seal),
        }
        Ok(())
    })?;
    let mut message = Builder::new_default();
    let mut to: apply_patch_results::Builder<'_> = message.init_root();
    to.set_accepted(true);
    let note = to.reborrow().init_new_checkpoint_note();
    put_note(note, archive.note(), &[archive.key()])?;
    let proof = to.reborrow().init_consistency_from_previous();
    put_consistency(proof, &old, &new, &consistency(&log, old.size)?);
    let list = to.init_applied_edits(edits.len() as u32);
    put_edits(&log, &edits, &seals, list)?;
    finished(&message)
}

pub(super) fn refused(why: &Error) -> Answer {
    let mut message = Builder::new_default();
    let mut to: apply_patch_results::Builder<'_> = message.init_root();
    to.set_message(why.to_string());
    finished(&message)
}

pub(super) fn paused(at: Position, archive: &RunArchive) -> Answer {
    let mut message = Builder::new_default();
    let mut to: pause_at_next_step_results::Builder<'_> = message.init_root();
    to.set_paused_iteration(at.outer_iteration);
    to.set_paused_inner_step(at.inner_step);
    to.set_paused_force_eval_count(at.force_evaluations);
    let note = to.init_checkpoint_note();
    put_note(note, archive.note(), &[archive.key()])?;
    finished(&message)
}

/// `held` says whether the run was paused.
pub(super) fn resumed(held: bool) -> Answer {
    let mut message = Builder::new_default();
    let mut to: resume_results::Builder<'_> = message.init_root();
    to.set_ok(held);
    finished(&message)
}

pub(super) fn checkpoint(written: Result<Note, Error>, archive: &RunArchive) -> Answer {
    let mut message = Builder::new_default();
    let mut to: checkpoint_now_results::Builder<'_> = message.init_root();
    match written {
        Ok(note) => {
            to.set_ok(true);
            put_note(to.init_checkpoint_note(), &note, &[archive.key()])?;
        }
        Err(err) => to.set_message(err.to_string()),
    }
    finished(&message)
}
