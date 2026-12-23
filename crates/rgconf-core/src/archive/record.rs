// Copyright 2023--present rgconf developers

//! Reading an archive back, and checking it.

use super::message::{archive_message, consistency, Kind};
use super::sbom::{named_blobs, sha256};
use super::{at, copy_hashing, external_path, run_origin, Position, MESSAGE, VERSION};
use crate::canonical::{self, canonicalize, framed};
use crate::common_capnp::opt_u_int64;
use crate::error::Error;
use crate::input::{assign_key, is_extension_key, Assignment};
use crate::provenance::{entry_of, read_blob, reader_at, store_error, tiles_error};
use crate::provenance_capnp::{
    artifact_record, hydrated_run_archive, param_edit, rfc9162_checkpoint_note,
    rfc9162_consistency_proof, rfc9162_inclusion_proof, sbom_manifest, ArtifactRole, EditOrigin,
    StateTransitionAction, ValueStatus,
};
use crate::redact::is_secret_key;
use crate::resolve::Profile;
use crate::value::ParamValue;
use crate::wire::{fields_mut, name, take_value, text};
use capnp::message::Builder;
use capnp::serialize::write_message_to_words;
use capnp::traits::Owned;
use capnp::{data_list, dynamic_value};
use rfc9162_tiles::checkpoint::{verify_checkpoint, verify_cosignatures};
use rfc9162_tiles::layout::CHECKPOINT;
use rfc9162_tiles::{Checkpoint, Hash, Note, PackStore, TileStore, Verifier};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::File;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

/// The first entries of a log: the run, its software, and behind the artifacts the
/// manifest that seals them.
const FIRST_ARTIFACT: u64 = 2;

/// What the archive of a run says, read and checked.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct RunRecord {
    pub run_uuid: String,
    /// When the run started, in UTC, as `2026-12-22T22:36:13Z`.
    pub created_at: String,
    pub profile: Profile,
    /// The checkpoint of the run that this one continued.
    pub parent: Option<Note>,
    /// The checkpoint of the log when the run started.
    pub start: Note,
    /// The checkpoint that the archive was written at.
    pub checkpoint: Note,
    /// The keys that signed it.
    pub signers: Vec<Verifier>,
    /// Whether the caller named the keys. Otherwise the archive did, and its
    /// signature only says that all of it comes from one hand.
    pub trusted: bool,
    /// The parameters at the checkpoint.
    pub values: BTreeMap<String, ParamValue>,
    pub edits: Vec<RecordedEdit>,
    /// The input files, and behind them what each checkpoint can start again from.
    /// Of two artifacts with one name the later one is the current one.
    pub artifacts: Vec<RecordedArtifact>,
    /// How many entries the log has behind the checkpoint. [`super::hydrate`] adds
    /// them to the message.
    pub later_entries: u64,
    /// The parameters that a user or an edit gave a value.
    given: BTreeSet<String>,
    /// The directory of the archive, and the path of its log in there.
    dir: Option<PathBuf>,
    pub(super) pack: PathBuf,
}

/// A change of one parameter, as the log has it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RecordedEdit {
    /// The number of its entry in the log.
    pub entry: u64,
    pub position: Position,
    /// The time since the archive was begun.
    pub elapsed: Duration,
    pub key: String,
    pub previous: ParamValue,
    pub next: ParamValue,
    pub origin: EditOrigin,
    pub actor: String,
    pub reason: String,
    pub actions: Vec<StateTransitionAction>,
    /// Where the value comes from, for one that follows from an assigned one.
    pub derived_from: Option<String>,
    /// The SHA-256 of the state of the program after the change, which
    /// [`RunRecord::blob`] gives.
    pub state: Option<String>,
}

impl fmt::Display for RecordedEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: {} from {} to {}",
            self.position, self.key, self.previous, self.next
        )?;
        if let Some(cause) = &self.derived_from {
            return write!(f, " ({cause})");
        }
        write!(f, " ({}", name(self.origin).map_err(|_| fmt::Error)?)?;
        for (separator, given) in [(", ", &self.actor), (": ", &self.reason)] {
            if !given.is_empty() {
                write!(f, "{separator}{given}")?;
            }
        }
        f.write_str(")")
    }
}

/// A file of a run, as the log has it.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RecordedArtifact {
    /// The number of its entry in the log.
    pub entry: u64,
    pub role: ArtifactRole,
    pub name: String,
    pub size: u64,
    pub sha256: String,
    pub media_type: String,
    /// The path in the archive, for an artifact that is not in the pack.
    pub file: Option<PathBuf>,
}

