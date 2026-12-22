// Copyright 2023--present rgconf developers

//! The provenance log: the bytes of its leaves and the roots over them.

use rgconf::ProvenanceLog;

/// The root of the three records in the test below. It comes from a separate
/// implementation of the leaf framing and of RFC 9162, section 2.1.1.
const ROOT_OF_RECORDS: &str = "43d4e6fb0678084bb05ca7f3adbdc07de2a27c1b33bb9130111d97549bd96b62";

#[test]
fn a_log_of_records_keeps_its_root() {
    let mut log = ProvenanceLog::open().unwrap();
    log.append_record("config", "runtime.job", b"minimization")
        .unwrap();
    log.append_record("edit", "runtime.temperatureK", b"300")
        .unwrap();
    log.append_record("archive", "run.tar", &[0, 1]).unwrap();
    assert_eq!(log.root_hex(), ROOT_OF_RECORDS);
}
