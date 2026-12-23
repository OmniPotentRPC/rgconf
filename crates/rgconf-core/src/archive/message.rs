// Copyright 2023--present rgconf developers

//! The message of an archive, made from the log of its run.
//!
//! The log has the record. This message says the same in one piece, with the proof
//! that each part of it is in the log. It depends on the log and the two
//! checkpoints alone, so whoever has them can make it again.

use crate::canonical::{self, framed};
use crate::error::Error;
use crate::provenance::{
    each_entry, log_error, message_bytes, reader_at, record_of, tiles_error, MessageRecord,
};
use crate::provenance_capnp::{
    artifact_record, hydrated_run_archive, param_edit, rfc9162_inclusion_proof, sbom_manifest,
};
use crate::wire::finished;
use crate::wire::records::{put_consistency, put_hashes, put_note};
use capnp::message::{self, Builder};
use capnp::serialize::OwnedSegments;
use capnp::struct_list;
use capnp::traits::HasTypeId;
use rfc9162_log::store::{Logged, MANIFEST_MAGIC};
use rfc9162_tiles::{Checkpoint, Hash, Note, Reader, TileStore, Verifier};
use std::ops::RangeInclusive;

/// The kinds of records in the log of a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// The archive message as it is when the run starts.
    Run,
    Sbom,
    Artifact,
    Edit,
}

impl Kind {
    const ALL: [Self; 4] = [Self::Run, Self::Sbom, Self::Artifact, Self::Edit];

    fn name(self) -> &'static str {
        match self {
            Self::Run => "run",
            Self::Sbom => "sbom",
            Self::Artifact => "artifact",
            Self::Edit => "edit",
        }
    }

    fn type_id(self) -> u64 {
        match self {
            Self::Run => hydrated_run_archive::Reader::TYPE_ID,
            Self::Sbom => sbom_manifest::Reader::TYPE_ID,
            Self::Artifact => artifact_record::Reader::TYPE_ID,
            Self::Edit => param_edit::Reader::TYPE_ID,
        }
    }

    /// The record of a message of this kind in canonical form.
    pub(super) fn record(self, key: &str, canonical: &[u8]) -> Vec<u8> {
        message_bytes(self.name(), key, self.type_id(), canonical)
    }
}

/// A record in the log.
pub(crate) struct Leaf {
    index: u64,
    hash: Hash,
    message: message::Reader<OwnedSegments>,
}

/// The manifest of a sealed run of entries.
pub(crate) struct Seal {
    index: u64,
    entries: RangeInclusive<u64>,
}

/// An entry in the log of a run.
pub(crate) enum Entry {
    Record(Kind, Leaf),
    Seal(Seal),
}

impl Entry {
    pub(crate) fn read<S: TileStore>(store: &S, index: u64, entry: Vec<u8>) -> Result<Self, Error> {
        if entry.starts_with(MANIFEST_MAGIC) {
            let logged = Logged::decode(&entry, index, true).map_err(log_error)?;
            let entries = logged.run.entries;
            return Ok(Self::Seal(Seal { index, entries }));
        }
        let hash = rfc9162::leaf_hash(&entry);
        let record = record_of(store, index, entry)?;
        let parts = MessageRecord::parse(&record);
        let kind = parts.as_ref().and_then(|parts| {
            Kind::ALL
                .into_iter()
                .find(|kind| kind.name() == parts.kind && kind.type_id() == parts.type_id)
        });
        let (Some(parts), Some(kind)) = (parts, kind) else {
            return Err(Error::message(format!(
                "run archive: entry {index} of the log is not a record of a run"
            )));
        };
        let message = canonical::read(&framed(parts.canonical)?)?;
        let leaf = Leaf {
            index,
            hash,
            message,
        };
        Ok(Self::Record(kind, leaf))
    }
}

/// Everything that the log of a run has up to one of its checkpoints.
struct Records {
    run: Leaf,
    sbom: Leaf,
    artifacts: Vec<Leaf>,
    edits: Vec<Leaf>,
    seals: Vec<Seal>,
}

impl Records {
    fn read<S: TileStore>(reader: &Reader<S>) -> Result<Self, Error> {
        let (mut run, mut sbom) = (None, None);
        let (mut artifacts, mut edits, mut seals) = (Vec::new(), Vec::new(), Vec::new());
        each_entry(reader, 0, |index, entry| {
            let (kind, leaf) = match Entry::read(reader.store(), index, entry)? {
                Entry::Record(kind, leaf) => (kind, leaf),
                Entry::Seal(seal) => {
                    seals.push(seal);
                    return Ok(());
                }
            };
            match (index, kind) {
                (0, Kind::Run) => run = Some(leaf),
                (1, Kind::Sbom) => sbom = Some(leaf),
                (2.., Kind::Artifact) => artifacts.push(leaf),
                (2.., Kind::Edit) => edits.push(leaf),
                _ => {
                    return Err(Error::message(format!(
                        "run archive: entry {index} of the log is a record of the kind `{}`, \
                         which does not belong there",
                        kind.name()
                    )))
                }
            }
            Ok(())
        })?;
        let (Some(run), Some(sbom)) = (run, sbom) else {
            return Err(Error::message(
                "run archive: the log does not start with the record of a run and its software",
            ));
        };
        Ok(Self {
            run,
            sbom,
            artifacts,
            edits,
            seals,
        })
    }
}

