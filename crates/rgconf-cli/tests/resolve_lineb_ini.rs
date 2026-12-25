// Copyright 2023--present rgconf developers

//! CLI resolution of an INI accepted by eOn `[Lineb]` (904ad4f27).

use std::path::{Path, PathBuf};
use std::process::Command;

fn rgconf_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_rgconf"))
}

fn example_ini() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/lineb.ini")
}

/// What `rgconf resolve` prints for an eOn INI.
fn resolve(ini: &Path) -> String {
    let output = Command::new(rgconf_bin())
        .args(["resolve", "--profile", "eonLegacyIni", "--ini"])
        .arg(ini)
        .output()
        .expect("spawn rgconf");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "rgconf failed: status={} stderr={stderr} stdout={stdout}",
        output.status
    );
    stdout.into_owned()
}

#[test]
fn cli_resolve_eon_lineb_ini() {
    let stdout = resolve(&example_ini());
    for expected in [
        "profile eonLegacyIni",
        "runtime.job=lineb",
        "lineb.initialPath=neb.con",
        "lineb.energyEv=0.25",
        "lineb.optTolSqrtEv=0.01",
        "lineb.perpTolSqrtEv=0.01",
        "lineb.beads=0",
        "lineb.molecular=false",
        "lineb.maxSteps=400",
        "lineb.hbar=0.06465415129579072",
    ] {
        assert!(stdout.contains(expected), "missing {expected}: {stdout}");
    }
    assert!(
        stdout.contains("lineb.boltzmann=0.00008617333262145177")
            || stdout.contains("lineb.boltzmann=8.617333262145177e-5"),
        "missing boltzmann: {stdout}"
    );
}

#[test]
fn cli_resolve_lineb_derived_force_tolerances() {
    let dir = tempfile_dir();
    let path = dir.join("minimal-lineb.ini");
    std::fs::write(
        &path,
        "\
[Main]
job = lineb

[Lineb]
initial_path = neb.con
energy = 0.5
result_cache = my-results.db
beads = 0
molecular = false
",
    )
    .expect("write minimal ini");
    let stdout = resolve(&path);
    for expected in [
        "lineb.resultCache=my-results.db",
        // Unset opt_tol / perp_tol resolve to eOn 1e-3 (derivedFromUnset).
        "lineb.optTolSqrtEv=0.001",
        "derivedFromUnset",
        "lineb.energyEv=0.5",
    ] {
        assert!(stdout.contains(expected), "missing {expected}: {stdout}");
    }
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("rgconf-lineb-cli-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

#[test]
fn cli_applies_molecular_rate_overrides_to_the_ini() {
    let output = Command::new(rgconf_bin())
        .args(["resolve", "--profile", "eonLegacyIni", "--ini"])
        .arg(example_ini())
        .args([
            "--lineb-molecular",
            "--lineb-adjacent-alignment",
            "--lineb-interpolated-force-clock",
            "--lineb-interpolated-hessian",
            "--lineb-image-hessian-step",
            "0.005",
        ])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let result = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "lineb.adjacentAlignment=true",
        "lineb.interpolatedForceClock=true",
        "lineb.interpolatedHessian=true",
        "lineb.imageHessianStep=0.005",
    ] {
        assert!(result.contains(expected), "{result}");
    }
}

#[test]
fn describe_reads_the_image_hessian_displacement_from_the_schema() {
    let result = Command::new(rgconf_bin())
        .args(["describe", "lineb.imageHessianStep"])
        .output()
        .unwrap();
    assert!(result.status.success());
    let text = String::from_utf8(result.stdout).unwrap();
    assert!(text.contains("Zero selects the solver default."));
    assert!(text.contains("value >= 0"));
    assert!(text.contains("--lineb-image-hessian-step"));
}
