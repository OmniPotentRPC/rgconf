// Copyright 2023--present rgconf developers

//! What the commands on archives and running programs have in common.

use rgconf::archive::{Note, Verifier};
use std::fmt::Display;

/// Takes an option and its value out of the arguments.
pub fn option(args: &mut Vec<String>, name: &str) -> Result<Option<String>, String> {
    let Some(at) = args.iter().position(|arg| arg == name) else {
        return Ok(None);
    };
    if at + 1 == args.len() {
        return Err(format!("{name} needs a value"));
    }
    args.remove(at);
    Ok(Some(args.remove(at)))
}

/// Takes the keys that may have signed the log of a run.
pub fn keys(args: &mut Vec<String>) -> Result<Vec<Verifier>, String> {
    let mut keys = Vec::new();
    while let Some(line) = option(args, "--key")? {
        keys.push(Verifier::parse(&line).map_err(|err| format!("--key {line}: {err}"))?);
    }
    Ok(keys)
}

pub fn no_more_options(args: &[String]) -> Result<(), String> {
    match args.iter().find(|arg| arg.starts_with("--")) {
        Some(arg) => Err(format!("unknown argument `{arg}`")),
        None => Ok(()),
    }
}

/// The name, the size and the root of a log, as a checkpoint has them in its lines.
pub fn log(note: &Note) -> String {
    let mut lines = note.text.lines();
    let mut next = || lines.next().unwrap_or_default();
    let (origin, size, root) = (next(), next(), next());
    format!("log {origin} with {size} entries, root {root}")
}

/// Something that others can have written, such as the reason of a change, without
/// line breaks and other control characters.
pub fn one_line(text: impl Display) -> String {
    let mut shown = String::new();
    for ch in text.to_string().chars() {
        if ch.is_control() {
            shown.extend(ch.escape_default());
        } else {
            shown.push(ch);
        }
    }
    shown
}
