// Copyright 2023--present rgconf developers

//! The archive of a run: what it computed with, and every change on the way.
//!
//! An archive is a directory. [`RunArchive`] writes it while the run goes on: the
//! parameters at the start, the software, the input files and each change of a
//! parameter are entries of one append-only log, and the run signs the root of the
//! log. [`RunRecord`] reads an archive back and checks every part of it.
//! `HydratedRunArchive` in `provenance.capnp` says where the parts lie.
//!
//! The log is the record. The message `repro/archive.bin` has the same content in
//! one piece, with a proof for each part. It is written at the start, at a checkpoint
//! and at the end of a run; [`hydrate`] brings it up to date after a run that stopped.
//!
//! ```
//! use rgconf::archive::{
//!     run_origin, Occasion, Position, RunArchive, RunInputs, RunRecord, Signer,
//! };
//! use rgconf::input::assign_key;
//! use rgconf::{apply_change, EditOrigin, ParamValue, Profile, Resolver};
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! # let dir = std::env::temp_dir().join(format!("rgconf-doc-archive-{}", std::process::id()));
//! # let secret = ed25519_dalek::SigningKey::from_bytes(&[1; 32]);
//! let uuid = "0b7c1f7e-2f0a-4a52-9f53-6f2c5a1f0c11";
//! let signer = Signer::new(&run_origin(uuid)?, secret)?;
//! let key = signer.verifier();
//! let mut run = Resolver::new(Profile::RgconfCanonical).resolve()?;
//! let mut archive = RunArchive::begin(&dir, &RunInputs::new(uuid), &run, signer)?;
//!
//! // At step 40 the program takes shorter steps.
//! let position = Position { outer_iteration: 40, ..Position::default() };
//! let shorter = ParamValue::Float(0.05);
//! let shorter = assign_key("optimizer.maxAtomMoveAngstrom", shorter, "trust radius", 1)?;
//! let edits = apply_change(&mut run, &[shorter], EditOrigin::TrustRadiusAdapt)?;
//! let occasion = Occasion::new(position, "trust radius", "the energy went up");
//! archive.record(&edits, &occasion)?;
//! archive.finish()?;
//!
//! let record = RunRecord::open(&dir, &[key])?;
//! assert_eq!(record.edits[0].position, position);
//! assert_eq!(record.edits[0].next, ParamValue::Float(0.05));
//! # std::fs::remove_dir_all(&dir)?;
//! # Ok(())
//! # }
//! ```

pub(crate) mod message;
pub(crate) mod record;
mod sbom;

pub use crate::provenance::{Note, Signer, Verifier};
pub use crate::provenance_capnp::ArtifactRole;
pub use record::{RecordedArtifact, RecordedEdit, RunRecord};
pub use sbom::cyclonedx_manifest;

use crate::canonical::{self, canonicalize, framed};
use crate::catalog::{catalog, Catalog};
use crate::change::Edit;
use crate::edit::EditAction;
use crate::error::Error;
use crate::provenance::ProvenanceLog;
use crate::provenance_capnp::{artifact_record, hydrated_run_archive, param_edit};
use crate::redact::{is_secret_key, redact_args, redact_env};
use crate::resolve::{hidden_by, is_user, Resolution};
use crate::units::Unit;
use crate::value::ParamValue;
use crate::wire::records::{
    component, put_note, put_resolved, shown, tier, transitions, wire_origin,
};
use crate::wire::{named, put_value};
use capnp::message::Builder;
use capnp::serialize::write_message_to_words;
use message::{archive_message, Kind};
use record::Parameters;
use rfc9162_tiles::{Hash, PackStore};
use sbom::{software, Software};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The version of the layout of an archive.
const VERSION: u16 = 1;

/// The message of an archive, below its directory.
const MESSAGE: &str = "repro/archive.bin";

/// The log and its blobs. The schema has this path as the default.
const PACK: &str = "repro/.sidecar/pack";
const SIDECAR: &str = "repro/.sidecar";

