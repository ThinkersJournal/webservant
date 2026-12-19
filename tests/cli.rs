// SPDX-License-Identifier: MIT OR Apache-2.0
//! The command line as a program: what `help`, `--help`, `-h` and `--version` print and the exit code they give.

use std::process::Command;

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let o = Command::new(env!("CARGO_BIN_EXE_webservant"))
        .args(args)
        .output()
        .unwrap();
    (
        o.status.code(),
        String::from_utf8_lossy(&o.stdout).into_owned(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

#[test]
fn every_way_to_ask_for_help_prints_the_usage_and_succeeds() {
    for a in [
        &["help"][..],
        &["--help"],
        &["-h"],
        &["serve", "--help"],
        &["serve", "-h"],
    ] {
        let (code, out, err) = run(a);
        assert_eq!(code, Some(0), "{a:?}: {err}");
        assert!(out.contains("serve"), "{a:?}: {out}");
    }
}

#[test]
fn version_prints_the_crate_version() {
    for a in [&["--version"][..], &["-V"]] {
        let (code, out, _) = run(a);
        assert_eq!(code, Some(0));
        assert_eq!(
            out.trim(),
            concat!("webservant ", env!("CARGO_PKG_VERSION"))
        );
    }
}

#[test]
fn a_bad_command_line_exits_with_2() {
    let (code, _, err) = run(&["serve", "--no-such-option"]);
    assert_eq!(code, Some(2), "{err}");
}
