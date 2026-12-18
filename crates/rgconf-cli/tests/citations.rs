// Copyright 2023--present rgconf developers

use std::path::PathBuf;
use std::process::Command;

fn rgconf_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_rgconf"))
}

fn command(args: &[&str]) -> Command {
    let mut cmd = Command::new(rgconf_bin());
    cmd.args(args);
    for key in ["RGCONF_NO_CITE", "RG_NO_CITE", "NO_CITE"] {
        cmd.env_remove(key);
    }
    cmd
}

#[test]
fn citation_registry_deduplicates_method_keys() {
    use rgconf::citations::{active_entries, cite, reset, CiteKey};

    reset();
    cite(CiteKey::Rfc9162Ct);
    cite(CiteKey::Rfc9162Ct);
    cite(CiteKey::RgconfSoftware);
    let keys: Vec<_> = active_entries().iter().map(|entry| entry.key).collect();
    assert_eq!(keys, vec!["rgconf_software", "rfc9162_ct"]);
}

#[test]
fn cite_bibtex_exports_each_recorded_work_once() {
    let output = command(&["cite", "--bibtex"])
        .output()
        .expect("spawn rgconf");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "status={} stderr={stderr} stdout={stdout}",
        output.status
    );
    assert_eq!(
        stdout.matches("@software{goswami_rgconf").count(),
        1,
        "{stdout}"
    );
    assert_eq!(stdout.matches("@misc{rfc9162_ct").count(), 1, "{stdout}");
    assert!(
        !stderr.contains("Please cite"),
        "cite --bibtex must keep the notice off stderr: {stderr}"
    );
    assert!(
        !stdout.contains("Please cite"),
        "bibtex stdout must stay machine readable: {stdout}"
    );
}

#[test]
fn resolve_notice_stays_on_stderr_until_opt_out() {
    let loud = command(&["resolve"]).output().expect("spawn rgconf");
    let stdout = String::from_utf8_lossy(&loud.stdout);
    let stderr = String::from_utf8_lossy(&loud.stderr);
    assert!(loud.status.success(), "{stderr}");
    assert!(stdout.contains("profile "), "{stdout}");
    assert!(stderr.contains("Please cite"), "{stderr}");
    assert!(!stdout.contains("Please cite"), "{stdout}");
    assert!(
        !stderr.contains("doi:10.17487/RFC9162"),
        "plain resolve must not cite RFC 9162: {stderr}"
    );

    let flagged = command(&["--no-cite", "resolve"])
        .output()
        .expect("spawn rgconf");
    assert!(flagged.status.success());
    let flagged_err = String::from_utf8_lossy(&flagged.stderr);
    let flagged_out = String::from_utf8_lossy(&flagged.stdout);
    assert!(!flagged_err.contains("Please cite"), "{flagged_err}");
    assert!(flagged_out.contains("profile "), "{flagged_out}");

    for variable in ["RGCONF_NO_CITE", "RG_NO_CITE", "NO_CITE"] {
        let quiet = command(&["resolve"])
            .env(variable, "1")
            .output()
            .expect("spawn rgconf");
        assert!(quiet.status.success(), "{variable}");
        let err = String::from_utf8_lossy(&quiet.stderr);
        assert!(
            !err.contains("Please cite"),
            "{variable}=1 still wrote a notice: {err}"
        );
    }
}

#[test]
fn explain_and_provenance_out_record_rfc9162() {
    let explained = command(&["explain"]).output().expect("spawn rgconf");
    let stdout = String::from_utf8_lossy(&explained.stdout);
    let stderr = String::from_utf8_lossy(&explained.stderr);
    assert!(explained.status.success(), "{stderr}");
    assert!(stdout.contains("provenance leaves "), "{stdout}");
    assert!(!stdout.contains("Please cite"), "{stdout}");
    assert!(stderr.contains("doi:10.17487/RFC9162"), "{stderr}");

    let dir = std::env::temp_dir().join(format!("rgconf-cite-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("provenance.txt");
    let recorded = command(&[
        "resolve",
        "--provenance-out",
        path.to_str().expect("utf-8 path"),
    ])
    .output()
    .expect("spawn rgconf");
    let recorded_out = String::from_utf8_lossy(&recorded.stdout);
    let recorded_err = String::from_utf8_lossy(&recorded.stderr);
    assert!(recorded.status.success(), "{recorded_err}");
    assert!(
        !recorded_out.contains("provenance leaves "),
        "provenance-out must not add the explain line to stdout: {recorded_out}"
    );
    assert!(
        recorded_err.contains("doi:10.17487/RFC9162"),
        "{recorded_err}"
    );
    let report = std::fs::read_to_string(&path).expect("provenance report");
    assert!(report.contains("inclusion ok"), "{report}");
}