/// The artifacts that are too long for the pack, each under its SHA-256.
const EXTERNAL: &str = "artifacts/sha256";

/// The name of the log of a run, which is also the name of the key that signs it.
pub fn run_origin(uuid: &str) -> Result<String, Error> {
    let valid = uuid.len() == 36
        && uuid.bytes().enumerate().all(|(at, byte)| match at {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        });
    if !valid {
        return Err(Error::message(format!(
            "run archive: `{uuid}` is not a UUID in lower-case hex"
        )));
    }
    Ok(format!("rgconf.omnipotent.rpc/run/{uuid}"))
}

/// How far a run has come.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Position {
    pub outer_iteration: u64,
    pub inner_step: u64,
    pub force_evaluations: u64,
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            outer_iteration,
            inner_step,
            force_evaluations,
        } = self;
        let plural = if *force_evaluations == 1 { "" } else { "s" };
        write!(
            f,
            "step {outer_iteration}.{inner_step} after {force_evaluations} force evaluation{plural}"
        )
    }
}

/// When a change of parameters happened, who made it, and what the program did.
#[derive(Debug, Clone, Default)]
#[non_exhaustive]
pub struct Occasion {
    pub position: Position,
    /// Who asked for the change, or the hook that made it.
    pub actor: String,
    pub reason: String,
    pub actions: Vec<EditAction>,
    /// The state of the program after the change, in a form of its own.
    pub state: Option<Vec<u8>>,
}

impl Occasion {
    pub fn new(position: Position, actor: impl Into<String>, reason: impl Into<String>) -> Self {
        Self {
            position,
            actor: actor.into(),
            reason: reason.into(),
            ..Self::default()
        }
    }

    pub fn with_actions(mut self, actions: Vec<EditAction>) -> Self {
        self.actions = actions;
        self
    }

    pub fn with_state(mut self, state: Vec<u8>) -> Self {
        self.state = Some(state);
        self
    }
}

/// A file that a run reads, or one that it can start again from. An archive has its
/// bytes as they are, so a file with a secret in it does not belong here.
#[derive(Debug, Clone)]
pub struct Artifact {
    role: ArtifactRole,
    name: String,
    content: Content,
    media_type: Option<String>,
    length_unit: Unit,
    energy_unit: Unit,
}

#[derive(Debug, Clone)]
enum Content {
    Bytes(Vec<u8>),
    File(PathBuf),
}

impl Artifact {
    pub fn bytes(role: ArtifactRole, name: impl Into<String>, bytes: Vec<u8>) -> Self {
        Self::new(role, name.into(), Content::Bytes(bytes))
    }

    /// A file, which is read when it goes into the archive.
    pub fn file(role: ArtifactRole, name: impl Into<String>, path: impl Into<PathBuf>) -> Self {
        Self::new(role, name.into(), Content::File(path.into()))
    }

    fn new(role: ArtifactRole, name: String, content: Content) -> Self {
        Self {
            role,
            name,
            content,
            media_type: None,
            length_unit: Unit::Angstrom,
            energy_unit: Unit::Ev,
        }
    }

    pub fn with_media_type(mut self, media_type: impl Into<String>) -> Self {
        self.media_type = Some(media_type.into());
        self
    }

    /// The units of the numbers in the file, when they are not Å and eV.
    pub fn with_units(mut self, length: Unit, energy: Unit) -> Self {
        self.length_unit = length;
        self.energy_unit = energy;
        self
    }
}

/// What a run starts with besides its parameters.
#[derive(Debug, Clone)]
pub struct RunInputs {
    uuid: String,
    created: SystemTime,
    parent: Option<(Note, Vec<Verifier>)>,
    config_files: Vec<String>,
    args: Vec<String>,
    environment: Vec<(String, String)>,
    artifacts: Vec<Artifact>,
    sbom: Option<Vec<u8>>,
    blobs: Vec<Vec<u8>>,
}

