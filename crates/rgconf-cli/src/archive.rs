// Copyright 2023--present rgconf developers

//! `rgconf archive`: checks the archive of a run and shows what it says.

use crate::args::{keys, log, no_more_options, one_line};
use rgconf::archive::{hydrate, RunRecord, Verifier};
use std::path::Path;

const USAGE: &str = "usage: rgconf archive <verify DIR [--key LINE]... | hydrate DIR>";

pub fn command(mut args: Vec<String>) -> Result<(), String> {
    let trusted = keys(&mut args)?;
    no_more_options(&args)?;
    match &args[..] {
        [action, dir] if action == "verify" => verify(dir, &trusted),
        [action, dir] if action == "hydrate" && trusted.is_empty() => {
            let note = hydrate(Path::new(dir)).map_err(|err| err.to_string())?;
            println!("{}", log(&note));
            Ok(())
        }
        _ => Err(USAGE.into()),
    }
}

fn verify(dir: &str, trusted: &[Verifier]) -> Result<(), String> {
    let record = RunRecord::open(dir, trusted).map_err(|err| err.to_string())?;
    println!("run {}", record.run_uuid);
    println!("started {}", record.created_at);
    println!("profile {}", record.profile.name());
    if let Some(parent) = &record.parent {
        println!("continues {}", log(parent));
    }
    for artifact in &record.artifacts {
        println!("artifact {}", one_line(artifact));
    }
    for edit in &record.edits {
        println!("edit {}", one_line(edit));
    }
    println!("{}", log(&record.checkpoint));
    for key in &record.signers {
        println!("key {}", key.to_text());
    }
    if !record.trusted {
        eprintln!(
            "rgconf: the key comes from the archive itself; `--key LINE` with the key that the \
             run has shown says who wrote it"
        );
    }
    if record.later_entries > 0 {
        eprintln!(
            "rgconf: the log has {} more entries; `rgconf archive hydrate {dir}` takes them into \
             the archive",
            record.later_entries
        );
    }
    Ok(())
}
