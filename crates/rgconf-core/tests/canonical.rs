// Copyright 2023--present rgconf developers

//! The canonical form against `capnp convert`, its reference implementation.
//!
//! `tests/canonical` has each message three times: as text, as a binary message
//! with segments of eight words, and in its canonical form. The tool made the
//! last two from the first, in the schema directory:
//!
//! ```text
//! capnp convert text:binary --segment-size=8 rgconf.capnp RgConf < job.txt > job.bin
//! capnp convert binary:canonical < job.bin > job.canonical
//! ```
//!
//! A build with the feature `capnp-wire` needs the tool, so the tests run it
//! there: on these messages and on random ones.

use rgconf::canonical::{canonicalize, framed, is_canonical};

struct Example {
    #[cfg_attr(not(feature = "capnp-wire"), allow(dead_code))]
    source: (&'static str, &'static str, &'static [u8]),
    binary: &'static [u8],
    canonical: &'static [u8],
}

const EXAMPLES: [Example; 2] = [
    Example {
        source: (
            "provenance.capnp",
            "ParamEdit",
            include_bytes!("canonical/param_edit.txt"),
        ),
        binary: include_bytes!("canonical/param_edit.bin"),
        canonical: include_bytes!("canonical/param_edit.canonical"),
    },
    Example {
        source: (
            "rgconf.capnp",
            "RgConf",
            include_bytes!("canonical/job.txt"),
        ),
        binary: include_bytes!("canonical/job.bin"),
        canonical: include_bytes!("canonical/job.canonical"),
    },
];

#[test]
fn stored_messages_have_the_canonical_form_of_the_reference_tool() {
    for example in &EXAMPLES {
        let name = example.source.1;
        // The number of segments less one is the first word of a message.
        assert!(example.binary[0] > 5, "{name} has few segments");
        let canonical = canonicalize(example.binary).unwrap();
        assert!(canonical == example.canonical, "{name}");
        assert!(is_canonical(&canonical).unwrap(), "{name}");
        let again = canonicalize(&framed(&canonical).unwrap()).unwrap();
        assert!(again == canonical, "{name}");
    }
}

#[cfg(feature = "capnp-wire")]
mod reference {
    use super::{canonicalize, EXAMPLES};
    use capnp::introspect::{Type, TypeVariant};
    use capnp::message::{AllocationStrategy, Builder, HeapAllocator};
    use capnp::schema::{EnumSchema, Field};
    use capnp::schema_capnp::field;
    use capnp::traits::Owned;
    use capnp::{dynamic_list, dynamic_struct, dynamic_value, serialize};
    use proptest::prelude::Rng;
    use proptest::test_runner::{RngAlgorithm, TestRng};
    use rgconf::{potential_capnp, provenance_capnp, rgconf_capnp};
    use std::ffi::OsString;
    use std::io::Write;
    use std::process::{Command, Stdio};

    /// What `capnp convert` makes of `input`.
    fn convert(arguments: &[&str], input: &[u8]) -> Vec<u8> {
        let tool = std::env::var_os("CAPNP").unwrap_or_else(|| OsString::from("capnp"));
        let schemas = concat!(env!("CARGO_MANIFEST_DIR"), "/schema");
        let mut child = Command::new(tool)
            .arg("convert")
            .args(arguments)
            .current_dir(schemas)
            // capnp warns on stderr when PWD names another directory than its own.
            .env_remove("PWD")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the capnp tool of the build");
        let mut stdin = child.stdin.take().unwrap();
        let output = std::thread::scope(|scope| {
            scope.spawn(move || stdin.write_all(input).unwrap());
            child.wait_with_output().unwrap()
        });
        let messages = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success() && messages.is_empty(), "{messages}");
        output.stdout
    }

    #[test]
    fn stored_messages_are_what_the_tool_makes_of_their_texts() {
        for example in &EXAMPLES {
            let (file, name, text) = example.source;
            // The schema can have more fields than when this message was written.
            let stored = convert(&["binary:canonical"], example.binary);
            assert!(stored == example.canonical, "{name}");
            for words in [1, 8, 8192] {
                let size = format!("--segment-size={words}");
                let binary = convert(&["text:binary", &size, file, name], text);
                let canonical = convert(&["binary:canonical"], &binary);
                assert!(canonical == example.canonical, "{name} {words}");
                assert!(
                    canonicalize(&binary).unwrap() == canonical,
                    "{name} {words}"
                );
            }
        }
    }

    /// A number that is often zero or small, so that whole words stay zero.
    fn number(random: &mut TestRng) -> u64 {
        match random.gen_range(0..4) {
            0 => 0,
            1 => random.gen_range(0..8),
            _ => random.gen(),
        }
    }

    /// Fills a struct at random. Some members are set twice, which leaves a hole in
    /// a segment, and some are set and cleared.
    fn fill(
        random: &mut TestRng,
        mut to: dynamic_struct::Builder<'_>,
        depth: u64,
    ) -> capnp::Result<()> {
        let schema = to.get_schema();
        let mut members = Vec::new();
        for member in schema.get_non_union_fields()?.iter() {
            if random.gen_ratio(2, 3) {
                members.push(member);
            }
        }
        let arms = schema.get_union_fields()?;
        for _ in 0..random.gen_range(0..3) {
            if !arms.is_empty() {
                members.push(arms.get(random.gen_range(0..arms.len())));
            }
        }
        for member in members {
            put(random, to.reborrow(), member, depth)?;
            match random.gen_range(0..10) {
                0 => put(random, to.reborrow(), member, depth)?,
                1 => to.clear(member)?,
                _ => {}
            }
        }
        Ok(())
    }