impl RunInputs {
    /// `uuid` names the run. No other run may have it.
    pub fn new(uuid: impl Into<String>) -> Self {
        Self {
            uuid: uuid.into(),
            created: SystemTime::now(),
            parent: None,
            config_files: Vec::new(),
            args: Vec::new(),
            environment: Vec::new(),
            artifacts: Vec::new(),
            sbom: None,
            blobs: Vec::new(),
        }
    }

    pub fn with_created_at(mut self, created: SystemTime) -> Self {
        self.created = created;
        self
    }

    /// The run that this one continues, as its archive has it.
    pub fn with_parent(mut self, parent: &RunRecord) -> Self {
        self.parent = Some((parent.checkpoint.clone(), parent.signers.clone()));
        self
    }

    /// The configuration files, the one with the lowest precedence first.
    pub fn with_config_files<T: Into<String>>(
        mut self,
        paths: impl IntoIterator<Item = T>,
    ) -> Self {
        self.config_files = paths.into_iter().map(Into::into).collect();
        self
    }

    /// The command line. The values of secrets are left out of the archive.
    pub fn with_args<T: Into<String>>(mut self, args: impl IntoIterator<Item = T>) -> Self {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// The environment. The archive has the variables of this software and of the
    /// scheduler, and of a secret only its name.
    pub fn with_environment<K: Into<String>, V: Into<String>>(
        mut self,
        variables: impl IntoIterator<Item = (K, V)>,
    ) -> Self {
        let owned = |(name, value): (K, V)| (name.into(), value.into());
        self.environment = variables.into_iter().map(owned).collect();
        self
    }

    pub fn with_artifacts(mut self, artifacts: Vec<Artifact>) -> Self {
        self.artifacts = artifacts;
        self
    }

    /// The software, as an `SbomManifest` message in the standard stream framing.
    /// [`cyclonedx_manifest`] makes one from a CycloneDX document. The archive adds
    /// the artifacts, and what the message leaves open about this machine.
    pub fn with_sbom(mut self, manifest: Vec<u8>) -> Self {
        self.sbom = Some(manifest);
        self
    }

    /// Bytes that the software manifest names by their SHA-256, such as the changes
    /// of a source tree.
    pub fn with_blob(mut self, bytes: Vec<u8>) -> Self {
        self.blobs.push(bytes);
        self
    }
}

/// The archive of a run that is going on.
///
/// A change of parameters is safe on the disk, and signed, when the call that
/// records it returns.
pub struct RunArchive {
    files: Files,
    signer: Signer,
    /// The parameters as the log has them.
    parameters: Parameters,
    initial: Note,
    latest: Note,
    began: Instant,
    edits: u64,
}

impl RunArchive {
    /// Begins the archive of a run in `dir`, which can have other files in it but no
    /// other archive. The name of the key is the [`run_origin`] of the run. When this
    /// fails, no file of the archive is left behind.
    pub fn begin(
        dir: impl Into<PathBuf>,
        inputs: &RunInputs,
        run: &Resolution,
        signer: Signer,
    ) -> Result<Self, Error> {
        let dir = dir.into();
        let origin = run_origin(&inputs.uuid)?;
        if signer.name() != origin {
            return Err(Error::message(format!(
                "run archive: the key has the name `{}`, and the log of the run is `{origin}`",
                signer.name()
            )));
        }
        let start = start_message(inputs, run)?;
        let software = software(inputs.sbom.as_deref())?;
        let [pack, message, external] = [PACK, MESSAGE, EXTERNAL].map(|part| dir.join(part));
        let taken = || {
            let dir = dir.display();
            Error::message(format!("run archive: `{dir}` has an archive already"))
        };
        for part in [&pack, &message, &external] {
            if part.try_exists().map_err(at(part))? {
                return Err(taken());
            }
        }
        let store = PackStore::open(&pack).map_err(at(&pack))?;
        // The lock is taken now, so another run cannot have come first after this.
        if !store.is_empty().map_err(at(&pack))? {
            return Err(taken());
        }
        let files = Files {
            log: ProvenanceLog::on(store)?,
            dir: dir.clone(),
            threshold: software.threshold,
            external: BTreeSet::new(),
        };
        let begun = Self::start(files, inputs, &start, &software, signer);
        if begun.is_err() {
            // The first failure is the one to report.
            let _ = fs::remove_file(&pack);
            let _ = fs::remove_file(&message);
            let _ = fs::remove_dir_all(&external);
        }
        begun
    }

