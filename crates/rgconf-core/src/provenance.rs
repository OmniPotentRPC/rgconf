// Copyright 2023--present rgconf developers

//! Provenance leaves are RFC 9162 hashes from the `rfc9162` crate.
//!
//! rgconf does not hash a leaf itself. It builds the record bytes and appends
//! them to `rfc9162_log::Store`, which hashes them. A log has three kinds of
//! entries besides the run manifests of the store:
//!
//! - `rgconf-leaf/v2`: kind, key and a body of length-prefixed fields.
//! - `rgconf-leaf/v3`: kind, key, the id of a Cap'n Proto type and a message of
//!   that type in its canonical form ([`crate::canonical`]).
//! - `rgconf-blob/v1`: stands for a record that is longer than an entry can be.
//!   It has the record's kind and key, its SHA-256 and its length. The record
//!   lies next to the log under `blob/<sha256>`.

use crate::canonical::canonicalize;
use crate::edit::ParamEdit;
use crate::error::Error;
use crate::redact::{is_secret_key, REDACTED};
use crate::resolve::{Resolution, ResolvedField};
use crate::sbom::Component;
use crate::value::ParamValue;
use rfc9162_log::{AuthenticatedLog, Store};
use rfc9162_tiles::index::identity;
use rfc9162_tiles::layout::{Layout, MAX_ENTRY_LEN, TILE_WIDTH};
use rfc9162_tiles::{Hash, MemoryStore, Reader, SharedStore, TileStore};
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

/// A signed checkpoint, the key that signs one and the key that checks one.
pub use rfc9162_tiles::{Note, Signer, Verifier};

/// Length-prefixed leaf framing. v1 separated kind, key, and body with newlines,
/// so a newline in any field aliased a different record.
pub const LEAF_MAGIC: &str = "rgconf-leaf/v2\n";

/// Framing of a leaf that holds a Cap'n Proto message: kind and key with their
/// lengths, the 64-bit id of the message's type, and the canonical message up to
/// the end. The id keeps equal bytes of two types apart.
pub const MESSAGE_MAGIC: &str = "rgconf-leaf/v3\n";

/// Framing of a leaf that stands for a longer record: kind and key with their
/// lengths, the SHA-256 of the record, and its length.
pub const BLOB_MAGIC: &str = "rgconf-blob/v1\n";

/// What rgconf still needs from `stackhands/rfc9162` v0.15.0.
pub const UPSTREAM_PATCHES: &[(&str, &str)] = &[(
    "rfc9162-c-abi and rfc9162-py",
    "C and Python bindings for the log belong in the rfc9162 repository. rgconf does not ship a second copy.",
)];

/// The canonical bytes a leaf holds for a Cap'n Proto message.
pub trait CanonicalLeaf {
    /// `message` is in the standard stream framing. The result is the canonical
    /// form: one segment without a segment table.
    fn capnp_canonical(&self, message: &[u8]) -> Result<Vec<u8>, Error>;
}

/// Appending a record of any length.
pub trait BlobAppend {
    /// Appends a record, or the leaf that stands for it when it is longer than an
    /// entry can be. Gives the index of the leaf.
    fn put_blob_and_append(&mut self, bytes: &[u8]) -> Result<u64, Error>;
}

/// Appending to a log that has other writers.
pub trait SharedAppend {
    /// Appends a record of any length behind what the other writers have
    /// appended, and gives the index of its leaf. The writer has the log for
    /// this one append and holds nothing afterwards. An error for a log that
    /// keeps other writers out while it is open.
    fn append_shared(&mut self, bytes: &[u8]) -> Result<u64, Error>;
}

/// The provenance log of one run, in memory or on a tile store.
pub struct ProvenanceLog<S: TileStore = MemoryStore> {
    store: Store<S>,
}

impl ProvenanceLog {
    /// An empty log in memory.
    pub fn open() -> Result<Self, Error> {
        Self::on(MemoryStore::new())
    }
}

