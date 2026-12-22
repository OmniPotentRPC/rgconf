// Copyright 2023--present rgconf developers

//! The provenance log: the bytes of its leaves, the roots over them, and what
//! comes back from a store.

use rfc9162_log::AuthenticatedLog as _;
use rfc9162_tiles::layout::MAX_ENTRY_LEN;
use rfc9162_tiles::{MemoryStore, PackStore, PosixStore, TileStore};
use rgconf::provenance::{message_bytes, record_bytes, BlobAppend, BLOB_MAGIC, MESSAGE_MAGIC};
use rgconf::ProvenanceLog;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

// The three roots come from a separate implementation of the leaf framings and
// of RFC 9162, section 2.1.1.

/// The three records of `append_three_records`.
const ROOT_OF_RECORDS: &str = "43d4e6fb0678084bb05ca7f3adbdc07de2a27c1b33bb9130111d97549bd96b62";
/// The same three, a message, and a record of 70,054 bytes.
const ROOT_OF_ALL: &str = "7f4d52bee00297f20eb351343bf9ad9db78da8b15cfa40bc6c0f115b6f411abe";
/// SHA-256 of nothing.
const ROOT_OF_NONE: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

/// The path of the blob that holds the long record of `ROOT_OF_ALL`.
const LONG_RECORD: &str = "blob/6c3588bdc4e9c159c40b826170e02bb3e7a465ec54afdd515b0feff11a7f70af";

fn append_three_records<S: TileStore>(log: &mut ProvenanceLog<S>) {
    log.append_record("config", "runtime.job", b"minimization")
        .unwrap();
    log.append_record("edit", "runtime.temperatureK", b"300")
        .unwrap();
    log.append_record("archive", "run.tar", &[0, 1]).unwrap();
}

/// A message with one struct of `data` words, the first of which is 7. The other
/// words are zero, so all of these messages have one value.
fn seven(data: u8) -> Vec<u8> {
    let mut out = vec![0, 0, 0, 0, data + 1, 0, 0, 0];
    out.extend_from_slice(&[0, 0, 0, 0, data, 0, 0, 0]);
    out.extend_from_slice(&[7, 0, 0, 0, 0, 0, 0, 0]);
    out.resize(out.len() + 8 * usize::from(data - 1), 0);
    out
}

fn append_all<S: TileStore>(log: &mut ProvenanceLog<S>) {
    append_three_records(log);
    let message = log.append_message("edit", "band.imageCount", TYPE_ID, &seven(3));
    assert_eq!(message.unwrap(), 3);
    let long = log.append_record("artifact", "log.txt", &[0x5a; 70_000]);
    assert_eq!(long.unwrap(), 4);
}

const TYPE_ID: u64 = 0x1122_3344_5566_7788;

fn indices<S: TileStore>(log: &ProvenanceLog<S>, key: &str) -> Vec<u64> {
    let found = log.store().find(key.as_bytes()).unwrap();
    found.iter().map(|located| located.entry.index).collect()
}

/// A directory that goes away with the test.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!(
            "rgconf-provenance-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        );
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn a_log_of_records_keeps_its_root() {
    let mut log = ProvenanceLog::open().unwrap();
    assert_eq!(log.root_hex(), ROOT_OF_NONE);
    append_three_records(&mut log);
    assert_eq!(log.root_hex(), ROOT_OF_RECORDS);
}

#[test]
fn messages_and_long_records_have_the_documented_leaves() {
    let mut log = ProvenanceLog::open().unwrap();
    append_all(&mut log);
    assert_eq!(log.root_hex(), ROOT_OF_ALL);
    assert_eq!(log.len(), 5);
    assert!(log.root_matches_rfc9162());
    for index in 0..5 {
        assert!(log.inclusion_ok(index), "entry {index}");
    }
    assert!(!log.inclusion_ok(5));
}

#[test]
fn an_empty_log_has_no_entry() {
    let log = ProvenanceLog::open().unwrap();
    assert!(log.is_empty());
    assert!(log.root_matches_rfc9162());
    assert!(!log.inclusion_ok(0));
    assert_eq!(log.record(0).unwrap(), None);
}

#[test]
fn a_message_leaf_depends_on_the_value_and_the_type_alone() {
    let root = |type_id: u64, message: &[u8]| {
        let mut log = ProvenanceLog::open().unwrap();
        let index = log.append_message("edit", "band.imageCount", type_id, message);
        assert_eq!(index.unwrap(), 0);
        (log.record(0).unwrap().unwrap(), log.root_hex())
    };
    let (leaf, short) = root(TYPE_ID, &seven(1));
    assert!(leaf.starts_with(MESSAGE_MAGIC.as_bytes()));
    assert_eq!(
        leaf,
        message_bytes("edit", "band.imageCount", TYPE_ID, &seven(1)[8..])
    );
    assert_eq!(root(TYPE_ID, &seven(9)).1, short);
    assert_ne!(root(TYPE_ID + 1, &seven(1)).1, short);

    let mut log = ProvenanceLog::open().unwrap();
    let cut = &seven(1)[..20];
    let err = log.append_message("edit", "band.imageCount", TYPE_ID, cut);
    assert!(err
        .unwrap_err()
        .to_string()
        .starts_with("Cap'n Proto message: "));
    assert!(log.is_empty());
}

