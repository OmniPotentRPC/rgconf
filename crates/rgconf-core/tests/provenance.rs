// Copyright 2023--present rgconf developers

//! The provenance log: the bytes of its leaves, the roots over them, and what
//! comes back from a store.

mod scratch;

use rfc9162_log::AuthenticatedLog as _;
use rfc9162_tiles::layout::MAX_ENTRY_LEN;
use rfc9162_tiles::{Checkpoint, MemoryStore, PackStore, PosixStore, SharedStore, TileStore};
use rgconf::provenance::{
    message_bytes, record_bytes, BlobAppend, SharedAppend, Signer, BLOB_MAGIC, MESSAGE_MAGIC,
};
use rgconf::ProvenanceLog;
use scratch::Scratch;
use std::sync::Arc;
use std::time::{Duration, Instant};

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
    let directory = || PosixStore::open(scratch.join("log")).unwrap();
    let pack = || PackStore::open(scratch.join("pack")).unwrap();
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

/// Longer than any writer here has a log.
const WAIT: Duration = Duration::from_secs(120);
/// For the turns that do not come.
const SHORT: Duration = Duration::from_millis(50);
/// What a writer says when its turn does not come.
const LOCKED: &str = "rfc9162 log: tiles: another writer holds .state/treeState.lock";

type AnyStore = Arc<dyn SharedStore + Send + Sync>;

/// Runs `test` on a log in memory and, where a lock on a file ends with its
/// process, on one in a directory and on one in a pack. `test` gets a function
/// that opens the store of the log again.
fn on_every_shared_store(test: impl Fn(&(dyn Fn() -> AnyStore + Sync))) {
    let memory = MemoryStore::new();
    test(&|| Arc::new(memory.clone()));
    #[cfg(all(unix, not(target_os = "solaris")))]
    {
        let scratch = Scratch::new();
        test(&|| Arc::new(PosixStore::open(scratch.join("log")).unwrap()));
        test(&|| Arc::new(PackStore::open_shared(scratch.join("pack")).unwrap()));
    }
}

#[test]
fn two_writers_make_the_log_that_one_makes_of_the_same_records() {
    on_every_shared_store(|open| {
        let mut first = ProvenanceLog::shared(open(), WAIT).unwrap();
        let mut second = ProvenanceLog::shared(open(), WAIT).unwrap();
        append_three_records(&mut first);
        // `first` stays open, and `second` goes on behind it.
        let message = second.append_message("edit", "band.imageCount", TYPE_ID, &seven(3));
        assert_eq!(message.unwrap(), 3);
        let long = record_bytes("artifact", "log.txt", &[0x5a; 70_000]);
        assert_eq!(first.append_shared(&long).unwrap(), 4);
        assert_eq!(first.root_hex(), ROOT_OF_ALL);
        assert!(first.root_matches_rfc9162());
        assert_eq!(first.record(4).unwrap(), Some(long));
        // Between its changes a writer knows the log as the last one left it.
        assert_eq!(second.len(), 4);
        assert!(second.root_matches_rfc9162());
        assert!(second.inclusion_ok(0) && second.inclusion_ok(3));
    });
}

#[test]
fn many_writers_lose_no_record() {
    const WRITERS: usize = 4;
    const RECORDS: usize = 20;
    // Every fifth record is longer than an entry can be.
    let record = |writer: usize, n: usize| {
        let length = if n % 5 == 0 { 70_000 } else { 10 };
        record_bytes("edit", &format!("writer.{writer}"), &vec![n as u8; length])
    };
    on_every_shared_store(|open| {
        let append = |writer: usize| {
            let mut log = ProvenanceLog::shared(open(), WAIT).unwrap();
            let append = |n| log.append_shared(&record(writer, n)).unwrap();
            (0..RECORDS).map(append).collect::<Vec<u64>>()
        };
        let told: Vec<Vec<u64>> = std::thread::scope(|scope| {
            let start = |writer| scope.spawn(move || append(writer));
            let writers: Vec<_> = (0..WRITERS).map(start).collect();
            writers.into_iter().map(|w| w.join().unwrap()).collect()
        });
        let log = ProvenanceLog::on(open()).unwrap();
        assert_eq!(log.len(), WRITERS * RECORDS);
        assert!(log.root_matches_rfc9162());
        for (writer, told) in told.iter().enumerate() {
            assert_eq!(&indices(&log, &format!("param=writer.{writer}")), told);
            for (n, index) in told.iter().enumerate() {
                assert_eq!(log.record(*index).unwrap(), Some(record(writer, n)));
            }
        }
    });
}

