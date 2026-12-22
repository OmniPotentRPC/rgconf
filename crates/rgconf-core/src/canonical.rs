// Copyright 2023--present rgconf developers

//! The canonical form of a Cap'n Proto message.
//!
//! The encoding allows many byte strings for one value: objects can lie in any
//! order and in several segments, and zero words at the end of an object can be
//! kept or left out. A hash needs exactly one of them. The encoding
//! specification picks it (<https://capnproto.org/encoding.html#canonicalization>):
//! one segment without a segment table, the objects in preorder, no zero words at
//! the end of a data section, no null pointers at the end of a pointer section,
//! and the structs of one list all as large as the largest of them needs.
//!
//! The form depends on the value and on no schema. A program that was built with
//! an older schema gets the same bytes for a message that it only passes on.
//!
//! `capnp convert binary:canonical` is the reference implementation. The tests
//! compare the bytes with its output.

use crate::error::Error;
use capnp::any_pointer;
use capnp::message::{Reader, ReaderOptions};
use capnp::serialize::{read_message, OwnedSegments};

const WORD: usize = 8;

/// A struct without data and without pointers: offset -1, size zero.
const EMPTY_STRUCT: [u8; WORD] = [0xfc, 0xff, 0xff, 0xff, 0, 0, 0, 0];

/// The two low bits of a pointer say what it points to. Zero is a struct.
const POINTER_KIND: u8 = 0b11;

/// A canonicalization reads a message once to measure it and once to copy it.
/// Twice that leaves room for the reader's own look at the root.
const TRAVERSALS: usize = 4;

/// The canonical bytes of a message in the standard stream framing: one segment,
/// without the segment table. [`framed`] puts the table back.
///
/// A message whose root is null has the value of a struct with every field at its
/// default, so it has the canonical form of an empty struct, as in the reference
/// implementation. A message that holds a capability has no canonical form.
pub fn canonicalize(message: &[u8]) -> Result<Vec<u8>, Error> {
    let reader = read(message)?;
    let root: any_pointer::Reader<'_> = reader.get_root().map_err(message_error)?;
    if root.is_null() {
        return Ok(EMPTY_STRUCT.to_vec());
    }
    let words = reader.canonicalize().map_err(message_error)?;
    let bytes = capnp::Word::words_to_bytes(&words);
    if bytes.first().is_none_or(|first| first & POINTER_KIND != 0) {
        return Err(Error::message(
            "Cap'n Proto message: the root is not a struct",
        ));
    }
    Ok(bytes.to_vec())
}

/// Whether `segment` is the canonical form of the message it holds.
pub fn is_canonical(segment: &[u8]) -> Result<bool, Error> {
    Ok(canonicalize(&framed(segment)?)? == segment)
}

/// A single segment in the standard stream framing, which every Cap'n Proto
/// library and `capnp decode` read.
pub fn framed(segment: &[u8]) -> Result<Vec<u8>, Error> {
    let words = u32::try_from(segment.len() / WORD).map_err(|_| {
        Error::message(format!(
            "Cap'n Proto message: a segment of {} bytes is too long",
            segment.len()
        ))
    })?;
    if segment.len() % WORD != 0 {
        return Err(Error::message(format!(
            "Cap'n Proto message: a segment of {} bytes does not end with a whole word",
            segment.len()
        )));
    }
    let mut out = Vec::with_capacity(WORD + segment.len());
    // The number of segments less one, then the length of each in words.
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&words.to_le_bytes());
    out.extend_from_slice(segment);
    Ok(out)
}

/// Reads one message in the standard stream framing. Bytes behind it are an error.
pub(crate) fn read(message: &[u8]) -> Result<Reader<OwnedSegments>, Error> {
    let mut rest = message;
    let reader = read_message(&mut rest, options(message.len())).map_err(message_error)?;
    if !rest.is_empty() {
        return Err(Error::message(format!(
            "Cap'n Proto message: {} bytes follow the message",
            rest.len()
        )));
    }
    Ok(reader)
}