    fn put(
        random: &mut TestRng,
        mut to: dynamic_struct::Builder<'_>,
        member: Field,
        depth: u64,
    ) -> capnp::Result<()> {
        let kind = member.get_type();
        match kind.which() {
            TypeVariant::Struct(_) => {
                let slot = matches!(member.get_proto().which()?, field::Slot(_));
                if slot && depth == 0 {
                    return Ok(());
                }
                match to.init(member)? {
                    dynamic_value::Builder::Struct(inner) => {
                        fill(random, inner, depth - u64::from(slot))
                    }
                    _ => unreachable!(),
                }
            }
            TypeVariant::List(_) => match to.initn(member, random.gen_range(0..5))? {
                dynamic_value::Builder::List(list) => fill_list(random, list, depth),
                _ => unreachable!(),
            },
            _ => scalar(random, kind, |value| to.set(member, value)),
        }
    }

    fn fill_list(
        random: &mut TestRng,
        mut to: dynamic_list::Builder<'_>,
        depth: u64,
    ) -> capnp::Result<()> {
        let kind = to.element_type();
        for index in 0..to.len() {
            match kind.which() {
                TypeVariant::Struct(_) => {
                    if depth == 0 || random.gen_ratio(1, 4) {
                        continue;
                    }
                    match to.reborrow().get(index)? {
                        dynamic_value::Builder::Struct(inner) => fill(random, inner, depth - 1)?,
                        _ => unreachable!(),
                    }
                }
                TypeVariant::List(_) => unreachable!("no schema has a list of lists"),
                _ => scalar(random, kind, |value| to.set(index, value))?,
            }
        }
        Ok(())
    }

    fn scalar(
        random: &mut TestRng,
        kind: Type,
        set: impl FnOnce(dynamic_value::Reader<'_>) -> capnp::Result<()>,
    ) -> capnp::Result<()> {
        use dynamic_value::Reader;
        let bits = number(random);
        let length = random.gen_range(0..20);
        let bytes: Vec<u8> = (0..length).map(|_| random.gen_range(b'a'..=b'z')).collect();
        set(match kind.which() {
            TypeVariant::Void => Reader::Void,
            TypeVariant::Bool => Reader::Bool(bits & 1 == 1),
            TypeVariant::Int8 => Reader::Int8(bits as i8),
            TypeVariant::Int16 => Reader::Int16(bits as i16),
            TypeVariant::Int32 => Reader::Int32(bits as i32),
            TypeVariant::Int64 => Reader::Int64(bits as i64),
            TypeVariant::UInt8 => Reader::UInt8(bits as u8),
            TypeVariant::UInt16 => Reader::UInt16(bits as u16),
            TypeVariant::UInt32 => Reader::UInt32(bits as u32),
            TypeVariant::UInt64 => Reader::UInt64(bits),
            TypeVariant::Float32 => Reader::Float32(bits as f32),
            TypeVariant::Float64 => Reader::Float64(bits as f64),
            TypeVariant::Enum(raw) => {
                let schema: EnumSchema = raw.into();
                let count = u64::from(schema.get_enumerants()?.len());
                Reader::Enum(dynamic_value::Enum::new((bits % count) as u16, schema))
            }
            TypeVariant::Text => Reader::Text((&bytes[..]).into()),
            TypeVariant::Data => Reader::Data(&bytes),
            _ => unreachable!("no schema has such a member"),
        })
    }

    /// One random message with a root of the type `T`, in segments of a random size.
    /// No reader takes a message of 512 segments or more, so the draw is repeated
    /// when it comes to that many.
    fn message<T: Owned + 'static>(random: &mut TestRng) -> Vec<u8>
    where
        for<'a> T::Builder<'a>: Into<dynamic_value::Builder<'a>>,
    {
        loop {
            let allocator = HeapAllocator::new()
                .first_segment_words(random.gen_range(1..40))
                .allocation_strategy(AllocationStrategy::FixedSize);
            let mut builder = Builder::new(allocator);
            let root: T::Builder<'_> = builder.init_root();
            let depth = random.gen_range(0..5);
            fill(random, root.into().downcast(), depth).unwrap();
            if builder.get_segments_for_output().len() < serialize::SEGMENTS_COUNT_LIMIT {
                return serialize::write_message_to_words(&builder);
            }
        }
    }

    #[test]
    fn random_messages_have_the_canonical_form_of_the_reference_tool() {
        let kinds = [
            message::<provenance_capnp::param_edit::Owned>,
            message::<provenance_capnp::hydrated_run_archive::Owned>,
            message::<potential_capnp::potential_config::Owned>,
            message::<rgconf_capnp::rg_conf::Owned>,
            message::<rgconf_capnp::rg_conf_patch::Owned>,
        ];
        let mut random = TestRng::deterministic_rng(RngAlgorithm::ChaCha);
        let (mut segments, mut shorter) = (0, 0);
        for round in 0..60 {
            // The tool writes the canonical forms of a stream one after the other.
            let messages: Vec<_> = kinds.iter().map(|make| make(&mut random)).collect();
            let forms: Vec<_> = messages
                .iter()
                .map(|at| canonicalize(at).unwrap())
                .collect();
            let reference = convert(&["binary:canonical"], &messages.concat());
            assert!(forms.concat() == reference, "round {round}");
            for (message, form) in messages.iter().zip(&forms) {
                segments += usize::from(message[0] > 0);
                shorter += usize::from(form.len() + 8 < message.len());
            }
        }
        // The messages are not canonical to begin with.
        assert!(segments > 200, "{segments} messages with several segments");
        assert!(shorter > 200, "{shorter} messages that get shorter");
    }
}