impl<S: TileStore> ProvenanceLog<S> {
    /// The log in `store`, or a new one when the store is empty. No other writer
    /// can open it until this one is dropped.
    pub fn on(store: S) -> Result<Self, Error> {
        let store = Store::open(store, Arc::new(leaf_keys)).map_err(log_error)?;
        Ok(Self { store })
    }

    /// The log in `store` as one of several writers, in this process or in
    /// others. A change waits up to `wait` for the log, goes behind what the
    /// other writers did, and gives the log back. Between its changes this
    /// writer knows the log as its last change left it.
    ///
    /// A pack has to come from `PackStore::open_shared`, because one from
    /// `PackStore::open` is for one process. On Windows and Solaris a log in
    /// files is an error: they have no lock that ends with its process.
    pub fn shared(store: S, wait: Duration) -> Result<Self, Error>
    where
        S: SharedStore,
    {
        let store = Store::open_concurrent(store, Arc::new(leaf_keys), wait).map_err(log_error)?;
        Ok(Self { store })
    }

    /// The log below the records, for lookups, seals and checkpoints. Records are
    /// found under the keys `kind=<kind>` and `param=<key>`.
    pub fn store(&self) -> &Store<S> {
        &self.store
    }

    pub fn append_record(&mut self, kind: &str, key: &str, body: &[u8]) -> Result<u64, Error> {
        self.put_blob_and_append(&record_bytes(kind, key, body))
    }

    /// Appends a Cap'n Proto message of the type `type_id`, given in the standard
    /// stream framing, in its canonical form.
    pub fn append_message(
        &mut self,
        kind: &str,
        key: &str,
        type_id: u64,
        message: &[u8],
    ) -> Result<u64, Error> {
        let canonical = self.capnp_canonical(message)?;
        self.put_blob_and_append(&message_bytes(kind, key, type_id, &canonical))
    }

    pub fn append_config(&mut self, resolution: &Resolution) -> Result<u64, Error> {
        let mut profile_body = Vec::new();
        push_len_bytes(&mut profile_body, resolution.profile.name().as_bytes());
        // Key order is part of the Merkle root. Sort explicitly so a HashMap
        // (or any other unordered map) cannot change the leaf sequence.
        let mut fields: Vec<(&String, &ResolvedField)> = resolution.fields.iter().collect();
        fields.sort_by(|left, right| left.0.cmp(right.0));
        let mut records = vec![record_bytes("config", "profile", &profile_body)];
        for (key, field) in fields {
            records.push(record_bytes("config", key, &config_field_body(key, field)));
        }
        Ok(self.append_records(records)?.end - 1)
    }

    pub fn append_sbom(&mut self, components: &[Component]) -> Result<u64, Error> {
        self.append_record("sbom", "cyclonedx", &sbom_body(components))
    }

    pub fn append_archive(&mut self, name: &str, digest: &[u8]) -> Result<u64, Error> {
        self.append_record("archive", name, digest)
    }

    pub fn append_edit(&mut self, edit: &ParamEdit) -> Result<u64, Error> {
        self.append_record("edit", &edit.key, &edit_body(edit))
    }

    /// The bytes of the record at `index`: the entry, or the blob it stands for.
    /// Nothing past the end of the log.
    pub fn record(&self, index: u64) -> Result<Option<Vec<u8>>, Error> {
        let entry = self.reader()?.get(index).map_err(tiles_error)?;
        entry
            .map(|entry| record_of(self.store.writer().store(), index, entry))
            .transpose()
    }

    /// Sorts the keys of the records since the last seal into a run, so that a
    /// lookup does not read these records one by one. The run gets an entry of its
    /// own, whose index comes back; nothing when no record was appended since.
    /// The records of every writer of a shared log count.
    pub fn seal(&mut self) -> Result<Option<u64>, Error> {
        self.in_one_turn(seal_tail)
    }

