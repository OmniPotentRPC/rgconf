// Copyright 2023--present rgconf developers

//! `rgconf steer`: looks at a program while it runs, and changes its parameters.

use crate::args::{keys, log, no_more_options, one_line, option};
use rgconf::catalog::catalog;
use rgconf::input::parse_pair;
use rgconf::steer::{Client, Outcome, Snapshot};
use rgconf::wire::patch_message;
use rgconf::{Error, ParamValue};
use std::env;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{absolute, Path, PathBuf};
use std::time::Duration;

const USAGE: &str = "usage: rgconf steer SOCKET <snapshot [KEY]... | set KEY=VALUE... | \
                     unset KEY... | pause | resume | checkpoint DIR> [--reason TEXT] \
                     [--at ITERATION] [--wait SECONDS] [--key LINE]...";

enum Action {
    Snapshot(Vec<String>),
    Change(Change),
    Pause,
    Resume,
    Checkpoint(PathBuf),
}

struct Change {
    values: Vec<(String, ParamValue)>,
    reason: String,
    /// The iteration that it waits for.
    at: u64,
}

pub fn command(mut args: Vec<String>) -> Result<(), String> {
    let trusted = keys(&mut args)?;
    let wait = match option(&mut args, "--wait")? {
        Some(text) => seconds(&text).ok_or_else(|| format!("--wait {text}: not a time"))?,
        None => Duration::MAX,
    };
    let action = Action::take(&mut args)?;
    let [socket] = &args[..] else {
        return Err(USAGE.into());
    };
    let socket = Path::new(socket);
    let client = Client::connect(socket, &trusted).map(|client| client.with_longest_wait(wait));
    let done = client.and_then(|client| action.run(client, socket));
    done.map_err(|err| err.to_string())
}

fn seconds(text: &str) -> Option<Duration> {
    Duration::try_from_secs_f64(text.parse().ok()?).ok()
}

impl Action {
    /// Takes everything but the socket out of the arguments.
    fn take(args: &mut Vec<String>) -> Result<Self, String> {
        let reason = option(args, "--reason")?;
        let at = option(args, "--at")?;
        no_more_options(args)?;
        let words = args.split_off(args.len().min(1));
        let [name, words @ ..] = &words[..] else {
            return Err(USAGE.into());
        };
        if !matches!(name.as_str(), "set" | "unset") && (reason.is_some() || at.is_some()) {
            return Err("--reason and --at belong to `set` and `unset`".into());
        }
        let values: Result<Vec<_>, Error> = match (name.as_str(), words) {
            ("snapshot", keys) => return Ok(Self::Snapshot(keys.to_vec())),
            ("pause", []) => return Ok(Self::Pause),
            ("resume", []) => return Ok(Self::Resume),
            ("checkpoint", [to]) => {
                let to = absolute(to).map_err(|err| format!("{to}: {err}"))?;
                return Ok(Self::Checkpoint(to));
            }
            ("set", [_, ..]) => words.iter().map(|pair| parse_pair(pair, name)).collect(),
            ("unset", [_, ..]) => {
                let keys = words.iter().cloned();
                Ok(keys.map(|key| (key, ParamValue::Unset)).collect())
            }
            _ => return Err(USAGE.into()),
        };
        Ok(Self::Change(Change {
            values: values.map_err(|err| err.to_string())?,
            reason: reason.unwrap_or_default(),
            at: match at {
                Some(text) => text
                    .parse()
                    .map_err(|_| format!("--at {text}: not a number"))?,
                None => 0,
            },
        }))
    }

    fn run(self, mut client: Client, socket: &Path) -> Result<(), Error> {
        match self {
            Self::Snapshot(keys) => show(&client.snapshot()?, &keys)?,
            Self::Change(change) => {
                let patch = patch_message("CLI", &change.values)?;
                let actor = actor(socket);
                match client.apply(&patch, &actor, &change.reason, change.at)? {
                    Outcome::Refused(why) => return Err(Error::message(why)),
                    Outcome::Applied(edits) => {
                        for edit in edits {
                            println!("{}", one_line(edit));
                        }
                    }
                }
            }
            Self::Pause => println!("paused at {}", client.pause()?),
            Self::Resume if client.resume()? => println!("the run goes on"),
            Self::Resume => println!("the run was not paused"),
            Self::Checkpoint(to) => println!("{}", log(&client.checkpoint(&to)?)),
        }
        Ok(())
    }
}

/// Who asks for a change. Others read it in the log.
fn actor(socket: &Path) -> String {
    let names = ["USER", "LOGNAME"].into_iter();
    let mut names = names.filter_map(|name| env::var(name).ok());
    if let Some(name) = names.find(|name| !name.is_empty()) {
        return name;
    }
    // The socket of a run belongs to the user who may steer it.
    match fs::metadata(socket) {
        Ok(found) => format!("user {}", found.uid()),
        Err(_) => String::new(),
    }
}

/// Shows the parameters that `keys` names. Without any, shows where the run is and
/// what differs from the schema.
fn show(run: &Snapshot, keys: &[String]) -> Result<(), Error> {
    let cat = catalog()?;
    let default = |key: &str| {
        let spec = cat.get(key)?;
        let unset = spec.unset_by_default.then_some(ParamValue::Unset);
        Some(unset.unwrap_or_else(|| spec.default_value.clone()))
    };
    for key in keys {
        // A snapshot does not have every parameter that is at its default.
        let value = run.values.get(key).cloned().or_else(|| default(key));
        let value = value.ok_or_else(|| Error::message(format!("unknown parameter `{key}`")))?;
        println!("{key}={}", one_line(value));
    }
    if keys.is_empty() {
        let paused = if run.paused { "paused at " } else { "" };
        println!("{paused}{}", run.position);
        println!("{}", log(&run.checkpoint));
        for key in &run.signers {
            println!("key {}", key.to_text());
        }
        for (key, value) in &run.values {
            if default(key).as_ref() != Some(value) {
                println!("{key}={}", one_line(value));
            }
        }
    }
    Ok(())
}