    fn start(
        mut files: Files,
        inputs: &RunInputs,
        start: &[u8],
        software: &Software,
        signer: Signer,
    ) -> Result<Self, Error> {
        for bytes in &inputs.blobs {
            files.log.put_blob(bytes)?;
        }
        for sha256 in &software.named {
            if files.log.blob(sha256)?.is_none() {
                return Err(Error::message(format!(
                    "run archive: the software manifest names the bytes `{}`, which nobody gave",
                    rfc9162::hex(sha256)
                )));
            }
        }
        let mut records = vec![
            Kind::Run.record(&inputs.uuid, start),
            Kind::Sbom.record(&inputs.uuid, &software.canonical),
        ];
        for artifact in &inputs.artifacts {
            records.push(files.store(artifact)?);
        }
        files.log.append_records(records)?;
        let initial = files.log.checkpoint(&signer)?;
        let archive = Self {
            files,
            signer,
            parameters: Parameters::at_start(canonical::read(&framed(start)?)?.get_root()?)?,
            latest: initial.clone(),
            initial,
            began: Instant::now(),
            edits: 0,
        };
        archive.write_message()?;
        Ok(archive)
    }

    /// The latest signed checkpoint of the log.
    pub fn note(&self) -> &Note {
        &self.latest
    }

    /// The key that checks the checkpoints of this run.
    pub fn key(&self) -> Verifier {
        self.signer.verifier()
    }

    /// The file with the log.
    #[cfg(all(feature = "steer", unix))]
    pub(crate) fn pack(&self) -> &PackStore {
        self.files.pack()
    }

    /// Records a change of parameters and signs the log with it. `edits` is what
    /// [`crate::apply_change`] gives. The result is the numbers of their entries.
    ///
    /// Each edit has to start from the value that the log has. One that does not is
    /// refused: a change before it was not recorded, and the log would not add up.
    pub fn record(&mut self, edits: &[Edit], occasion: &Occasion) -> Result<Range<u64>, Error> {
        if edits.is_empty() {
            let size = self.files.log.len() as u64;
            return Ok(size..size);
        }
        let elapsed = self.began.elapsed();
        let mut parameters = self.parameters.clone();
        for edit in edits {
            let [previous, next] = values(edit);
            let assigned = edit.derived_from.is_none();
            parameters.apply(&edit.key, &previous, next, assigned)?;
        }
        let state = occasion.state.as_deref();
        let state = state.map(|state| self.files.log.put_blob(state));
        let state = state.transpose()?;
        let mut records = Vec::with_capacity(edits.len());
        for (number, edit) in (self.edits..).zip(edits) {
            records.push(edit_record(number, edit, occasion, elapsed, state)?);
        }
        let entries = self.files.log.append_records(records)?;
        self.parameters = parameters;
        self.edits += edits.len() as u64;
        self.latest = self.files.log.checkpoint(&self.signer)?;
        Ok(entries)
    }