    /// Seals the log and publishes a checkpoint of it that `signer` signs. The name
    /// of the signer is the origin of the log. The checkpoint of a shared log
    /// covers the records of every writer.
    pub fn checkpoint(&mut self, signer: &Signer) -> Result<Note, Error> {
        self.in_one_turn(|store| {
            seal_tail(store)?;
            let log = store.writer();
            log.checkpoint(signer, signer.name()).map_err(tiles_error)
        })
    }

    /// Does `change` while no other writer of a shared log can do anything, on
    /// the log as all of them left it. A log from [`on`](Self::on) is held anyway.
    fn in_one_turn<T>(
        &mut self,
        change: impl FnOnce(&mut Store<S>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        self.store.hold().map_err(log_error)?;
        let done = change(&mut self.store);
        self.store.release();
        done
    }

    /// Whether the root of the log is the RFC 9162 root of the entries that its
    /// store gives back.
    pub fn root_matches_rfc9162(&self) -> bool {
        self.leaf_hashes()
            .is_ok_and(|hashes| rfc9162::root(&hashes) == self.store.root())
    }

    pub fn root_hex(&self) -> String {
        rfc9162::hex(&self.store.root())
    }

    pub fn inclusion_ok(&self, index: usize) -> bool {
        self.check_inclusion(index).is_ok_and(|proven| proven)
    }

    /// The number of entries.
    pub fn len(&self) -> usize {
        // An entry takes more than one byte of the store, so the count of a log
        // that this process could write fits.
        self.store.size() as usize
    }

    pub fn is_empty(&self) -> bool {
        self.store.size() == 0
    }

    fn reader(&self) -> Result<Reader<&S>, Error> {
        let writer = self.store.writer();
        reader_at(writer.store(), writer.size(), writer.root())
    }

    fn leaf_hashes(&self) -> Result<Vec<Hash>, Error> {
        let mut hashes = Vec::with_capacity(self.len());
        each_entry(&self.reader()?, 0, |_, entry| {
            hashes.push(rfc9162::leaf_hash(&entry));
            Ok(())
        })?;
        Ok(hashes)
    }

    fn check_inclusion(&self, index: usize) -> Result<bool, Error> {
        let reader = self.reader()?;
        let at = index as u64;
        let (Some(entry), Some(path)) = (
            reader.get(at).map_err(tiles_error)?,
            reader.inclusion(at).map_err(tiles_error)?,
        ) else {
            return Ok(false);
        };
        Ok(rfc9162::verify_inclusion(
            &rfc9162::leaf_hash(&entry),
            index,
            self.len(),
            &path,
            &self.root_hex(),
        ))
    }

    /// Appends records in one write, those that are too long as blobs.
    pub(crate) fn append_records(&mut self, records: Vec<Vec<u8>>) -> Result<Range<u64>, Error> {
        if records.iter().all(|record| record.len() <= MAX_ENTRY_LEN) {
            return self.store.append_batch(records).map_err(log_error);
        }
        // Outside of a turn a pack would wait for its blobs as long as it was
        // opened to, and not as long as this log was.
        self.in_one_turn(|store| {
            let mut entries = Vec::with_capacity(records.len());
            for record in records {
                // The blob goes first. An append that fails leaves a blob that no
                // leaf names, and never a leaf without its blob.
                if record.len() > MAX_ENTRY_LEN {
                    store.put_blob(&record).map_err(log_error)?;
                }
                entries.push(entry_of(record));
            }
            store.append_batch(entries).map_err(log_error)
        })
    }

    /// Stores bytes under their SHA-256 next to the log and gives the hash.
    pub fn put_blob(&self, bytes: &[u8]) -> Result<Hash, Error> {
        self.store.put_blob(bytes).map_err(log_error)
    }

    /// The bytes with this SHA-256, checked against it, when the log has them.
    pub fn blob(&self, sha256: &Hash) -> Result<Option<Vec<u8>>, Error> {
        read_blob(self.store.writer().store(), sha256)
    }
}

/// Seals the entries since the last seal, when there are any.
fn seal_tail<S: TileStore>(store: &mut Store<S>) -> Result<Option<u64>, Error> {
    let last = store.size().checked_sub(1);
    let mut runs = store.live_runs().iter();
    if last.is_none() || runs.any(|run| run.manifest_index == last) {
        return Ok(None);
    }
    Ok(store.seal().map_err(log_error)?.manifest_index)
}

/// The entry of a record: the record, or the leaf that stands for it when it is
/// longer than an entry can be.
pub(crate) fn entry_of(record: Vec<u8>) -> Vec<u8> {
    if record.len() <= MAX_ENTRY_LEN {
        return record;
    }
    BlobPointer::to(&record, identity(&record)).bytes()
}

/// The record of an entry of the log in `store`: the entry, or the blob it stands
/// for.
pub(crate) fn record_of<S: TileStore>(
    store: &S,
    index: u64,
    entry: Vec<u8>,
) -> Result<Vec<u8>, Error> {
    let Some(pointer) = BlobPointer::parse(&entry) else {
        return Ok(entry);
    };
    let record = read_blob(store, &pointer.sha256)?.ok_or_else(|| {
        Error::message(format!(
            "rfc9162 log: the record of entry {index} is missing at `{}`",
            blob_path(&pointer.sha256)
        ))
    })?;
    // The keys of the leaf are what a lookup trusts, so they have to be the
    // keys of the record.
    if pointer != BlobPointer::to(&record, pointer.sha256) {
        return Err(Error::message(format!(
            "rfc9162 log: entry {index} does not describe its record"
        )));
    }
    Ok(record)
}

/// The bytes that `store` has under their SHA-256, checked against it.
pub(crate) fn read_blob<S: TileStore>(store: &S, sha256: &Hash) -> Result<Option<Vec<u8>>, Error> {
    let path = blob_path(sha256);
    match store.get(&path).map_err(store_error)? {
        Some(bytes) if identity(&bytes) == *sha256 => Ok(Some(bytes)),
        Some(_) => Err(Error::message(format!(
            "rfc9162 log: the bytes at `{path}` have another hash"
        ))),
        None => Ok(None),
    }
}

/// Reads the first `size` entries of the log in `store` and checks them against
/// `root`.
pub(crate) fn reader_at<S: TileStore>(store: S, size: u64, root: Hash) -> Result<Reader<S>, Error> {
    Reader::at(store, size, root, Box::new(leaf_keys)).map_err(tiles_error)
}

/// Goes through the entries of a log in order, from `start` on. Every bundle is read
/// once.
pub(crate) fn each_entry<S: TileStore>(
    reader: &Reader<S>,
    start: u64,
    mut see: impl FnMut(u64, Vec<u8>) -> Result<(), Error>,
) -> Result<(), Error> {
    let layout = Layout::new(reader.size());
    let partial = u64::from(layout.partial_bundle_width() > 0);
    for bundle in start / TILE_WIDTH..layout.full_bundles() + partial {
        let entries = reader.bundle(bundle).map_err(tiles_error)?;
        for (index, entry) in (bundle * TILE_WIDTH..).zip(entries) {
            if index >= start {
                see(index, entry)?;
            }
        }
    }
    Ok(())
}

impl<S: TileStore> CanonicalLeaf for ProvenanceLog<S> {
    fn capnp_canonical(&self, message: &[u8]) -> Result<Vec<u8>, Error> {
        canonicalize(message)
    }
}

impl<S: TileStore> BlobAppend for ProvenanceLog<S> {
    fn put_blob_and_append(&mut self, bytes: &[u8]) -> Result<u64, Error> {
        Ok(self.append_records(vec![bytes.to_vec()])?.start)
    }
}

impl<S: TileStore> SharedAppend for ProvenanceLog<S> {
    fn append_shared(&mut self, bytes: &[u8]) -> Result<u64, Error> {
        // Outside of a change only a log from `on` or `open` is held.
        if self.store.writer().held() {
            return Err(Error::message(
                "rfc9162 log: this log keeps other writers out while it is open; `ProvenanceLog::shared` opens one that does not",
            ));
        }
        self.put_blob_and_append(bytes)
    }
}

/// A leaf that stands for a record in a blob.
#[derive(Debug, PartialEq, Eq)]
struct BlobPointer {
    kind: Vec<u8>,
    key: Vec<u8>,
    sha256: Hash,
    length: u64,
}

impl BlobPointer {
    /// The leaf for `record`, with the record's own kind and key.
    fn to(record: &[u8], sha256: Hash) -> Self {
        let (kind, key) = match take_record(record) {
            Some((kind, key, _)) => (kind.to_vec(), key.to_vec()),
            None => (UNKNOWN_KIND.to_vec(), Vec::new()),
        };
        Self {
            kind,
            key,
            sha256,
            length: record.len() as u64,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = BLOB_MAGIC.as_bytes().to_vec();
        push_len_bytes(&mut out, &self.kind);
        push_len_bytes(&mut out, &self.key);
        out.extend_from_slice(&self.sha256);
        out.extend_from_slice(&self.length.to_be_bytes());
        out
    }

    fn parse(entry: &[u8]) -> Option<Self> {
        let rest = entry.strip_prefix(BLOB_MAGIC.as_bytes())?;
        let (kind, rest) = take_len(rest)?;
        let (key, rest) = take_len(rest)?;
        let (sha256, length) = rest.split_at_checked(32)?;
        Some(Self {
            kind: kind.to_vec(),
            key: key.to_vec(),
            sha256: sha256.try_into().ok()?,
            length: u64::from_be_bytes(length.try_into().ok()?),
        })
    }
}

/// The path of a blob in a tile store, where `rfc9162_log::Store::put_blob` writes it.
fn blob_path(sha256: &Hash) -> String {
    format!("blob/{}", rfc9162::hex(sha256))
}

/// The leaf of a canonical Cap'n Proto message. `canonical` is one segment
/// without a segment table.
pub fn message_bytes(kind: &str, key: &str, type_id: u64, canonical: &[u8]) -> Vec<u8> {
    let mut out = MESSAGE_MAGIC.as_bytes().to_vec();
    push_len_bytes(&mut out, kind.as_bytes());
    push_len_bytes(&mut out, key.as_bytes());
    out.extend_from_slice(&type_id.to_be_bytes());
    out.extend_from_slice(canonical);
    out
}

/// The parts of a record that [`message_bytes`] made, but for its key.
#[cfg(feature = "capnp-wire")]
pub(crate) struct MessageRecord<'a> {
    pub(crate) kind: &'a str,
    pub(crate) type_id: u64,
    pub(crate) canonical: &'a [u8],
}

#[cfg(feature = "capnp-wire")]
impl<'a> MessageRecord<'a> {
    pub(crate) fn parse(record: &'a [u8]) -> Option<Self> {
        if !record.starts_with(MESSAGE_MAGIC.as_bytes()) {
            return None;
        }
        let (kind, _, rest) = take_record(record)?;
        let (type_id, canonical) = rest.split_first_chunk()?;
        Some(Self {
            kind: std::str::from_utf8(kind).ok()?,
            type_id: u64::from_be_bytes(*type_id),
            canonical,
        })
    }
}

pub fn record_bytes(kind: &str, key: &str, body: &[u8]) -> Vec<u8> {
    let mut out = LEAF_MAGIC.as_bytes().to_vec();
    push_len_bytes(&mut out, kind.as_bytes());
    push_len_bytes(&mut out, key.as_bytes());
    push_len_bytes(&mut out, body);
    out
}

fn push_len_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    // `usize` fits in `u64` on every platform this crate targets, so the
    // length prefix is the exact byte count and cannot alias a shorter field.
    out.extend_from_slice(&(bytes.len() as u64).to_be_bytes());
    out.extend_from_slice(bytes);
}