#[test]
fn a_seal_and_a_checkpoint_cover_the_records_of_every_writer() {
    let key = ed25519_dalek::SigningKey::from_bytes(&[1; 32]);
    let signer = Signer::new("example.org/run", key).unwrap();
    on_every_shared_store(|open| {
        let mut first = ProvenanceLog::shared(open(), WAIT).unwrap();
        let mut second = ProvenanceLog::shared(open(), WAIT).unwrap();
        assert_eq!(first.append_record("edit", "a", b"1").unwrap(), 0);
        assert_eq!(second.append_record("edit", "b", b"2").unwrap(), 1);
        assert_eq!(first.seal().unwrap(), Some(2));
        assert_eq!(indices(&first, "kind=edit"), [0, 1]);
        // Nothing is left to seal, which `second` learns when it looks.
        assert_eq!(second.seal().unwrap(), None);
        assert_eq!(second.append_record("edit", "c", b"3").unwrap(), 3);

        let note = first.checkpoint(&signer).unwrap();
        let tree = Checkpoint::parse(&note.text).unwrap();
        // Three records and two runs of keys.
        assert_eq!(tree.size, 5);
        assert_eq!(rfc9162::hex(&tree.root), first.root_hex());
        assert_eq!(indices(&first, "kind=edit"), [0, 1, 3]);
        assert_eq!(second.checkpoint(&signer).unwrap().text, note.text);
        assert_eq!(indices(&second, "kind=edit"), [0, 1, 3]);
        assert!(second.root_matches_rfc9162());
    });
}

#[test]
fn a_log_that_keeps_others_out_is_not_a_shared_one() {
    on_every_shared_store(|open| {
        let mut alone = ProvenanceLog::on(open()).unwrap();
        assert_eq!(
            alone.append_shared(b"a record").unwrap_err().to_string(),
            "rfc9162 log: this log keeps other writers out while it is open; \
             `ProvenanceLog::shared` opens one that does not"
        );
        assert!(alone.is_empty());
        let beside = ProvenanceLog::shared(open(), SHORT);
        assert_eq!(beside.map(|_| ()).unwrap_err().to_string(), LOCKED);
        drop(alone);

        let mut shared = ProvenanceLog::shared(open(), SHORT).unwrap();
        assert_eq!(shared.append_shared(b"a record").unwrap(), 0);
        // A writer that is open and does nothing keeps nobody out.
        assert_eq!(ProvenanceLog::on(open()).unwrap().len(), 1);
    });
}

#[test]
fn a_writer_waits_for_its_turn_as_long_as_it_was_told() {
    let long = vec![0; MAX_ENTRY_LEN + 1];
    let records = [&b"a record"[..], &long];
    on_every_shared_store(|open| {
        let mut log = ProvenanceLog::shared(open(), SHORT).unwrap();
        let other = open();
        let turn = other.turn(WAIT).unwrap();
        let start = Instant::now();
        for record in records {
            let err = log.append_shared(record).unwrap_err().to_string();
            assert_eq!(err, LOCKED);
        }
        // A pack that is not told otherwise waits for 30 s.
        let waited = start.elapsed();
        assert!(waited < Duration::from_secs(15), "{waited:?}");
        drop(turn);
        for (index, record) in records.iter().enumerate() {
            assert_eq!(log.append_shared(record).unwrap(), index as u64);
        }
    });
}