    /// Writes a complete archive of the run so far to `to`, together with what the
    /// program can start again from. `to` is an absolute path where nothing is yet.
    pub fn checkpoint(&mut self, to: &Path, restart: &[Artifact]) -> Result<Note, Error> {
        let refused = |why| Error::message(format!("run archive: `{}` {why}", to.display()));
        if !to.is_absolute() {
            return Err(refused("is not an absolute path"));
        }
        let (Some(parent), Some(name)) = (to.parent(), to.file_name()) else {
            return Err(refused("is not the path of a directory to be made"));
        };
        if to.symlink_metadata().is_ok() {
            return Err(refused("exists already"));
        }
        if !parent.is_dir() {
            return Err(refused("is in a directory that does not exist"));
        }
        let mut records = Vec::with_capacity(restart.len());
        for artifact in restart {
            let mut artifact = artifact.clone();
            artifact.role = ArtifactRole::CheckpointState;
            records.push(self.files.store(&artifact)?);
        }
        if !records.is_empty() {
            self.files.log.append_records(records)?;
        }
        self.latest = self.files.log.checkpoint(&self.signer)?;
        self.write_message()?;
        // The archive appears under its name when it is complete.
        let mut partial = name.to_owned();
        partial.push(format!(".partial-{}", std::process::id()));
        let partial = parent.join(partial);
        fs::create_dir(&partial).map_err(at(&partial))?;
        let copied = self.files.copy_to(&partial);
        let copied = copied.and_then(|()| fs::rename(&partial, to).map_err(at(to)));
        if let Err(err) = copied {
            let _ = fs::remove_dir_all(&partial);
            return Err(err);
        }
        sync_dir(parent).map_err(at(parent))?;
        Ok(self.latest.clone())
    }

    /// Signs the log for the last time and writes the message of the whole run.
    pub fn finish(mut self) -> Result<Note, Error> {
        self.latest = self.files.log.checkpoint(&self.signer)?;
        self.write_message()?;
        let pack = self.files.pack();
        pack.compact().map_err(at(pack.path()))?;
        Ok(self.latest)
    }

    fn write_message(&self) -> Result<(), Error> {
        let keys = [self.key()];
        let message = archive_message(self.files.pack(), &self.initial, &self.latest, &keys)?;
        write_file(&self.files.dir.join(MESSAGE), &message)
    }
}

/// Brings the message of an archive up to date with its log. A run that stopped
/// before [`RunArchive::finish`] leaves every change in the log, but a message from
/// before. The log has its own signature, so this needs no key. The archive is
/// checked first, as [`RunRecord::open`] does.
pub fn hydrate(dir: &Path) -> Result<Note, Error> {
    let record = RunRecord::open(dir, &[])?;
    if record.later_entries == 0 {
        return Ok(record.checkpoint);
    }
    let path = dir.join(&record.pack);
    let pack = PackStore::open_read(&path).map_err(at(&path))?;
    let latest = record::published(&pack)?;
    let message = archive_message(&pack, &record.start, &latest, &record.signers)?;
    write_file(&dir.join(MESSAGE), &message)?;
    Ok(latest)
}

/// Where the parts of an archive are written.
struct Files {
    dir: PathBuf,
    log: ProvenanceLog<PackStore>,
    /// The length from which on an artifact is a file of its own.
    threshold: u64,
    /// The names of those files.
    external: BTreeSet<String>,
}

impl Files {
    fn pack(&self) -> &PackStore {
        self.log.store().writer().store()
    }

    /// Stores the bytes of an artifact and gives its record.
    fn store(&mut self, artifact: &Artifact) -> Result<Vec<u8>, Error> {
        let (path, mut source): (&Path, Box<dyn Read + '_>) = match &artifact.content {
            Content::Bytes(bytes) => (Path::new(""), Box::new(bytes.as_slice())),
            Content::File(path) => (path, Box::new(File::open(path).map_err(at(path))?)),
        };
        let mut message = Builder::new_default();
        let mut to: artifact_record::Builder<'_> = message.init_root();
        // One byte more than fits tells a file that is too long from one that is not.
        let mut head = Vec::new();
        let mut start = source.by_ref().take(self.threshold + 1);
        start.read_to_end(&mut head).map_err(at(path))?;
        let (size, hex) = if head.len() as u64 <= self.threshold {
            let hex = rfc9162::hex(&self.log.put_blob(&head)?);
            let mut inline = to.reborrow().init_inline();
            inline.set_uncompressed_size_bytes(head.len() as u64);
            inline.set_blob_hex(&hex);
            (head.len() as u64, hex)
        } else {
            let (size, sha256) = self.store_external(head.as_slice().chain(source), path)?;
            let hex = rfc9162::hex(&sha256);
            let mut external = to.reborrow().init_external();
            external.set_archive_rel_path(external_path(&hex));
            external.set_original_path(path.to_string_lossy());
            self.external.insert(hex.clone());
            (size, hex)
        };
        to.set_role(artifact.role);
        to.set_logical_name(&artifact.name);
        to.set_size_bytes(size);
        to.set_blob_hex(&hex);
        if let Some(media_type) = &artifact.media_type {
            to.set_media_type(media_type);
        }
        to.set_length_unit(named(artifact.length_unit.name())?);
        to.set_energy_unit(named(artifact.energy_unit.name())?);
        let canonical = canonicalize(&write_message_to_words(&message))?;
        Ok(Kind::Artifact.record(&artifact.name, &canonical))
    }