/// The library stops a reader after a number of words, so that pointers which
/// share a target cannot make a short message long. A message that is longer than
/// this limit on its own needs a higher one.
fn options(bytes: usize) -> ReaderOptions {
    let mut options = ReaderOptions::new();
    let needed = (bytes / WORD).saturating_mul(TRAVERSALS);
    if let Some(limit) = options.traversal_limit_in_words {
        options.traversal_limit_in_words(Some(limit.max(needed)));
    }
    options
}

pub(crate) fn message_error(err: capnp::Error) -> Error {
    Error::message(format!("Cap'n Proto message: {err}"))
}

#[cfg(test)]
mod tests {
    use super::{canonicalize, framed, is_canonical, EMPTY_STRUCT};

    /// One word from its two halves, the low one first.
    fn word(low: u32, high: u32) -> [u8; 8] {
        ((u64::from(high) << 32) | u64::from(low)).to_le_bytes()
    }

    /// A struct pointer: words to skip, data words, pointers.
    fn to_struct(offset: i32, data: u32, pointers: u32) -> [u8; 8] {
        word((offset as u32) << 2, (pointers << 16) | data)
    }

    /// A list pointer: words to skip, element size code, element count or words.
    fn to_list(offset: i32, size: u32, count: u32) -> [u8; 8] {
        word(((offset as u32) << 2) | 1, (count << 3) | size)
    }

    /// The tag in front of a list of structs.
    fn tag(count: u32, data: u32, pointers: u32) -> [u8; 8] {
        word(count << 2, (pointers << 16) | data)
    }

    /// A far pointer with a landing pad of one word.
    fn far(segment: u32, offset: u32) -> [u8; 8] {
        word((offset << 3) | 2, segment)
    }

    /// A far pointer with a landing pad of two words.
    fn double_far(segment: u32, offset: u32) -> [u8; 8] {
        word((offset << 3) | 6, segment)
    }

    fn number(value: u64) -> [u8; 8] {
        value.to_le_bytes()
    }

    /// The stream framing of a message with these segments.
    fn message(segments: &[&[[u8; 8]]]) -> Vec<u8> {
        let mut out = (segments.len() as u32 - 1).to_le_bytes().to_vec();
        for segment in segments {
            out.extend_from_slice(&(segment.len() as u32).to_le_bytes());
        }
        if segments.len() % 2 == 0 {
            out.extend_from_slice(&[0; 4]);
        }
        for segment in segments {
            out.extend_from_slice(&segment.concat());
        }
        out
    }