#[test]
fn records_of_any_length_come_back() {
    let mut log = ProvenanceLog::open().unwrap();
    let frame = record_bytes("artifact", "band.con", b"").len();
    // The longest entry, one byte more, and a few bundles' worth.
    let lengths = [
        0,
        MAX_ENTRY_LEN - frame,
        MAX_ENTRY_LEN - frame + 1,
        3_000_000,
    ];
    let bodies = lengths.map(|length| (0..length).map(|at| at as u8).collect::<Vec<_>>());
    for (index, body) in bodies.iter().enumerate() {
        let at = log.append_record("artifact", "band.con", body).unwrap();
        assert_eq!(at, index as u64);
    }
    for (index, body) in bodies.iter().enumerate() {
        assert_eq!(
            log.record(index as u64).unwrap(),
            Some(record_bytes("artifact", "band.con", body))
        );
    }
    let entry = |index| {
        let lookups = log.store().index().unwrap();
        let entry = lookups.reader().get(index).unwrap();
        entry.unwrap()
    };
    assert_eq!(entry(1).len(), MAX_ENTRY_LEN);
    for index in [2, 3] {
        let pointer = entry(index);
        assert!(pointer.starts_with(BLOB_MAGIC.as_bytes()));
        assert!(pointer.len() < 128, "{} bytes", pointer.len());
    }
    assert!(log.root_matches_rfc9162());
    // The leaf of a long record has the keys of the record.
    assert_eq!(indices(&log, "param=band.con"), [0, 1, 2, 3]);
    assert_eq!(indices(&log, "kind=artifact"), [0, 1, 2, 3]);
}

#[test]
fn a_lookup_finds_every_framing_before_and_after_a_seal() {
    let mut log = ProvenanceLog::open().unwrap();
    assert_eq!(log.seal().unwrap(), None);
    append_all(&mut log);
    log.put_blob_and_append(b"not a record of this crate")
        .unwrap();
    let check = |log: &ProvenanceLog| {
        assert_eq!(indices(log, "kind=edit"), [1, 3]);
        assert_eq!(indices(log, "param=band.imageCount"), [3]);
        assert_eq!(indices(log, "param=log.txt"), [4]);
        assert_eq!(indices(log, "kind=unknown"), [5]);
        assert!(indices(log, "kind=sbom").is_empty());
    };
    check(&log);
    assert_eq!(log.seal().unwrap(), Some(6));
    check(&log);
    assert_eq!(log.seal().unwrap(), None);
    assert_eq!(log.len(), 7);
    assert!(log.root_matches_rfc9162());
    assert!(log.inclusion_ok(6));
}

#[test]
fn a_long_record_that_is_gone_or_changed_is_an_error() {
    let store = Arc::new(MemoryStore::new());
    let mut log = ProvenanceLog::on(Arc::clone(&store)).unwrap();
    append_all(&mut log);
    let intact = log.record(4).unwrap().unwrap();
    assert_eq!(intact, record_bytes("artifact", "log.txt", &[0x5a; 70_000]));

    let mut changed = store.get(LONG_RECORD).unwrap().unwrap();
    changed[100] ^= 1;
    store.put(LONG_RECORD, &changed).unwrap();
    let err = log.record(4).unwrap_err().to_string();
    assert_eq!(
        err,
        format!("rfc9162 log: the bytes at `{LONG_RECORD}` have another hash")
    );
    // The same record again puts the right bytes back.
    log.append_record("artifact", "log.txt", &[0x5a; 70_000])
        .unwrap();
    assert_eq!(log.record(4).unwrap(), Some(intact));

    assert!(store.delete(LONG_RECORD).unwrap());
    let err = log.record(4).unwrap_err().to_string();
    assert_eq!(
        err,
        format!("rfc9162 log: the record of entry 4 is missing at `{LONG_RECORD}`")
    );
    // The tree does not depend on the blob.
    assert!(log.root_matches_rfc9162());
}

#[test]
fn a_leaf_that_names_other_keys_than_its_record_is_an_error() {
    let mut log = ProvenanceLog::open().unwrap();
    append_all(&mut log);
    let lookups = log.store().index().unwrap();
    let mut pointer = lookups.reader().get(4).unwrap().unwrap();
    drop(lookups);
    let key = pointer
        .windows(7)
        .position(|window| window == b"log.txt")
        .unwrap();
    pointer[key] = b'L';
    let index = log.put_blob_and_append(&pointer).unwrap();
    assert_eq!(
        log.record(index).unwrap_err().to_string(),
        "rfc9162 log: entry 5 does not describe its record"
    );
}

#[test]
fn a_log_in_a_directory_or_a_pack_is_opened_again() {
    let scratch = Scratch::new();
    let directory = || PosixStore::open(scratch.0.join("log")).unwrap();
    let pack = || PackStore::open(scratch.0.join("pack")).unwrap();
    append_all(&mut ProvenanceLog::on(directory()).unwrap());
    append_all(&mut ProvenanceLog::on(pack()).unwrap());

    fn check<S: TileStore>(mut log: ProvenanceLog<S>) {
        assert_eq!(log.root_hex(), ROOT_OF_ALL);
        assert_eq!(
            log.record(4).unwrap(),
            Some(record_bytes("artifact", "log.txt", &[0x5a; 70_000]))
        );
        assert_eq!(log.append_record("edit", "last", b"").unwrap(), 5);
        assert!(log.root_matches_rfc9162());
        assert!(log.inclusion_ok(0) && log.inclusion_ok(5));
    }
    check(ProvenanceLog::on(pack()).unwrap());
    let first = ProvenanceLog::on(directory()).unwrap();
    let second = ProvenanceLog::on(directory());
    let err = second.map(|_| ()).unwrap_err().to_string();
    assert!(err.contains("lock"), "{err}");
    check(first);
}