    /// Copies an artifact to a file whose name is the hash of its bytes.
    fn store_external(&self, from: impl Read, source: &Path) -> Result<(u64, Hash), Error> {
        let dir = self.dir.join(EXTERNAL);
        fs::create_dir_all(&dir).map_err(at(&dir))?;
        // The archive has one writer, so one name is enough.
        let partial = dir.join("partial");
        let copied = File::create(&partial)
            .map_err(at(&partial))
            .and_then(|file| {
                let (size, sha256, file) = copy_hashing(from, file).map_err(at(source))?;
                let to = dir.join(rfc9162::hex(&sha256));
                let synced = file.sync_all().and_then(|()| fs::rename(&partial, &to));
                synced.map_err(at(&to))?;
                Ok((size, sha256))
            });
        if copied.is_err() {
            let _ = fs::remove_file(&partial);
        }
        copied
    }

    /// Copies the archive to another directory. The log does not change meanwhile,
    /// because its only writer is this.
    fn copy_to(&self, dir: &Path) -> Result<(), Error> {
        let sidecar = dir.join(SIDECAR);
        fs::create_dir_all(&sidecar).map_err(at(&sidecar))?;
        for part in [PACK, MESSAGE] {
            let to = dir.join(part);
            fs::copy(self.dir.join(part), &to).map_err(at(&to))?;
        }
        if !self.external.is_empty() {
            let external = dir.join(EXTERNAL);
            fs::create_dir_all(&external).map_err(at(&external))?;
        }
        for hex in &self.external {
            let part = external_path(hex);
            let (from, to) = (self.dir.join(&part), dir.join(&part));
            // These files never change, so archives on one file system can share them.
            let linked = fs::hard_link(&from, &to);
            let there = linked.or_else(|_| fs::copy(&from, &to).map(|_| ()));
            there.map_err(at(&to))?;
        }
        sync_tree(dir).map_err(at(dir))
    }
}

/// The path of an artifact that is a file of its own, below the directory.
fn external_path(hex: &str) -> String {
    format!("{EXTERNAL}/{hex}")
}

/// The message as it is when the run starts, in canonical form: everything that is
/// known then and has no record of its own.
fn start_message(inputs: &RunInputs, run: &Resolution) -> Result<Vec<u8>, Error> {
    let cat = catalog()?;
    let mut message = Builder::new_default();
    let mut to: hydrated_run_archive::Builder<'_> = message.init_root();
    to.set_archive_version(VERSION);
    to.set_run_uuid(&inputs.uuid);
    if let Some((note, keys)) = &inputs.parent {
        to.set_has_parent_checkpoint(true);
        put_note(to.reborrow().init_parent_checkpoint_note(), note, keys)?;
    }
    to.set_created_at_iso8601(iso8601(inputs.created)?);
    to.set_active_profile(named(run.profile.name())?);
    let mut list = to.reborrow().init_resolved_params(run.fields.len() as u32);
    for (index, field) in (0..).zip(run.fields.values()) {
        put_resolved(list.reborrow().get(index), cat, run, field)?;
    }
    let user = run.fields.values().filter(|field| is_user(field.status));
    let overridden: Vec<&str> = user.map(|field| field.key.as_str()).collect();
    to.set_overridden_canonical_keys(overridden.as_slice())?;
    let mut bypassed = overridden;
    bypassed.retain(|key| hidden_by(cat, &run.fields, key).is_some());
    to.set_bypassed_canonical_keys(bypassed.as_slice())?;
    to.set_config_file_chain(inputs.config_files.as_slice())?;
    to.set_redacted_cli_argv(redact_args(&inputs.args).as_slice())?;
    let read_by_layer: BTreeSet<String> = cat
        .params
        .iter()
        .map(|spec| Catalog::env_name(&spec.key))
        .collect();
    let environment = redact_env(inputs.environment.iter().map(|(name, value)| (name, value)));
    let mut list = to.init_environment_vars(environment.len() as u32);
    for (index, (name, value)) in (0..).zip(&environment) {
        let mut item = list.reborrow().get(index);
        item.set_name(name);
        item.set_value(value);
        item.set_consumed_by_layer(read_by_layer.contains(name));
        item.set_redacted(is_secret_key(name));
    }
    canonicalize(&write_message_to_words(&message))
}

/// The value before an edit and the one after it, as a record has them.
fn values(edit: &Edit) -> [ParamValue; 2] {
    [&edit.previous, &edit.next].map(|value| shown(&edit.key, value.clone()))
}

/// The record of a change of one parameter, the `number`-th of the run.
fn edit_record(
    number: u64,
    edit: &Edit,
    occasion: &Occasion,
    elapsed: Duration,
    state: Option<Hash>,
) -> Result<Vec<u8>, Error> {
    let key = edit.key.as_str();
    let mut message = Builder::new_default();
    let mut to: param_edit::Builder<'_> = message.init_root();
    to.set_edit_seq(number);
    to.set_outer_iteration(occasion.position.outer_iteration);
    to.set_inner_step(occasion.position.inner_step);
    to.set_force_eval_count(occasion.position.force_evaluations);
    // 64 bits of nanoseconds are 584 years.
    to.set_wall_time_nanoseconds(elapsed.as_nanos() as u64);
    to.set_canonical_key(key);
    to.set_component(component(key));
    let [previous, next] = values(edit);
    put_value(to.reborrow().init_old_value(), &previous)?;
    put_value(to.reborrow().init_new_value(), &next)?;
    if let Some(spec) = catalog()?.get(key) {
        to.set_unit(named(&spec.unit)?);
        to.set_mutability_tier(tier(spec.mutability));
    }
    to.set_origin(wire_origin(edit.origin)?);
    to.set_actor_or_hook_name(&occasion.actor);
    to.set_reason(&occasion.reason);
    let actions = transitions(&occasion.actions);
    let mut list = to.reborrow().init_state_actions_taken(actions.len() as u32);
    for (index, action) in (0..).zip(actions) {
        list.set(index, action);
    }
    if let Some(sha256) = state {
        to.set_state_blob_hex(rfc9162::hex(&sha256));
    }
    if let Some(cause) = &edit.derived_from {
        to.set_derived_from(cause);
    }
    let canonical = canonicalize(&write_message_to_words(&message))?;
    Ok(Kind::Edit.record(key, &canonical))
}

/// A time as `2026-12-22T22:36:13Z`.
fn iso8601(time: SystemTime) -> Result<String, Error> {
    let since = time.duration_since(UNIX_EPOCH).map_err(|_| {
        Error::message("run archive: a run cannot have started before the year 1970")
    })?;
    let (days, clock) = (since.as_secs() / 86_400, since.as_secs() % 86_400);
    // The calendar repeats after 400 years, or 146,097 days. Counted from the first of
    // March of the year 0, a leap day is the last day of its year.
    let days = days + 719_468;
    let (cycle, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (year, month) = match month {
        0..=9 => (400 * cycle + year, month + 3),
        _ => (400 * cycle + year + 1, month - 9),
    };
    let (hour, minute, second) = (clock / 3_600, clock / 60 % 60, clock % 60);
    Ok(format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z"
    ))
}

/// Names the file in the message of a failure.
fn at(path: &Path) -> impl Fn(io::Error) -> Error + '_ {
    move |err| Error::message(format!("run archive: {}: {err}", path.display()))
}

