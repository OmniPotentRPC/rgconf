// Copyright 2023--present rgconf developers

#[cfg(feature = "archive")]
mod archive;
#[cfg(feature = "archive")]
mod args;
#[cfg(all(feature = "steer", unix))]
mod steer;

use rgconf::catalog::catalog;
use rgconf::citations::{self, CiteKey};
use rgconf::provenance::ProvenanceLog;
use rgconf::redact::is_secret_key;
use rgconf::{ConfigLayer, Profile, Resolver};
use std::env;
use std::fs;
use std::io::Read;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("rgconf: {err}");
            ExitCode::from(1)
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = Vec::new();
    for arg in env::args_os().skip(1) {
        match arg.to_str() {
            Some(text) => args.push(text.to_string()),
            None => return Err("argument is not valid UTF-8".into()),
        }
    }
    let (no_cite, args) = split_no_cite(args);
    let command = args.first().ok_or(
        "usage: rgconf [--no-cite] <resolve|explain|validate|describe|cite|archive|steer> \
         [options]",
    )?;
    let emit_notice = match command.as_str() {
        "describe" => {
            citations::cite(CiteKey::RgconfSoftware);
            let key = args
                .get(1)
                .ok_or("usage: rgconf describe <canonical-key>")?;
            if args.len() != 2 {
                return Err("usage: rgconf describe <canonical-key>".into());
            }
            describe(key)?;
            true
        }
        "resolve" | "validate" => {
            citations::cite(CiteKey::RgconfSoftware);
            resolve(&args[1..], false)?;
            true
        }
        "explain" => {
            citations::cite(CiteKey::RgconfSoftware);
            citations::cite(CiteKey::Rfc9162Ct);
            resolve(&args[1..], true)?;
            true
        }
        "archive" | "steer" => {
            citations::cite(CiteKey::RgconfSoftware);
            citations::cite(CiteKey::Rfc9162Ct);
            on_a_run(&args)?;
            true
        }
        "cite" => {
            cite_export(&args[1..])?;
            false
        }
        other => return Err(format!("unknown command `{other}`")),
    };
    if emit_notice {
        citations::emit_citations(None, no_cite);
    }
    Ok(())
}

/// The commands on archives and running programs. They are features of this program,
/// because they need the Cap'n Proto compiler for the build.
fn on_a_run(args: &[String]) -> Result<(), String> {
    match args[0].as_str() {
        #[cfg(feature = "archive")]
        "archive" => archive::command(args[1..].to_vec()),
        #[cfg(all(feature = "steer", unix))]
        "steer" => steer::command(args[1..].to_vec()),
        #[cfg(not(unix))]
        "steer" => Err("`steer` works on Unix only".into()),
        absent => Err(format!(
            "`{absent}` is not in this build; install rgconf-cli with `--features {absent}`"
        )),
    }
}

fn split_no_cite(args: Vec<String>) -> (bool, Vec<String>) {
    let mut no_cite = false;
    let mut rest = Vec::with_capacity(args.len());
    for arg in args {
        if arg == "--no-cite" {
            no_cite = true;
        } else {
            rest.push(arg);
        }
    }
    (no_cite, rest)
}