    fn text(result: Result<Vec<u8>, crate::Error>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn zero_words_and_null_pointers_at_the_end_are_dropped() {
        let long = message(&[&[
            to_struct(0, 3, 2),
            number(7),
            number(0),
            number(0),
            to_struct(1, 1, 0),
            number(0),
            number(9),
        ]]);
        let short = [to_struct(0, 1, 1), number(7), to_struct(0, 1, 0), number(9)];
        assert_eq!(canonicalize(&long).unwrap(), short.concat());
        assert!(is_canonical(&short.concat()).unwrap());
        assert!(!is_canonical(&long[8..]).unwrap());
    }

    #[test]
    fn objects_come_in_preorder_whatever_the_order_was() {
        // The second pointer's object lies in front of the first one's, and the
        // first one's own object at the very end.
        let shuffled = message(&[&[
            to_struct(0, 0, 2),
            to_struct(2, 0, 1),
            to_struct(0, 1, 0),
            number(22),
            to_struct(0, 1, 0),
            number(11),
        ]]);
        let preorder = [
            to_struct(0, 0, 2),
            to_struct(1, 0, 1),
            to_struct(2, 1, 0),
            to_struct(0, 1, 0),
            number(11),
            number(22),
        ];
        assert_eq!(canonicalize(&shuffled).unwrap(), preorder.concat());
    }

    #[test]
    fn segments_and_far_pointers_leave_no_trace() {
        let flat = [to_struct(0, 0, 2), to_struct(1, 1, 0), to_struct(1, 1, 0)]
            .into_iter()
            .chain([number(5), number(6)])
            .collect::<Vec<_>>()
            .concat();
        // One landing pad in the segment of its object, and one of two words in a
        // segment of its own.
        let split = message(&[
            &[to_struct(0, 0, 2), far(1, 0), double_far(2, 0)],
            &[to_struct(0, 1, 0), number(5), number(6)],
            &[far(1, 2), to_struct(0, 1, 0)],
        ]);
        assert_eq!(canonicalize(&split).unwrap(), flat);
        assert_eq!(canonicalize(&framed(&flat).unwrap()).unwrap(), flat);
    }

    #[test]
    fn structs_of_a_list_are_as_large_as_the_largest_needs() {
        let wide = message(&[&[
            to_struct(0, 0, 1),
            to_list(0, 7, 9),
            tag(3, 2, 1),
            number(1),
            number(0),
            word(0, 0),
            number(0),
            number(0),
            word(0, 0),
            number(3),
            number(0),
            word(0, 0),
        ]]);
        let narrow = [
            to_struct(0, 0, 1),
            to_list(0, 7, 3),
            tag(3, 1, 0),
            number(1),
            number(0),
            number(3),
        ];
        assert_eq!(canonicalize(&wide).unwrap(), narrow.concat());

        let empty = message(&[&[
            to_struct(0, 0, 1),
            to_list(0, 7, 2),
            tag(2, 1, 0),
            number(0),
            number(0),
        ]]);
        let none = [to_struct(0, 0, 1), to_list(0, 7, 0), tag(2, 0, 0)];
        assert_eq!(canonicalize(&empty).unwrap(), none.concat());
    }

    #[test]
    fn a_struct_of_defaults_and_a_null_root_are_one_value() {
        let null = message(&[&[number(0)]]);
        let zeros = message(&[&[to_struct(0, 2, 1), number(0), number(0), number(0)]]);
        assert_eq!(canonicalize(&null).unwrap(), EMPTY_STRUCT);
        assert_eq!(canonicalize(&zeros).unwrap(), EMPTY_STRUCT);
    }

    #[test]
    fn what_has_no_canonical_form_is_refused() {
        let capability = message(&[&[to_struct(0, 0, 1), word(3, 0)]]);
        assert!(text(canonicalize(&capability)).contains("capability"));
        let cycle = message(&[&[to_struct(0, 0, 1), to_struct(-1, 0, 1)]]);
        assert!(text(canonicalize(&cycle)).contains("too deeply nested"));
        let list = message(&[&[to_list(0, 5, 1), number(1)]]);
        assert_eq!(
            text(canonicalize(&list)),
            "Cap'n Proto message: the root is not a struct"
        );
    }

    #[test]
    fn a_message_ends_where_its_bytes_end() {
        let whole = message(&[&[to_struct(0, 1, 0), number(1)]]);
        assert_eq!(
            text(canonicalize(&[&whole[..], &[0; 3]].concat())),
            "Cap'n Proto message: 3 bytes follow the message"
        );
        for end in 0..whole.len() {
            assert!(canonicalize(&whole[..end]).is_err(), "{end} bytes");
        }
        assert!(text(framed(&[0; 12])).ends_with("does not end with a whole word"));
    }

    #[test]
    fn a_message_longer_than_the_default_limit_of_a_reader_is_read() {
        let words = 9 * 1024 * 1024;
        let mut long = message(&[&[]]);
        long[4..8].copy_from_slice(&(2 + words as u32).to_le_bytes());
        long.extend_from_slice(&to_struct(0, 0, 1));
        long.extend_from_slice(&to_list(0, 5, words as u32));
        long.resize(long.len() + 8 * words, 1);
        assert_eq!(canonicalize(&long).unwrap(), &long[8..]);
    }
}