impl fmt::Display for RecordedArtifact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let role = name(self.role).map_err(|_| fmt::Error)?;
        write!(
            f,
            "{role} {}, {} bytes, sha256 {}",
            self.name, self.size, self.sha256
        )
    }
}

impl RunRecord {
    /// Reads the message of an archive and checks what it proves by itself: that the
    /// log has every part of it and only grew since the run started, that the edits
    /// follow each other, and that the log has nothing else than these parts and the
    /// manifests that seal them. An entry that the message calls a manifest is not
    /// looked at, because only the log has it.
    ///
    /// `trusted` has the keys that may have signed the log. Without any, the keys are
    /// taken that the message itself names.
    pub fn read(message: &[u8], trusted: &[Verifier]) -> Result<Self, Error> {
        if framed(&canonicalize(message)?)? != message {
            return Err(refused("the message is not in its canonical form"));
        }
        let reader = canonical::read(message)?;
        let archive: hydrated_run_archive::Reader<'_> = reader.get_root()?;
        let version = archive.get_archive_version();
        if version != VERSION {
            return Err(refused(format!(
                "its layout has the version {version}, and this program reads {VERSION}"
            )));
        }
        let run_uuid = text(archive.get_run_uuid())?.to_string();
        let origin = run_origin(&run_uuid)?;
        let start = signed(archive.get_init_checkpoint_note()?, trusted)?;
        let end = signed(archive.get_final_checkpoint_note()?, trusted)?;
        if start.tree.origin != origin || end.tree.origin != origin {
            return Err(refused(format!(
                "its checkpoints are not those of `{origin}`"
            )));
        }
        let growth = archive.get_init_to_final_consistency()?;
        if !grew(growth, &start.tree, &end.tree)? {
            return Err(refused("its log did not only grow since the run started"));
        }
        let parent = if archive.get_has_parent_checkpoint() {
            Some(signed(archive.get_parent_checkpoint_note()?, &[])?.note)
        } else {
            None
        };
        let mut log = Entries::of(&end.tree);
        let (edits, artifacts) = read_entries(archive, start.tree.size, &mut log)?;
        let mut parameters = Parameters::at_start(archive)?;
        for edit in &edits {
            let assigned = edit.derived_from.is_none();
            parameters.apply(&edit.key, &edit.previous, edit.next.clone(), assigned)?;
        }
        Ok(Self {
            run_uuid,
            created_at: text(archive.get_created_at_iso8601())?.to_string(),
            profile: Profile::parse(&name(archive.get_active_profile()?)?)?,
            parent,
            start: start.note,
            checkpoint: end.note,
            signers: end.signers,
            trusted: !trusted.is_empty(),
            values: parameters.values,
            edits,
            artifacts,
            later_entries: 0,
            given: parameters.given,
            dir: None,
            pack: below(text(archive.get_sidecar_pack_rel_path())?)?,
        })
    }

    /// Reads the archive in `dir` and checks all of it: what [`RunRecord::read`] does,
    /// that the message says exactly what the log has, and the hashes of all files.
    /// Only the indexes that make lookups in the log fast are not looked at.
    pub fn open(dir: impl Into<PathBuf>, trusted: &[Verifier]) -> Result<Self, Error> {
        let dir = dir.into();
        let path = dir.join(MESSAGE);
        let message = std::fs::read(&path).map_err(at(&path))?;
        let mut record = Self::read(&message, trusted)?;
        let path = dir.join(&record.pack);
        let pack = PackStore::open_read(&path).map_err(at(&path))?;
        let logged = archive_message(&pack, &record.start, &record.checkpoint, &record.signers)?;
        if without_notes(&logged)? != without_notes(&message)? {
            return Err(refused("the message says something else than the log"));
        }
        record.dir = Some(dir);
        for artifact in &record.artifacts {
            record.check(&pack, artifact)?;
        }
        let states = record.edits.iter().filter_map(|edit| edit.state.as_deref());
        let states = states.map(sha256).collect::<Result<Vec<Hash>, Error>>()?;
        let reader = canonical::read(&message)?;
        let archive: hydrated_run_archive::Reader<'_> = reader.get_root()?;
        for hash in states.iter().chain(&named_blobs(archive.get_sbom()?)?) {
            stored(&pack, hash)?;
        }
        record.later_entries = record.growth(&pack)?;
        Ok(record)
    }

