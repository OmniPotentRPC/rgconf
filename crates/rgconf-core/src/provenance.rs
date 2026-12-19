// Copyright 2023--present rgconf developers

//! Provenance leaves are RFC 9162 hashes from the `rfc9162` crate.
//!
//! rgconf does not hash a leaf itself. It builds the record bytes, then
//! calls `rfc9162::leaf_hash` and appends those bytes to `rfc9162_log::Store`.
//! Three operations the log does not offer yet are traits that return
//! [`Error::UpstreamPatch`].

use crate::edit::ParamEdit;
use crate::error::Error;
use crate::redact::is_secret_key;
use crate::resolve::{Resolution, ResolvedField};
use crate::sbom::Component;
use crate::value::ParamValue;
use rfc9162_log::{AuthenticatedLog, Store};
use rfc9162_tiles::layout::MAX_ENTRY_LEN;
use rfc9162_tiles::MemoryStore;
use std::sync::Arc;

/// Length-prefixed leaf framing. v1 separated kind, key, and body with newlines,
/// so a newline in any field aliased a different record.
pub const LEAF_MAGIC: &str = "rgconf-leaf/v2\n";

/// Generic patches `stackhands/rfc9162` v0.11.0 needs before rgconf can drop
/// these stubs. None of them are implemented here.
pub const UPSTREAM_PATCHES: &[(&str, &str)] = &[
    (
        "rfc9162::canonicalize_capnp",
        "leaf_hash hashes the bytes it is given. It does not canonicalize a Cap'n Proto message. Add a function that packs segments, lands pointers, and drops trailing zeroes, and have callers hash that result.",
    ),
    (
        "rfc9162_log::Store::put_blob_and_append",
        "append refuses an entry longer than 65535 bytes. Add a method that stores the bytes as a blob and appends a short pointer leaf, returning that leaf's index. Sidecar::put already writes a file and does not do this.",
    ),
    (
        "rfc9162_tiles::Writer::append_shared",
        "Writer holds treeState.lock from open until drop. Add an append that does not keep that lock across idle time, so two tasks can append without a private lock copy.",
    ),
    (
        "rfc9162-c-abi and rfc9162-py",
        "C and Python bindings for the log belong in the rfc9162 repository. rgconf does not ship a second copy.",
    ),
];

/// Cap'n Proto canonicalization is an upstream gap. Calling this is the stub.
pub trait CanonicalLeaf {
    fn capnp_canonical(&self, message: &[u8]) -> Result<Vec<u8>, Error>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct MissingCapnpCanonicalization;

impl CanonicalLeaf for MissingCapnpCanonicalization {
    fn capnp_canonical(&self, _message: &[u8]) -> Result<Vec<u8>, Error> {
        Err(Error::UpstreamPatch {
            function: UPSTREAM_PATCHES[0].0,
            detail: UPSTREAM_PATCHES[0].1,
        })
    }
}

/// Appending a record longer than the tile entry limit.
pub trait BlobAppend {
    fn put_blob_and_append(&mut self, bytes: &[u8]) -> Result<u64, Error>;
}

/// An append that does not hold the writer lock across idle time.
pub trait SharedAppend {
    fn append_shared(&mut self, bytes: &[u8]) -> Result<u64, Error>;
}

pub struct ProvenanceLog {
    store: Store<MemoryStore>,
    bodies: Vec<Vec<u8>>,
    hashes: Vec<[u8; 32]>,
}

impl ProvenanceLog {
    pub fn open() -> Result<Self, Error> {
        let keys = Arc::new(|entry: &[u8]| leaf_keys(entry));
        let store = Store::open(MemoryStore::new(), keys).map_err(log_error)?;
        Ok(Self {
            store,
            bodies: Vec::new(),
            hashes: Vec::new(),
        })
    }

    pub fn append_record(&mut self, kind: &str, key: &str, body: &[u8]) -> Result<u64, Error> {
        let material = record_bytes(kind, key, body);
        self.append_material(material)
    }

    pub fn append_config(&mut self, resolution: &Resolution) -> Result<u64, Error> {
        let mut profile_body = Vec::new();
        push_len_bytes(&mut profile_body, resolution.profile.name().as_bytes());
        let mut last = self.append_record("config", "profile", &profile_body)?;
        // Key order is part of the Merkle root. Sort explicitly so a HashMap
        // (or any other unordered map) cannot change the leaf sequence.
        let mut fields: Vec<(&String, &ResolvedField)> = resolution.fields.iter().collect();
        fields.sort_by(|left, right| left.0.cmp(right.0));
        for (key, field) in fields {
            let body = config_field_body(key, field);
            last = self.append_record("config", key, &body)?;
        }
        Ok(last)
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

    pub fn root_matches_rfc9162(&self) -> bool {
        self.store.root() == rfc9162::root(&self.hashes)
    }

    pub fn root_hex(&self) -> String {
        rfc9162::hex(&rfc9162::root(&self.hashes))
    }

    pub fn inclusion_ok(&self, index: usize) -> bool {
        let Some(leaf) = self.hashes.get(index) else {
            return false;
        };
        let Some(path) = rfc9162::inclusion_proof(&self.hashes, index) else {
            return false;
        };
        rfc9162::verify_inclusion(leaf, index, self.hashes.len(), &path, &self.root_hex())
    }

    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }

    fn append_material(&mut self, material: Vec<u8>) -> Result<u64, Error> {
        if material.len() > MAX_ENTRY_LEN {
            return self.put_blob_and_append(&material);
        }
        let hash = rfc9162::leaf_hash(&material);
        let index = self.store.append(&material).map_err(log_error)?;
        self.bodies.push(material);
        self.hashes.push(hash);
        Ok(index)
    }
}

impl BlobAppend for ProvenanceLog {
    fn put_blob_and_append(&mut self, bytes: &[u8]) -> Result<u64, Error> {
        if bytes.len() <= MAX_ENTRY_LEN {
            let hash = rfc9162::leaf_hash(bytes);
            let index = self.store.append(bytes).map_err(log_error)?;
            self.hashes.push(hash);
            self.bodies.push(bytes.to_vec());
            return Ok(index);
        }
        Err(Error::UpstreamPatch {
            function: UPSTREAM_PATCHES[1].0,
            detail: UPSTREAM_PATCHES[1].1,
        })
    }
}

impl SharedAppend for ProvenanceLog {
    fn append_shared(&mut self, _bytes: &[u8]) -> Result<u64, Error> {
        Err(Error::UpstreamPatch {
            function: UPSTREAM_PATCHES[2].0,
            detail: UPSTREAM_PATCHES[2].1,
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

fn leaf_keys(entry: &[u8]) -> Vec<Vec<u8>> {
    let unknown = || vec![b"kind=unknown".to_vec(), b"param=".to_vec()];
    let Some(rest) = entry.strip_prefix(LEAF_MAGIC.as_bytes()) else {
        return unknown();
    };
    let Some((kind, rest)) = take_len(rest) else {
        return unknown();
    };
    let Some((key, _)) = take_len(rest) else {
        return unknown();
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
        push_len_bytes(&mut out, b"redacted");
        push_len_bytes(&mut out, b"redacted");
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
        push_len_bytes(&mut out, b"redacted");
        push_len_bytes(&mut out, b"redacted");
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

fn log_error(err: rfc9162_log::Error) -> Error {
    Error::message(format!("rfc9162 log: {err}"))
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