fn take_len(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let (len_bytes, rest) = input.split_at_checked(8)?;
    let mut buf = [0u8; 8];
    buf.copy_from_slice(len_bytes);
    let len = usize::try_from(u64::from_be_bytes(buf)).ok()?;
    let (field, rest) = rest.split_at_checked(len)?;
    Some((field, rest))
}

/// The kind of an entry that is not a record of this crate.
const UNKNOWN_KIND: &[u8] = b"unknown";

/// Kind, key and the bytes behind them of any of the three framings.
fn take_record(entry: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let rest = [LEAF_MAGIC, MESSAGE_MAGIC, BLOB_MAGIC]
        .iter()
        .find_map(|magic| entry.strip_prefix(magic.as_bytes()))?;
    let (kind, rest) = take_len(rest)?;
    let (key, rest) = take_len(rest)?;
    Some((kind, key, rest))
}

fn leaf_keys(entry: &[u8]) -> Vec<Vec<u8>> {
    let (kind, key) = match take_record(entry) {
        Some((kind, key, _)) => (kind, key),
        None => (UNKNOWN_KIND, &b""[..]),
    };
    let kind = String::from_utf8_lossy(kind);
    let key = String::from_utf8_lossy(key);
    vec![
        format!("kind={kind}").into_bytes(),
        format!("param={key}").into_bytes(),
    ]
}

