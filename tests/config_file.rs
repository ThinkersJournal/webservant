// SPDX-License-Identifier: MIT OR Apache-2.0
//! The built program, started with `--config FILE`, serves what the file says.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

#[tokio::test]
async fn the_program_serves_the_site_in_its_config_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("public")).unwrap();
    std::fs::write(dir.path().join("public/index.html"), "from the file").unwrap();
    std::fs::write(
        dir.path().join("site.toml"),
        "name = \"localhost\"\nfiles = \"public\"\nbind = \"127.0.0.1:0\"\n",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_webservant"))
        .args(["serve", "--config", "site.toml"])
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let url = line.split_whitespace().nth(1).map(str::to_owned);
    let got = match url {
        Some(u) => match httpant::Client::new().get(u).send().await {
            Ok(r) => r.text().await.ok(),
            Err(_) => None,
        },
        None => None,
    };
    // End the child before asserting, so a failure leaves no server behind.
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(got.as_deref(), Some("from the file"), "first line: {line}");
}

/// "Relative paths are relative to the directory you run it from": the file sits in `conf/`, the folder next to `conf/`, and the program runs from
/// their parent, so a path relative to the file would not find the folder.
#[tokio::test]
async fn a_relative_path_in_the_file_is_relative_to_where_the_program_runs() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("public")).unwrap();
    std::fs::write(
        dir.path().join("public/index.html"),
        "from the run directory",
    )
    .unwrap();
    std::fs::create_dir(dir.path().join("conf")).unwrap();
    std::fs::write(
        dir.path().join("conf/site.toml"),
        "name = \"localhost\"\nfiles = \"public\"\nbind = \"127.0.0.1:0\"\n",
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_webservant"))
        .args(["serve", "--config", "conf/site.toml"])
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let url = line.split_whitespace().nth(1).map(str::to_owned);
    let got = match url {
        Some(u) => match httpant::Client::new().get(u).send().await {
            Ok(r) => r.text().await.ok(),
            Err(_) => None,
        },
        None => None,
    };
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(
        got.as_deref(),
        Some("from the run directory"),
        "first line: {line}"
    );
}

/// Starts the program on a file with two proxy routes, one with a connect timeout of 70 s; returns what it wrote to stderr once it was serving.
fn stderr_of_a_started_program(proxy: &str) -> String {
    use std::io::Read;
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("public")).unwrap();
    std::fs::write(
        dir.path().join("site.toml"),
        format!(
            "name = \"localhost\"\nfiles = \"public\"\nbind = \"127.0.0.1:0\"\nproxy = [{proxy}]\n"
        ),
    )
    .unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_webservant"))
        .args(["serve", "--config", "site.toml"])
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    child.kill().unwrap();
    child.wait().unwrap();
    let mut err = String::new();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut err)
        .unwrap();
    assert!(line.starts_with("serving "), "first line: {line}");
    err
}

#[test]
fn the_program_warns_at_startup_about_a_connect_timeout_above_the_measured_limit() {
    let err = stderr_of_a_started_program(
        "{ prefix = \"/slow\", upstream = \"http://127.0.0.1:1\", connect_timeout_secs = 70 }, { prefix = \"/plain\", upstream = \"http://127.0.0.1:1\" }",
    );
    assert!(
        err.contains("warning") && err.contains("/slow") && err.contains("70s"),
        "{err}"
    );
    assert!(!err.contains("/plain"), "{err}");
}

#[test]
fn the_program_says_nothing_about_timeouts_when_none_is_above_the_limit() {
    let err = stderr_of_a_started_program(
        "{ prefix = \"/ok\", upstream = \"http://127.0.0.1:1\", connect_timeout_secs = 21 }",
    );
    assert_eq!(err, "");
}