    /// Bytes that the log has under their SHA-256, such as the state after an edit.
    pub fn blob(&self, hex: &str) -> Result<Vec<u8>, Error> {
        let path = self.directory()?.join(&self.pack);
        let pack = PackStore::open_read(&path).map_err(at(&path))?;
        stored(&pack, &sha256(hex)?)
    }

    /// The bytes of an artifact of this archive.
    pub fn bytes(&self, artifact: &RecordedArtifact) -> Result<Vec<u8>, Error> {
        let Some(file) = &artifact.file else {
            return self.blob(&artifact.sha256);
        };
        let path = self.directory()?.join(file);
        let from = File::open(&path).map_err(at(&path))?;
        let (_, hash, bytes) = copy_hashing(from, Vec::new()).map_err(at(&path))?;
        same_hash(&path, &hash, &artifact.sha256)?;
        Ok(bytes)
    }

    /// What a run that continues this one starts with: the parameters that a user or
    /// an edit had given a value, with that value. The others come from the profile
    /// and the schema again. The archive has no secrets, so they are left out.
    ///
    /// [`crate::Resolver::merge_assignments`] takes them. In a low layer they give way
    /// to what the new run is given.
    pub fn assignments(&self) -> Result<Vec<Assignment>, Error> {
        let path = format!("run {}", self.run_uuid);
        let given = self.given.iter().filter(|key| !is_secret_key(key));
        (1..)
            .zip(given)
            .filter_map(|(line, key)| Some((line, key, self.values.get(key)?)))
            .map(|(line, key, value)| assign_key(key, value.clone(), &path, line))
            .collect()
    }

    fn directory(&self) -> Result<&Path, Error> {
        let dir = self.dir.as_deref();
        dir.ok_or_else(|| refused("a message alone does not have the bytes of its files"))
    }

    /// Checks the bytes of an artifact.
    fn check(&self, pack: &PackStore, artifact: &RecordedArtifact) -> Result<(), Error> {
        let size = match &artifact.file {
            None => stored(pack, &sha256(&artifact.sha256)?)?.len() as u64,
            Some(file) => {
                let path = self.directory()?.join(file);
                let from = File::open(&path).map_err(at(&path))?;
                let copied = copy_hashing(from, std::io::sink());
                let (size, hash, _) = copied.map_err(at(&path))?;
                same_hash(&path, &hash, &artifact.sha256)?;
                size
            }
        };
        if size != artifact.size {
            return Err(refused(format!(
                "the artifact `{}` has {size} bytes, and its record says {}",
                artifact.name, artifact.size
            )));
        }
        Ok(())
    }

    /// How many entries the log has behind the checkpoint of this record, by the
    /// latest checkpoint that the log itself has.
    fn growth(&self, pack: &PackStore) -> Result<u64, Error> {
        let latest = published(pack)?;
        let (new, _) = verify_checkpoint(&latest, &self.signers).map_err(tiles_error)?;
        let old = Checkpoint::parse(&self.checkpoint.text).map_err(tiles_error)?;
        let reader = reader_at(pack, new.size, new.root)?;
        let path = consistency(&reader, old.size)?;
        if !extends(&old, &new, &path)? {
            return Err(refused(
                "its log does not extend the checkpoint of its message",
            ));
        }
        Ok(new.size - old.size)
    }
}

/// The latest checkpoint that a log has of itself.
pub(super) fn published(pack: &PackStore) -> Result<Note, Error> {
    let bytes = pack.get(CHECKPOINT).map_err(store_error)?;
    let note = bytes.and_then(|bytes| String::from_utf8(bytes).ok());
    let note = note.ok_or_else(|| refused("its log has no checkpoint"))?;
    Note::parse(&note).map_err(tiles_error)
}

fn refused(why: impl fmt::Display) -> Error {
    Error::message(format!("run archive: {why}"))
}

/// The bytes that the log has under a hash.
fn stored(pack: &PackStore, hash: &Hash) -> Result<Vec<u8>, Error> {
    read_blob(pack, hash)?.ok_or_else(|| {
        let hex = rfc9162::hex(hash);
        refused(format!("the bytes with the hash `{hex}` are missing"))
    })
}

fn same_hash(path: &Path, hash: &Hash, expected: &str) -> Result<(), Error> {
    if rfc9162::hex(hash) != expected {
        let path = path.display();
        return Err(refused(format!(
            "`{path}` does not have the hash in its record"
        )));
    }
    Ok(())
}