fn config_field_body(key: &str, field: &ResolvedField) -> Vec<u8> {
    let mut out = Vec::new();
    push_len_bytes(&mut out, field.status.name().as_bytes());
    push_len_bytes(&mut out, field.layer.name().as_bytes());
    if is_secret_key(key) {
        push_len_bytes(&mut out, REDACTED.as_bytes());
        push_len_bytes(&mut out, REDACTED.as_bytes());
        return out;
    }
    out.extend_from_slice(&encode_value(&field.value));
    out
}

fn encode_value(value: &ParamValue) -> Vec<u8> {
    let mut out = Vec::new();
    match value {
        ParamValue::Unset => push_len_bytes(&mut out, b"unset"),
        ParamValue::Bool(bit) => {
            push_len_bytes(&mut out, b"bool");
            push_len_bytes(&mut out, if *bit { b"true" } else { b"false" });
        }
        ParamValue::Int(number) => {
            push_len_bytes(&mut out, b"int");
            push_len_bytes(&mut out, number.to_string().as_bytes());
        }
        ParamValue::Uint(number) => {
            push_len_bytes(&mut out, b"uint");
            push_len_bytes(&mut out, number.to_string().as_bytes());
        }
        ParamValue::Float(number) => {
            push_len_bytes(&mut out, b"float");
            push_len_bytes(&mut out, canonical_f64(*number).as_bytes());
        }
        ParamValue::Text(text) => {
            push_len_bytes(&mut out, b"text");
            push_len_bytes(&mut out, text.as_bytes());
        }
        ParamValue::IntList(items) => {
            push_len_bytes(&mut out, b"intlist");
            push_counted(&mut out, items.len());
            for item in items {
                push_len_bytes(&mut out, item.to_string().as_bytes());
            }
        }
        ParamValue::FloatList(items) => {
            push_len_bytes(&mut out, b"floatlist");
            push_counted(&mut out, items.len());
            for item in items {
                push_len_bytes(&mut out, canonical_f64(*item).as_bytes());
            }
        }
        ParamValue::TextList(items) => {
            push_len_bytes(&mut out, b"textlist");
            push_counted(&mut out, items.len());
            for item in items {
                push_len_bytes(&mut out, item.as_bytes());
            }
        }
    }
    out
}