/// Writes a file so that it has either its old content or the new one, also when the
/// machine stops in between.
fn write_file(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let partial = path.with_extension("partial");
    let written = File::create(&partial)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| file.sync_all()))
        .and_then(|()| fs::rename(&partial, path));
    if written.is_err() {
        let _ = fs::remove_file(&partial);
    }
    let written = written.and_then(|()| path.parent().map_or(Ok(()), sync_dir));
    written.map_err(at(path))
}

/// Writes the names in a directory through to the disk.
fn sync_dir(path: &Path) -> io::Result<()> {
    // Not every system can open a directory.
    File::open(path).map_or(Ok(()), |dir| dir.sync_all())
}

/// Writes a directory through to the disk with everything in it.
fn sync_tree(path: &Path) -> io::Result<()> {
    if !path.is_dir() {
        // Some systems sync only a file that is open for writing.
        return File::options().write(true).open(path)?.sync_all();
    }
    for entry in fs::read_dir(path)? {
        sync_tree(&entry?.path())?;
    }
    sync_dir(path)
}

/// Passes bytes on and hashes them.
struct Hashing<W> {
    to: W,
    hasher: Sha256,
    size: u64,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.to.write(bytes)?;
        self.hasher.update(&bytes[..written]);
        self.size += written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.to.flush()
    }
}