fn cite_export(args: &[String]) -> Result<(), String> {
    citations::cite(CiteKey::RgconfSoftware);
    citations::cite(CiteKey::Rfc9162Ct);
    let mut bibtex = false;
    let mut list = false;
    for arg in args {
        match arg.as_str() {
            "--bibtex" => bibtex = true,
            "--list" => list = true,
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    if bibtex && list {
        return Err("usage: rgconf cite [--bibtex | --list]".into());
    }
    if bibtex {
        print!("{}", citations::format_bibtex());
        return Ok(());
    }
    for entry in citations::active_entries() {
        if entry.doi.is_empty() {
            println!("{}: {}", entry.key, entry.citation);
        } else {
            println!("{}: {} doi:{}", entry.key, entry.citation, entry.doi);
        }
    }
    Ok(())
}

fn describe(key: &str) -> Result<(), String> {
    let spec = catalog()
        .map_err(|err| err.to_string())?
        .get(key)
        .ok_or_else(|| format!("unknown parameter `{key}`"))?;
    println!("{} ({})", spec.key, spec.type_name);
    if !spec.doc.is_empty() {
        println!("{}", spec.doc);
    }
    if !spec.unit.is_empty() {
        println!("unit: {}", spec.unit);
    }
    for (operator, bound) in [
        (">=", spec.bounds.min_inclusive),
        (">", spec.bounds.min_exclusive),
        ("<=", spec.bounds.max_inclusive),
        ("<", spec.bounds.max_exclusive),
    ] {
        if let Some(value) = bound {
            println!("value {operator} {value}");
        }
    }
    if !spec.cli_flags.is_empty() {
        println!("CLI: {}", spec.cli_flags.join(", "));
    }
    Ok(())
}

fn resolve(args: &[String], explain: bool) -> Result<(), String> {
    let mut profile = Profile::RgconfCanonical;
    let mut files: Vec<(String, String)> = Vec::new();
    let mut overrides = Vec::new();
    let mut provenance_out: Option<String> = None;
    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "--profile" => {
                let name = args.get(index + 1).ok_or("--profile needs a name")?;
                profile = Profile::parse(name).map_err(|err| err.to_string())?;
                index += 2;
            }
            "--ini" | "--toml" => {
                let flag = args[index].clone();
                let path = args
                    .get(index + 1)
                    .ok_or("--ini or --toml needs a path")?
                    .clone();
                files.push((flag, path));
                index += 2;
            }
            "--provenance-out" => {
                let path = args
                    .get(index + 1)
                    .ok_or("--provenance-out needs a path")?
                    .clone();
                provenance_out = Some(path);
                index += 2;
            }
            flag if flag.starts_with("--lineb-") => {
                overrides.push(args[index].clone());
                index += 1;
                if let Some(value) = args.get(index).filter(|value| !value.starts_with("--")) {
                    overrides.push(value.clone());
                    index += 1;
                }
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    let mut resolver = Resolver::new(profile);
    for (flag, path) in &files {
        let text = read_text(path)?;
        if flag == "--ini" {
            resolver
                .merge_ini(ConfigLayer::JobConfigFile, &text, path)
                .map_err(|err| err.to_string())?;
        } else {
            resolver
                .merge_toml(ConfigLayer::JobConfigFile, &text, path)
                .map_err(|err| err.to_string())?;
        }
    }
    resolver
        .merge_args(&overrides)
        .map_err(|err| err.to_string())?;
    let resolution = resolver.resolve().map_err(|err| err.to_string())?;
    println!("profile {}", resolution.profile.name());
    for (key, field) in &resolution.fields {
        if field.status.name() == "defaultValue" && !explain {
            continue;
        }
        let rendered = field.value.to_string();
        let shown = if is_secret_key(key) {
            "redacted"
        } else {
            rendered.as_str()
        };
        println!("{key}={shown} {} {}", field.status.name(), field.origin);
    }
    if explain || provenance_out.is_some() {
        citations::cite(CiteKey::Rfc9162Ct);
        let mut log = ProvenanceLog::open().map_err(|err| err.to_string())?;
        log.append_config(&resolution)
            .map_err(|err| err.to_string())?;
        if !log.root_matches_rfc9162() || !log.inclusion_ok(0) {
            return Err("rfc9162 inclusion check failed".to_string());
        }
        if let Some(path) = &provenance_out {
            let report = format!(
                "profile {}\nleaves {}\nroot {}\ninclusion ok\n",
                resolution.profile.name(),
                log.len(),
                log.root_hex()
            );
            fs::write(path, report).map_err(|err| format!("{path}: {err}"))?;
        }
        if explain {
            println!("provenance leaves {} inclusion ok", log.len());
        }
    }
    Ok(())
}

fn read_text(path: &str) -> Result<String, String> {
    if path == "-" {
        let mut buf = String::new();
        std::io::stdin()
            .read_to_string(&mut buf)
            .map_err(|err| format!("stdin: {err}"))?;
        return Ok(buf);
    }
    fs::read_to_string(path).map_err(|err| format!("{path}: {err}"))
}