fn push_counted(out: &mut Vec<u8>, count: usize) {
    push_len_bytes(out, count.to_string().as_bytes());
}

/// Finite values use IEEE-754 bit hex. `-0.0` collapses to `+0`, and every
/// NaN payload collapses to `nan`, so Display spelling cannot move the root.
fn canonical_f64(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value.is_sign_negative() {
            "-inf".to_string()
        } else {
            "inf".to_string()
        };
    }
    let canonical = if value == 0.0 { 0.0 } else { value };
    format!("0x{:016x}", canonical.to_bits())
}

fn sbom_body(components: &[Component]) -> Vec<u8> {
    let mut order: Vec<usize> = (0..components.len()).collect();
    order.sort_by(|&left, &right| {
        let a = &components[left];
        let b = &components[right];
        (&a.purl, &a.name, &a.version).cmp(&(&b.purl, &b.name, &b.version))
    });
    let mut body = Vec::new();
    for index in order {
        let component = &components[index];
        push_len_bytes(&mut body, component.purl.as_bytes());
        push_len_bytes(&mut body, component.name.as_bytes());
        push_len_bytes(&mut body, component.version.as_bytes());
    }
    body
}

fn edit_body(edit: &ParamEdit) -> Vec<u8> {
    let mut out = Vec::new();
    push_len_bytes(&mut out, edit.key.as_bytes());
    if is_secret_key(&edit.key) {
        push_len_bytes(&mut out, REDACTED.as_bytes());
        push_len_bytes(&mut out, REDACTED.as_bytes());
    } else {
        push_len_bytes(&mut out, edit.previous.as_bytes());
        push_len_bytes(&mut out, edit.next.as_bytes());
    }
    push_len_bytes(&mut out, edit.origin.name().as_bytes());
    for action in &edit.actions {
        push_len_bytes(&mut out, action.name().as_bytes());
    }
    out
}

