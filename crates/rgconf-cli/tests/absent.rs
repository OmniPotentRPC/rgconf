// Copyright 2023--present rgconf developers

//! The commands that need the Cap'n Proto compiler for the build, in a build without it.

#![cfg(not(feature = "archive"))]

use std::process::Command;

#[test]
fn a_command_that_is_not_in_the_build_says_how_to_get_it() {
    for name in ["archive", "steer"] {
        let output = Command::new(env!("CARGO_BIN_EXE_rgconf"))
            .args([name, "run"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(output.stdout, b"");
        let why = String::from_utf8(output.stderr).unwrap();
        if name == "steer" && !cfg!(unix) {
            assert_eq!(why, "rgconf: `steer` works on Unix only\n");
            continue;
        }
        assert_eq!(
            why,
            format!(
                "rgconf: `{name}` is not in this build; install rgconf-cli with \
                 `--features {name}`\n"
            )
        );
    }
}
