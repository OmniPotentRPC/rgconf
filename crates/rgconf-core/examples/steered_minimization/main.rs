// Copyright 2023--present rgconf developers

//! A minimization that can be steered while it runs, and the archive of what happened
//! to it.
//!
//! ```text
//! cargo run --features steer --example steered_minimization -- \
//!     --archive "$PWD/run" --pause --set serve.controlUnixSocket="$PWD/run.sock"
//! ```
//!
//! waits before its first step. In another terminal:
//!
//! ```text
//! rgconf steer run.sock set optimizer.maxAtomMoveAngstrom=0.02
//! rgconf steer run.sock checkpoint saved
//! rgconf steer run.sock resume
//! rgconf archive verify run
//! ```
//!
//! `--restart DIR` starts from the parameters and the atoms of an archive that a
//! checkpoint has made. `--key FILE` signs with an Ed25519 key in the PEM format, and not
//! with one that nobody has after the run.

mod host;

use ed25519_dalek::SigningKey;
use host::Minimization;
use rgconf::archive::{run_origin, Artifact, ArtifactRole, RunInputs, RunRecord, Signer};
use rgconf::steer::{Host, Steering};
use rgconf::{ConfigLayer, Profile, Resolver};
use std::error::Error;
use std::fs::File;
use std::io::{self, Read};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("steered_minimization: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let (mut archive, mut restart, mut key, mut pause) = (None, None, None, false);
    let mut parameters = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--archive" => archive = Some(value()?),
            "--restart" => restart = Some(value()?),
            "--key" => key = Some(value()?),
            "--pause" => pause = true,
            _ => parameters.push(arg),
        }
    }
    let archive = archive.ok_or("--archive DIR is missing")?;
    let parent = restart.map(|dir| RunRecord::open(dir, &[])).transpose()?;

    let mut resolver = match &parent {
        None => Resolver::new(Profile::RgconfCanonical),
        Some(parent) => {
            // The command line comes before what the other run had.
            let mut resolver = Resolver::new(parent.profile);
            resolver.merge_assignments(ConfigLayer::UserGlobalToml, parent.assignments()?)?;
            resolver
        }
    };
    resolver.merge_args(&parameters)?;
    let parameters = resolver.resolve()?;

    let uuid = uuid()?;
    let mut inputs = RunInputs::new(&uuid)
        .with_args(std::env::args())
        .with_environment(std::env::vars());
    let mut host = match &parent {
        None => Minimization::start(&parameters)?,
        Some(parent) => {
            let mut files = parent.artifacts.iter();
            let atoms = files.rfind(|file| file.role == ArtifactRole::CheckpointState);
            let atoms = parent.bytes(atoms.ok_or("the archive has no checkpoint in it")?)?;
            inputs = inputs.with_parent(parent);
            Minimization::restart(&String::from_utf8(atoms)?, &parameters)?
        }
    };
    let atoms = host.text().into_bytes();
    let atoms = Artifact::bytes(ArtifactRole::ReactantStructure, "start.xyz", atoms);
    let inputs = inputs.with_artifacts(vec![atoms.with_media_type("chemical/x-xyz")]);

    let origin = run_origin(&uuid)?;
    let signer = match key {
        Some(file) => Signer::from_pem_file(&origin, file.as_ref())?,
        None => Signer::new(&origin, SigningKey::from_bytes(&random()?))?,
    };
    let mut steering = Steering::begin(archive, &inputs, parameters, signer)?;
    steering.serve(&host)?;
    if pause {
        steering.pause()?;
    }
    println!("run {uuid}");
    println!("key {}", steering.archive().key().to_text());
    if let Some(socket) = steering.socket() {
        println!("socket {}", socket.display());
    }
    loop {
        steering.boundary(&mut host)?;
        if host.is_relaxed() {
            break;
        }
        host.step();
    }
    steering.finish()?;
    println!("steps {}", host.position().outer_iteration);
    println!("energy {} eV", host.energy());
    println!("largest force {} eV/Å", host.max_force());
    Ok(())
}

/// A random UUID, version 4 of RFC 9562.
fn uuid() -> io::Result<String> {
    let mut bytes: [u8; 16] = random()?;
    bytes[6] = bytes[6] & 0x0f | 0x40;
    bytes[8] = bytes[8] & 0x3f | 0x80;
    let part = |of: std::ops::Range<usize>| -> String {
        let digits = bytes[of].iter().map(|byte| format!("{byte:02x}"));
        digits.collect()
    };
    Ok([
        part(0..4),
        part(4..6),
        part(6..8),
        part(8..10),
        part(10..16),
    ]
    .join("-"))
}

fn random<const N: usize>() -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes)
}