pub(crate) fn log_error(err: rfc9162_log::Error) -> Error {
    Error::message(format!("rfc9162 log: {err}"))
}

pub(crate) fn tiles_error(err: rfc9162_tiles::Error) -> Error {
    log_error(err.into())
}

pub(crate) fn store_error(err: std::io::Error) -> Error {
    log_error(err.into())
}

#[cfg(test)]
mod tests {
    use super::{canonical_f64, record_bytes, sbom_body};
    use crate::sbom::Component;

    #[test]
    fn newline_in_kind_or_key_does_not_alias_another_leaf() {
        let left = record_bytes("config", "a\nb", b"c");
        let right = record_bytes("config\na", "b", b"c");
        assert_ne!(left, right);
        let purl_newline = sbom_body(&[
            Component {
                name: "a".into(),
                version: "1".into(),
                purl: "pkg:generic/a\nb".into(),
            },
            Component {
                name: "c".into(),
                version: "1".into(),
                purl: "pkg:generic/c".into(),
            },
        ]);
        let split = sbom_body(&[
            Component {
                name: "a".into(),
                version: "1".into(),
                purl: "pkg:generic/a".into(),
            },
            Component {
                name: "b".into(),
                version: "1".into(),
                purl: "pkg:generic/c".into(),
            },
        ]);
        assert_ne!(purl_newline, split);
    }

    #[test]
    fn negative_zero_and_nan_payloads_share_one_spelling() {
        assert_eq!(canonical_f64(0.0), canonical_f64(-0.0));
        assert_eq!(
            canonical_f64(f64::NAN),
            canonical_f64(f64::from_bits(0x7ff8_0000_0000_0001))
        );
        assert_ne!(canonical_f64(1.0), canonical_f64(-1.0));
    }

    #[test]
    fn sbom_component_order_does_not_change_the_leaf() {
        let forward = sbom_body(&[
            Component {
                name: "b".into(),
                version: "2".into(),
                purl: "pkg:cargo/b@2".into(),
            },
            Component {
                name: "a".into(),
                version: "1".into(),
                purl: "pkg:cargo/a@1".into(),
            },
        ]);
        let backward = sbom_body(&[
            Component {
                name: "a".into(),
                version: "1".into(),
                purl: "pkg:cargo/a@1".into(),
            },
            Component {
                name: "b".into(),
                version: "2".into(),
                purl: "pkg:cargo/b@2".into(),
            },
        ]);
        assert_eq!(forward, backward);
    }
}