/// A path that stays below the directory of the archive.
fn below(path: &str) -> Result<PathBuf, Error> {
    let path = PathBuf::from(path);
    let inside = |part| matches!(part, Component::Normal(_));
    if path.as_os_str().is_empty() || !path.components().all(inside) {
        let path = path.display();
        return Err(refused(format!("`{path}` is not a path inside of it")));
    }
    Ok(path)
}

/// A checkpoint with the keys that signed it.
pub(crate) struct Signed {
    pub note: Note,
    pub tree: Checkpoint,
    pub signers: Vec<Verifier>,
}

/// Reads a checkpoint and verifies its signatures.
pub(crate) fn signed(
    from: rfc9162_checkpoint_note::Reader<'_>,
    trusted: &[Verifier],
) -> Result<Signed, Error> {
    let note = Note::parse(text(from.get_note_text())?).map_err(tiles_error)?;
    let named = keys(from.get_verifier_key_lines()?)?;
    let trusted = if trusted.is_empty() { &named } else { trusted };
    let (tree, signers) = verify_checkpoint(&note, trusted).map_err(tiles_error)?;
    let witnesses = keys(from.get_witness_key_lines()?)?;
    let cosigned = verify_cosignatures(&note, &witnesses).map_err(tiles_error)?;
    if cosigned.len() != witnesses.len() {
        return Err(refused("a checkpoint names a witness that did not sign it"));
    }
    let head = from.get_head()?;
    let repeated = text(head.get_origin())? == tree.origin
        && head.get_size() == tree.size
        && head.get_root()? == tree.root
        && text(head.get_root_hex())? == rfc9162::hex(&tree.root);
    if !repeated {
        return Err(refused(
            "the head of a checkpoint is not the one that was signed",
        ));
    }
    Ok(Signed {
        signers: signers.into_iter().cloned().collect(),
        note,
        tree,
    })
}

fn keys(lines: capnp::text_list::Reader<'_>) -> Result<Vec<Verifier>, Error> {
    let key = |line| Verifier::parse(text(line)?).map_err(tiles_error);
    lines.iter().map(key).collect()
}

fn hashes(from: data_list::Reader<'_>) -> Result<Vec<Hash>, Error> {
    let hash = |bytes: capnp::Result<&[u8]>| {
        let hash = Hash::try_from(bytes?);
        hash.map_err(|_| refused("a node of a proof does not have 32 bytes"))
    };
    from.iter().map(hash).collect()
}

/// A number of entries for the functions that work on lists of hashes.
fn count(entries: u64) -> Result<usize, Error> {
    let small = usize::try_from(entries);
    small.map_err(|_| refused("its log is too long for this machine"))
}

/// Whether `new` is `old` with entries appended.
fn extends(old: &Checkpoint, new: &Checkpoint, path: &[Hash]) -> Result<bool, Error> {
    let (from, to) = (rfc9162::hex(&old.root), rfc9162::hex(&new.root));
    Ok(rfc9162::verify_consistency(
        count(old.size)?,
        &from,
        count(new.size)?,
        &to,
        path,
    ))
}

/// Whether a proof shows that `new` is `old` with entries appended.
pub(crate) fn grew(
    proof: rfc9162_consistency_proof::Reader<'_>,
    old: &Checkpoint,
    new: &Checkpoint,
) -> Result<bool, Error> {
    let between_them = proof.get_old_size() == old.size
        && proof.get_new_size() == new.size
        && text(proof.get_old_root_hex())? == rfc9162::hex(&old.root)
        && text(proof.get_new_root_hex())? == rfc9162::hex(&new.root);
    Ok(between_them && extends(old, new, &hashes(proof.get_path()?)?)?)
}

/// The entries of the log that a message accounts for.
pub(crate) struct Entries {
    size: u64,
    root: String,
    records: BTreeSet<u64>,
    seals: BTreeSet<u64>,
}

impl Entries {
    pub(crate) fn of(tree: &Checkpoint) -> Self {
        Self {
            size: tree.size,
            root: rfc9162::hex(&tree.root),
            records: BTreeSet::new(),
            seals: BTreeSet::new(),
        }
    }

