// Copyright 2023--present rgconf developers

use rgconf::archive::{run_origin, Note, Signer};
use std::path::Path;
use std::process::Command;

pub const RUN: &str = "0b7c1f7e-2f0a-4a52-9f53-6f2c5a1f0c11";
pub const MOVE: &str = "optimizer.maxAtomMoveAngstrom";
/// Follows from `MOVE` as long as nothing sets it.
pub const OFFSET: &str = "processSearch.minimizationOffsetAngstrom";

/// What a program wrote, and its exit code.
#[derive(Debug, PartialEq)]
pub struct Said {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

pub fn said(out: impl Into<String>) -> Said {
    Said {
        code: Some(0),
        out: out.into(),
        err: String::new(),
    }
}

pub fn refused(why: &str) -> Said {
    Said {
        code: Some(1),
        out: String::new(),
        err: format!("rgconf: {why}\n"),
    }
}

/// `rgconf` as `operator` starts it in `dir`.
pub fn rgconf(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_rgconf"));
    command.arg("--no-cite").current_dir(dir);
    command.env("USER", "operator");
    command
}

pub fn run(command: &mut Command) -> Said {
    let output = command.output().unwrap();
    Said {
        code: output.status.code(),
        out: String::from_utf8(output.stdout).unwrap(),
        err: String::from_utf8(output.stderr).unwrap(),
    }
}

pub fn signer(run: &str, seed: u8) -> Signer {
    let key = ed25519_dalek::SigningKey::from_bytes(&[seed; 32]);
    Signer::new(&run_origin(run).unwrap(), key).unwrap()
}

/// The line that names a log.
pub fn log(note: &Note) -> String {
    let [origin, size, root] = note.text.lines().collect::<Vec<_>>()[..] else {
        panic!("{}", note.text)
    };
    format!("log {origin} with {size} entries, root {root}\n")
}