/// The message of the run whose log is in `store`: what the log has at the
/// checkpoint `last`, and the proof that it only grew since the checkpoint `first`.
pub(super) fn archive_message<S: TileStore>(
    store: S,
    first: &Note,
    last: &Note,
    keys: &[Verifier],
) -> Result<Vec<u8>, Error> {
    let old = Checkpoint::parse(&first.text).map_err(tiles_error)?;
    let new = Checkpoint::parse(&last.text).map_err(tiles_error)?;
    let reader = reader_at(store, new.size, new.root)?;
    let growth = consistency(&reader, old.size)?;
    let records = Records::read(&reader)?;

    let mut message = Builder::new_default();
    message.set_root(root::<hydrated_run_archive::Owned>(&records.run)?)?;
    let mut to: hydrated_run_archive::Builder<'_> = message.get_root()?;
    put_note(to.reborrow().init_init_checkpoint_note(), first, keys)?;
    put_note(to.reborrow().init_final_checkpoint_note(), last, keys)?;
    let proof = to.reborrow().init_init_to_final_consistency();
    put_consistency(proof, &old, &new, &growth);
    let prove = |leaf: &Leaf, to: rfc9162_inclusion_proof::Builder<'_>| {
        put_proof(&reader, leaf, &records.seals, to)
    };
    prove(&records.run, to.reborrow().init_resolved_config_proof())?;

    to.set_sbom(root::<sbom_manifest::Owned>(&records.sbom)?)?;
    let mut sbom = to.reborrow().get_sbom()?;
    prove(&records.sbom, sbom.reborrow().init_inclusion_proof())?;
    let mut list = sbom.init_artifacts(records.artifacts.len() as u32);
    for (at, leaf) in (0..).zip(&records.artifacts) {
        list.set_with_caveats(at, root::<artifact_record::Owned>(leaf)?)?;
        prove(leaf, list.reborrow().get(at).init_inclusion_proof())?;
    }
    let list = to.init_edit_log(records.edits.len() as u32);
    put_edits(&reader, &records.edits, &records.seals, list)?;
    finished(&message)
}

/// Writes edits, each with the proof that the tree of `reader` has it.
pub(crate) fn put_edits<S: TileStore>(
    reader: &Reader<S>,
    edits: &[Leaf],
    seals: &[Seal],
    mut to: struct_list::Builder<'_, param_edit::Owned>,
) -> Result<(), Error> {
    for (at, leaf) in (0..).zip(edits) {
        to.set_with_caveats(at, root::<param_edit::Owned>(leaf)?)?;
        let proof = to.reborrow().get(at).init_inclusion_proof();
        put_proof(reader, leaf, seals, proof)?;
    }
    Ok(())
}

fn root<T: capnp::traits::Owned>(leaf: &Leaf) -> Result<T::Reader<'_>, Error> {
    Ok(leaf.message.get_root()?)
}

/// The proof that the tree of `reader` only appended to its first `old` entries.
pub(crate) fn consistency<S: TileStore>(reader: &Reader<S>, old: u64) -> Result<Vec<Hash>, Error> {
    let proof = reader.consistency(old).map_err(tiles_error)?;
    proof.ok_or_else(|| {
        Error::message(format!(
            "run archive: a log of {} entries does not extend one of {old}",
            reader.size()
        ))
    })
}

/// Writes the proof that a record is in the tree of `reader`, and that the manifest
/// of the sealed run which has it is.
fn put_proof<S: TileStore>(
    reader: &Reader<S>,
    leaf: &Leaf,
    seals: &[Seal],
    mut to: rfc9162_inclusion_proof::Builder<'_>,
) -> Result<(), Error> {
    let inclusion = |index: u64| {
        let path = reader.inclusion(index).map_err(tiles_error)?;
        path.ok_or_else(|| Error::message(format!("run archive: the log has no entry {index}")))
    };
    let path = inclusion(leaf.index)?;
    to.set_index(leaf.index);
    to.set_tree_size(reader.size());
    to.set_leaf_hash(&leaf.hash);
    put_hashes(to.reborrow().init_path(path.len() as u32), &path);
    if let Some(seal) = seals.iter().find(|seal| seal.entries.contains(&leaf.index)) {
        let path = inclusion(seal.index)?;
        to.reborrow()
            .init_run_manifest_index()
            .set_value(seal.index);
        put_hashes(to.init_run_manifest_path(path.len() as u32), &path);
    }
    Ok(())
}