    /// Checks the proof that the log has a record, and gives the number of its entry.
    fn prove(
        &mut self,
        record: Vec<u8>,
        proof: rfc9162_inclusion_proof::Reader<'_>,
    ) -> Result<u64, Error> {
        let index = proof.get_index();
        let leaf = rfc9162::leaf_hash(&entry_of(record));
        let path = hashes(proof.get_path()?)?;
        let proven = proof.get_tree_size() == self.size
            && proof.get_leaf_hash()? == leaf
            && rfc9162::verify_inclusion(
                &leaf,
                count(index)?,
                count(self.size)?,
                &path,
                &self.root,
            );
        if !proven {
            return Err(refused(format!(
                "entry {index} of its log is not what the message says"
            )));
        }
        self.records.insert(index);
        if let opt_u_int64::Which::Value(seal) = proof.get_run_manifest_index()?.which()? {
            self.seals.insert(seal);
        }
        Ok(index)
    }

    /// Checks that every entry is a record or a manifest, and none is both.
    fn check_complete(&self) -> Result<(), Error> {
        let known = self.records.union(&self.seals).copied();
        if !self.records.is_disjoint(&self.seals) || !known.eq(0..self.size) {
            return Err(refused(
                "its log has entries that the message does not have",
            ));
        }
        Ok(())
    }
}

/// Reads the records of a message in the order of the log, and checks the proof of
/// each. `start` is the size of the log when the run started.
fn read_entries(
    archive: hydrated_run_archive::Reader<'_>,
    start: u64,
    log: &mut Entries,
) -> Result<(Vec<RecordedEdit>, Vec<RecordedArtifact>), Error> {
    let out_of_order = |index| refused(format!("entry {index} of its log is out of order"));
    let uuid = text(archive.get_run_uuid())?;
    let own_proofs = [
        "sbom",
        "editLog",
        "initCheckpointNote",
        "finalCheckpointNote",
        "initToFinalConsistency",
        "resolvedConfigProof",
    ];
    let run = canonical_without::<hydrated_run_archive::Owned>(archive, &own_proofs)?;
    let run = log.prove(
        Kind::Run.record(uuid, &run),
        archive.get_resolved_config_proof()?,
    )?;
    let from = archive.get_sbom()?;
    let sbom = canonical_without::<sbom_manifest::Owned>(from, &["artifacts", "inclusionProof"])?;
    let sbom = log.prove(Kind::Sbom.record(uuid, &sbom), from.get_inclusion_proof()?)?;
    if (run, sbom) != (0, 1) || start < FIRST_ARTIFACT {
        return Err(out_of_order(run));
    }
    for child in from.get_included_child_checkpoints()? {
        signed(child, &[])?;
    }

    let mut artifacts = Vec::new();
    let mut next = FIRST_ARTIFACT;
    for from in from.get_artifacts()? {
        let artifact = recorded_artifact(from, log)?;
        // Those of the start follow each other. Behind them lies their manifest, and
        // then those of the checkpoints.
        let at_start = next + 1 < start;
        if artifact.entry < next || at_start && artifact.entry != next {
            return Err(out_of_order(artifact.entry));
        }
        next = artifact.entry + 1;
        artifacts.push(artifact);
    }
    let mut edits = Vec::new();
    let mut next = start;
    for (number, from) in (0..).zip(archive.get_edit_log()?) {
        let edit = recorded_edit(from, log)?;
        if edit.entry < next || from.get_edit_seq() != number {
            return Err(out_of_order(edit.entry));
        }
        next = edit.entry + 1;
        edits.push(edit);
    }
    log.check_complete()?;
    Ok((edits, artifacts))
}

fn recorded_artifact(
    from: artifact_record::Reader<'_>,
    log: &mut Entries,
) -> Result<RecordedArtifact, Error> {
    let canonical = canonical_without::<artifact_record::Owned>(from, &["inclusionProof"])?;
    let name = text(from.get_logical_name())?.to_string();
    let record = Kind::Artifact.record(&name, &canonical);
    let hex = text(from.get_blob_hex())?.to_string();
    let _ = sha256(&hex)?;
    let file = match from.which()? {
        artifact_record::Which::Inline(_) => None,
        artifact_record::Which::External(external) => {
            let path = text(external?.get_archive_rel_path())?;
            if path != external_path(&hex) {
                return Err(refused(format!("the artifact `{name}` is not at `{path}`")));
            }
            Some(below(path)?)
        }
    };
    Ok(RecordedArtifact {
        entry: log.prove(record, from.get_inclusion_proof()?)?,
        role: from.get_role()?,
        size: from.get_size_bytes(),
        media_type: text(from.get_media_type())?.to_string(),
        name,
        sha256: hex,
        file,
    })
}