/// Copies everything, and gives the number of bytes and their SHA-256.
fn copy_hashing<W: Write>(mut from: impl Read, to: W) -> io::Result<(u64, Hash, W)> {
    let mut to = Hashing {
        to,
        hasher: Sha256::new(),
        size: 0,
    };
    io::copy(&mut from, &mut to)?;
    to.flush()?;
    Ok((to.size, to.hasher.finalize().into(), to.to))
}

#[cfg(test)]
mod tests {
    use super::{copy_hashing, iso8601, run_origin, PACK};
    use crate::provenance_capnp::hydrated_run_archive;
    use crate::wire::text;
    use capnp::message::Builder;
    use std::time::{Duration, UNIX_EPOCH};

    // From `date -u -d @N +%FT%TZ`.
    #[test]
    fn a_time_is_written_in_the_gregorian_calendar() {
        for (seconds, expected) in [
            (0, "1970-01-01T00:00:00Z"),
            (951_782_400, "2000-02-29T00:00:00Z"),
            (1_709_251_199, "2024-02-29T23:59:59Z"),
            (1_735_689_599, "2024-12-31T23:59:59Z"),
            (1_735_689_600, "2025-01-01T00:00:00Z"),
            (4_107_542_399, "2100-02-28T23:59:59Z"),
            (4_107_542_400, "2100-03-01T00:00:00Z"),
        ] {
            let time = UNIX_EPOCH + Duration::from_secs(seconds);
            assert_eq!(iso8601(time).unwrap(), expected);
        }
        assert!(iso8601(UNIX_EPOCH - Duration::from_secs(1)).is_err());
    }

    #[test]
    fn a_run_is_named_by_a_uuid() {
        let uuid = "0b7c1f7e-2f0a-4a52-9f53-6f2c5a1f0c11";
        assert_eq!(
            run_origin(uuid).unwrap(),
            format!("rgconf.omnipotent.rpc/run/{uuid}")
        );
        for bad in ["", "run 1", &uuid.to_uppercase(), &uuid.replace('-', "0")] {
            assert!(run_origin(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_log_lies_where_the_schema_says() {
        let mut message = Builder::new_default();
        let archive: hydrated_run_archive::Builder<'_> = message.init_root();
        let path = archive.into_reader().get_sidecar_pack_rel_path();
        assert_eq!(text(path).unwrap(), PACK);
    }

    /// `abc`, one of the examples of FIPS 180-4.
    #[test]
    fn a_copy_has_the_bytes_and_their_hash() {
        let (size, sha256, copy) = copy_hashing(&b"abc"[..], Vec::new()).unwrap();
        assert_eq!((size, copy.as_slice()), (3, &b"abc"[..]));
        assert_eq!(
            rfc9162::hex(&sha256),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