pub(crate) fn recorded_edit(
    from: param_edit::Reader<'_>,
    log: &mut Entries,
) -> Result<RecordedEdit, Error> {
    let canonical = canonical_without::<param_edit::Owned>(from, &["inclusionProof"])?;
    let key = text(from.get_canonical_key())?.to_string();
    let record = Kind::Edit.record(&key, &canonical);
    let given = |value: &str| (!value.is_empty()).then(|| value.to_string());
    let actions = from.get_state_actions_taken()?.iter();
    Ok(RecordedEdit {
        entry: log.prove(record, from.get_inclusion_proof()?)?,
        position: Position {
            outer_iteration: from.get_outer_iteration(),
            inner_step: from.get_inner_step(),
            force_evaluations: from.get_force_eval_count(),
        },
        elapsed: Duration::from_nanos(from.get_wall_time_nanoseconds()),
        previous: take_value(from.get_old_value()?)?,
        next: take_value(from.get_new_value()?)?,
        origin: from.get_origin()?,
        actor: text(from.get_actor_or_hook_name())?.to_string(),
        reason: text(from.get_reason())?.to_string(),
        actions: actions.collect::<Result<_, _>>()?,
        derived_from: given(text(from.get_derived_from())?),
        state: given(text(from.get_state_blob_hex())?),
        key,
    })
}

/// The parameters of a run as its edits change them.
#[derive(Debug, Clone, Default)]
pub(super) struct Parameters {
    values: BTreeMap<String, ParamValue>,
    /// Those that a user or an edit gave a value.
    given: BTreeSet<String>,
}

impl Parameters {
    /// The parameters when the run starts.
    pub(super) fn at_start(archive: hydrated_run_archive::Reader<'_>) -> Result<Self, Error> {
        let mut start = Self::default();
        for from in archive.get_resolved_params()? {
            let key = text(from.get_canonical_key())?;
            let value = take_value(from.get_value()?)?;
            start.values.insert(key.to_string(), value);
            let by_a_user = match from.get_status()? {
                ValueStatus::ExplicitlySet
                | ValueStatus::LayeredOverride
                | ValueStatus::MutatedMidRun
                | ValueStatus::SilentlyBypassed
                | ValueStatus::DeprecatedAlias => true,
                ValueStatus::DefaultValue
                | ValueStatus::ProfileDefault
                | ValueStatus::DerivedFromUnset
                | ValueStatus::CAbiFallbackFromUnset => false,
            };
            if by_a_user {
                start.given.insert(key.to_string());
            }
        }
        Ok(start)
    }

    /// Applies an edit, which has to start from the value that is there. `assigned`
    /// tells a value that somebody gave from one that the parameter has by itself.
    pub(super) fn apply(
        &mut self,
        key: &str,
        previous: &ParamValue,
        next: ParamValue,
        assigned: bool,
    ) -> Result<(), Error> {
        // A third-party parameter is not there before it gets a value.
        let nothing = ParamValue::Unset;
        let current = self.values.get(key).map_or(&nothing, |value| value);
        // As text, because a number can be one that is not equal to itself.
        if format!("{current:?}") != format!("{previous:?}") {
            return Err(refused(format!(
                "an edit changes `{key}` from {previous}, and the log has {current} there"
            )));
        }
        let unset = next == ParamValue::Unset;
        if unset && is_extension_key(key) {
            self.values.remove(key);
        } else {
            self.values.insert(key.to_string(), next);
        }
        if assigned && !unset {
            self.given.insert(key.to_string());
        } else {
            self.given.remove(key);
        }
        Ok(())
    }
}

/// The canonical form of a struct without some of its fields.
fn canonical_without<T: Owned>(of: T::Reader<'_>, names: &[&str]) -> Result<Vec<u8>, Error>
where
    for<'a> dynamic_value::Builder<'a>: From<T::Builder<'a>>,
{
    let mut message = Builder::new_default();
    message.set_root::<T>(of)?;
    let mut to = fields_mut(message.get_root::<T::Builder<'_>>()?);
    for name in names {
        let field = to.get_schema().get_field_by_name(name)?;
        to.clear(field)?;
    }
    canonicalize(&write_message_to_words(&message))
}

/// A message of an archive without its two checkpoints: a witness can sign them
/// later, and what they sign is checked with the message.
fn without_notes(message: &[u8]) -> Result<Vec<u8>, Error> {
    let reader = canonical::read(message)?;
    canonical_without::<hydrated_run_archive::Owned>(
        reader.get_root()?,
        &["initCheckpointNote", "finalCheckpointNote"],
    )
}
