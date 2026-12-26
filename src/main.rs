// SPDX-License-Identifier: MIT OR Apache-2.0
//! `webservant serve --files ./public [--name example.org] [--bind 127.0.0.1:8080] [--cert cert.pem --key key.pem] [--dotfiles]`

use std::process::ExitCode;

const USAGE: &str = "usage: webservant serve --files DIR [--name HOST] [--bind ADDR] [--cert CERT.pem --key KEY.pem] [--dotfiles] [--max-body BYTES]\n\
automatic HTTPS: webservant serve --files DIR --name HOST --acme you@example.org [--staging] [--also-name HOST] [--acme-store DIR] [--secret-store FILE [--secret-store-os]] [--http-bind ADDR] [--acme-directory URL] [--acme-ca-root PEMFILE] [--renew-check-every SECS]\n\
forward a path to an app: webservant serve --files DIR --proxy /api=http://127.0.0.1:3000   (--proxy may repeat; --files is then optional)\n\
will automatic HTTPS work here? (one staging issuance, nothing kept): webservant check --name HOST --acme you@example.org --files DIR\n\
example: webservant serve --files ./public\n\
from a TOML file instead of flags: webservant serve --config site.toml   (also `check`; no other site option with it)\n\
this serves ./public at http://127.0.0.1:8080/ until Ctrl-C";

/// Every option the command line knows, for "did you mean".
const OPTIONS: [&str; 23] = [
    "--config",
    "--name",
    "--files",
    "--bind",
    "--cert",
    "--key",
    "--dotfiles",
    "--proxy",
    "--max-body",
    "--acme",
    "--staging",
    "--acme-store",
    "--secret-store",
    "--secret-store-os",
    "--acme-directory",
    "--acme-ca-root",
    "--http-bind",
    "--also-name",
    "--renew-check-every",
    "--help",
    "--version",
    "-h",
    "-V",
];

/// The known option closest to `typed`, if it is within two edits.
fn suggestion(typed: &str) -> Option<&'static str> {
    fn distance(a: &str, b: &str) -> usize {
        let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
        let mut prev: Vec<usize> = (0..=b.len()).collect();
        for (i, ca) in a.iter().enumerate() {
            let mut cur = vec![i + 1];
            for (j, cb) in b.iter().enumerate() {
                cur.push(
                    (prev[j] + usize::from(ca != cb))
                        .min(prev[j + 1] + 1)
                        .min(cur[j] + 1),
                );
            }
            prev = cur;
        }
        prev[b.len()]
    }
    OPTIONS
        .iter()
        .map(|o| (distance(typed, o), *o))
        .filter(|(d, _)| *d <= 2)
        .min_by_key(|(d, _)| *d)
        .map(|(_, o)| o)
}

/// The site described by a TOML file. Relative paths in it are relative to the working directory, like paths given as flags.
fn settings_from_file(path: &str, read: Read) -> Result<webservant::Settings, String> {
    let text = read(path).map_err(|e| format!("cannot read the config file `{path}`: {e}"))?;
    // Windows editors may start the file with a byte order mark, which is not TOML.
    let text = text.trim_start_matches('\u{feff}');
    // Only the position: a parser's own message quotes the file, which may hold something private.
    toml::from_str(text).map_err(|e| {
        let before = text.get(..e.span().map_or(0, |s| s.start)).unwrap_or("");
        let line = before.matches('\n').count() + 1;
        let column = before.chars().rev().take_while(|c| *c != '\n').count() + 1;
        format!("the config file `{path}` is not a valid site: line {line}, column {column}")
    })
}

type Read<'a> = &'a dyn Fn(&str) -> std::io::Result<String>;

fn settings_from_args(args: Vec<String>) -> Result<webservant::Settings, String> {
    settings_from_args_with(args, &|p| std::fs::read_to_string(p))
}

fn settings_from_args_with(args: Vec<String>, read: Read) -> Result<webservant::Settings, String> {
    let mut it = args.into_iter();
    match it.next().as_deref() {
        Some("serve" | "check") => {}
        Some("--help" | "-h") | None => return Err(USAGE.to_owned()),
        Some(other) => {
            return Err(format!(
                "unknown command `{other}`: the commands are `serve` and `check`.\n{USAGE}"
            ));
        }
    }
    let (mut name, mut files, mut bind, mut cert, mut key, mut dot) =
        ("localhost".to_owned(), None, None, None, None, false);
    let mut proxies: Vec<(String, String)> = Vec::new();
    let mut max_body: Option<u64> = None;
    let (mut directory, mut ca_root): (Option<String>, Option<String>) = (None, None);
    let (mut acme, mut staging, mut store, mut http_bind, mut also) =
        (None, false, None, None, Vec::new());
    let mut check_every: Option<u64> = None;
    let (mut secret_store, mut secret_os): (Option<String>, bool) = (None, false);
    let (mut config, mut other_flags): (Option<String>, bool) = (None, false);
    while let Some(flag) = it.next() {
        other_flags |= flag != "--config";
        let mut value = |what: &str| {
            it.next()
                .ok_or_else(|| format!("`{what}` needs a value.\n{USAGE}"))
        };
        match flag.as_str() {
            "--config" => {
                if config.replace(value("--config")?).is_some() {
                    return Err(format!(
                        "`--config` was given twice: use one file.\n{USAGE}"
                    ));
                }
            }
            "--name" => name = value("--name")?,
            "--files" => files = Some(value("--files")?),
            "--bind" => bind = Some(value("--bind")?),
            "--cert" => cert = Some(value("--cert")?),
            "--key" => key = Some(value("--key")?),
            "--dotfiles" => dot = true,
            "--max-body" => {
                let v = value("--max-body")?;
                max_body = Some(v.parse::<u64>().map_err(|_| {
                    format!(
                        "`--max-body` takes a number of bytes, for example `--max-body 10485760`.
{USAGE}"
                    )
                })?);
            }
            "--proxy" => {
                let v = value("--proxy")?;
                let (prefix, upstream) = v.split_once('=').ok_or_else(|| {
                    format!("`--proxy` takes PREFIX=UPSTREAM, for example `--proxy /api=http://127.0.0.1:3000`.\n{USAGE}")
                })?;
                proxies.push((prefix.to_owned(), upstream.to_owned()));
            }
            "--acme" => acme = Some(value("--acme")?),
            "--staging" => staging = true,
            "--acme-directory" => directory = Some(value("--acme-directory")?),
            "--acme-ca-root" => ca_root = Some(value("--acme-ca-root")?),
            "--acme-store" => store = Some(value("--acme-store")?),
            "--secret-store" => secret_store = Some(value("--secret-store")?),
            "--secret-store-os" => secret_os = true,
            "--http-bind" => http_bind = Some(value("--http-bind")?),
            "--also-name" => also.push(value("--also-name")?),
            "--renew-check-every" => {
                let v = value("--renew-check-every")?;
                check_every = Some(v.parse::<u64>().map_err(|_| {
                    format!("`--renew-check-every` takes a number of seconds, for example `--renew-check-every 60`.\n{USAGE}")
                })?);
            }
            other => {
                let hint = suggestion(other)
                    .map(|s| format!(" Did you mean `{s}`?"))
                    .unwrap_or_default();
                return Err(format!(
                    "unknown option `{other}` (a typo is not ignored).{hint} Run `webservant --help` to see every option."
                ));
            }
        }
    }
    if let Some(path) = config {
        if other_flags {
            return Err(format!(
                "`--config` cannot be combined with other site options: put them in the file.\n{USAGE}"
            ));
        }
        return settings_from_file(&path, read);
    }
    if acme.is_none()
        && (staging
            || store.is_some()
            || secret_store.is_some()
            || secret_os
            || !also.is_empty()
            || directory.is_some()
            || ca_root.is_some()
            || check_every.is_some())
    {
        return Err(format!(
            "`--staging`, `--acme-store`, `--also-name`, `--acme-directory`, `--acme-ca-root` and `--renew-check-every` only apply with `--acme you@example.org`.
{USAGE}"
        ));
    }
    let tls = match (cert, key) {
        (Some(c), Some(k)) => Some(webservant::TlsFiles {
            cert: Some(c.into()),
            key: Some(k.into()),
        }),
        (None, None) => None,
        _ => return Err(webservant::Error::HalfCertificate.to_string()),
    };
    Ok(webservant::Settings {
        name,
        files: files.map(Into::into),
        bind,
        http_bind,
        adapter: None,
        dotfiles: dot,
        max_body_bytes: max_body,
        tls,
        acme: acme.map(|contact| webservant::AcmeSettings {
            contact,
            staging,
            directory,
            ca_root_pem_file: ca_root.map(Into::into),
            store: store.map(Into::into),
            secret_store: secret_store.map(Into::into),
            secret_store_os: secret_os,
            also_names: also,
            check_every_secs: check_every,
        }),
        proxy: proxies
            .into_iter()
            .map(|(prefix, upstream)| webservant::ProxyRoute {
                prefix,
                upstream,
                ..Default::default()
            })
            .collect(),
    })
}

fn parse(args: Vec<String>) -> Result<webservant::Site, String> {
    let settings = settings_from_args(args)?;
    webservant::Site::from_settings(&settings).map_err(|e| e.to_string())
}

/// `webservant check`: one real issuance against staging (or the configured test CA), then clean up. Exit 0 if a certificate was issued.
async fn run_check(site: webservant::Site) -> ExitCode {
    match site.check_reachable().await {
        Ok(r) if r.is_reachable() => {
            println!(
                "OK: {} issued a certificate for {}. Nothing was kept.",
                r.directory,
                r.names.join(", ")
            );
            ExitCode::SUCCESS
        }
        Ok(r) => {
            eprintln!(
                "NOT REACHABLE ({}): {}",
                r.directory,
                r.failure
                    .unwrap_or_else(|| "no certificate was issued".into())
            );
            ExitCode::FAILURE
        }
        Err(e) => {
            eprintln!("webservant: {e}");
            ExitCode::FAILURE
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(args.first().map(String::as_str), Some("--version" | "-V")) {
        println!("webservant {}", env!("CARGO_PKG_VERSION"));
        return ExitCode::SUCCESS;
    }
    if matches!(args.first().map(String::as_str), Some("help"))
        || args.iter().any(|a| a == "--help" || a == "-h")
    {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let check = args.first().map(String::as_str) == Some("check");
    let site = match parse(args) {
        Ok(s) => s,
        Err(msg) => {
            eprintln!("{msg}");
            return ExitCode::from(2);
        }
    };
    for line in site.proxy_warnings() {
        eprintln!("webservant: warning: {line}");
    }
    if check {
        return run_check(site).await;
    }
    let running = match site.start().await {
        Ok(r) => r,
        Err(e) => {
            eprintln!("webservant: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("serving {}  (Ctrl-C to stop)", running.url());
    webservant::shutdown_signal().await;
    match running.shutdown().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("webservant: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every `webservant ...` command line shown in a code block of the README and the quickstart must be accepted by the real argument parser,
    /// so a page cannot teach a flag that does not exist.
    #[test]
    fn a_config_file_error_does_not_quote_the_file() {
        // A broken line, a value of the wrong type, and an unknown key: each is something a parser's own message would repeat.
        for text in [
            "name = \"x\"
bind = CANARY-VALUE
",
            "name = \"x\"
proxy = \"http://user:CANARY-VALUE@host\"
",
            "name = \"x\"
CANARY-VALUE = 1
",
        ] {
            let e = settings_from_args_with(
                vec!["serve".into(), "--config".into(), "site.toml".into()],
                &|_| Ok(text.to_owned()),
            )
            .unwrap_err();
            assert!(
                e.contains("not a valid site") && e.contains("line 2"),
                "{e}"
            );
            assert!(!e.contains("CANARY"), "{e}");
        }
    }

    #[test]
    fn the_documented_commands_parse() {
        let mut seen = 0;
        // The file `--config` examples point at is the README's own `toml` block, so that is checked too.
        let site_toml = include_str!("../README.md")
            .replace('\r', "")
            .split_once("```toml\n  # site.toml\n")
            .and_then(|(_, rest)| rest.split_once("```"))
            .expect("the README shows a site.toml")
            .0
            .to_owned();
        for (name, text) in [
            ("README.md", include_str!("../README.md")),
            ("docs/QUICKSTART.md", include_str!("../docs/QUICKSTART.md")),
        ] {
            let mut in_block = false;
            for line in text.lines() {
                if line.trim_start().starts_with("```") {
                    in_block = !in_block;
                    continue;
                }
                let line = line.trim();
                if in_block && line.starts_with("webservant ") && !line.contains("...") {
                    let args: Vec<String> =
                        line.split_whitespace().skip(1).map(str::to_owned).collect();
                    settings_from_args_with(args, &|_| Ok(site_toml.clone()))
                        .unwrap_or_else(|e| panic!("{name}: `{line}` does not parse: {e}"));
                    seen += 1;
                }
            }
        }
        assert!(
            seen >= 5,
            "found only {seen} documented commands: the extraction broke"
        );
    }

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn flags_become_settings() {
        let s = settings_from_args(args(&[
            "serve",
            "--files",
            "pub",
            "--name",
            "example.org",
            "--acme",
            "me@example.org",
            "--staging",
            "--also-name",
            "www.example.org",
            "--proxy",
            "/api=http://127.0.0.1:3000",
            "--proxy",
            "/ws=http://127.0.0.1:4000",
            "--acme-store",
            "keep/here",
            "--dotfiles",
        ]))
        .unwrap();
        assert_eq!(s.name, "example.org");
        assert_eq!(s.files.as_deref(), Some(std::path::Path::new("pub")));
        assert!(s.dotfiles);
        let a = s.acme.unwrap();
        assert_eq!(
            (a.contact.as_str(), a.staging, a.also_names.as_slice()),
            ("me@example.org", true, &["www.example.org".to_owned()][..])
        );
        assert_eq!(a.store.as_deref(), Some(std::path::Path::new("keep/here")));
        assert_eq!(s.proxy.len(), 2, "--proxy is repeatable");
        assert_eq!(
            (s.proxy[0].prefix.as_str(), s.proxy[0].upstream.as_str()),
            ("/api", "http://127.0.0.1:3000")
        );
        assert_eq!(
            (s.proxy[1].prefix.as_str(), s.proxy[1].upstream.as_str()),
            ("/ws", "http://127.0.0.1:4000")
        );
    }

    #[test]
    fn renew_check_every_is_a_number_of_seconds_and_needs_acme() {
        let s = settings_from_args(args(&[
            "serve",
            "--files",
            "pub",
            "--name",
            "example.org",
            "--acme",
            "me@example.org",
            "--renew-check-every",
            "30",
        ]))
        .unwrap();
        assert_eq!(s.acme.unwrap().check_every_secs, Some(30));
        for bad in [
            &["serve", "--renew-check-every", "30"][..],
            &[
                "serve",
                "--acme",
                "me@example.org",
                "--renew-check-every",
                "soon",
            ][..],
            &["serve", "--acme", "me@example.org", "--renew-check-every"][..],
        ] {
            assert!(settings_from_args(args(bad)).is_err(), "{bad:?}");
        }
        assert_eq!(
            suggestion("--renew-check-evry"),
            Some("--renew-check-every")
        );
    }

    #[test]
    fn a_typo_gets_a_suggestion_and_no_wall_of_usage() {
        let e = settings_from_args(args(&["serve", "--flies", "x"])).unwrap_err();
        assert!(
            e.contains("`--flies`") && e.contains("Did you mean `--files`?"),
            "{e}"
        );
        assert!(
            e.lines().count() == 1,
            "the error must be one line, not the usage wall: {e}"
        );
        // Something that resembles nothing gets no guess.
        let e = settings_from_args(args(&["serve", "--zzzzzzzz", "x"])).unwrap_err();
        assert!(!e.contains("Did you mean"), "{e}");
        assert_eq!(suggestion("--acm"), Some("--acme"));
    }

    #[test]
    fn a_config_file_is_the_whole_site() {
        let read = |_: &str| Ok("\u{feff}name = \"example.org\"\nfiles = \"pub\"\n".to_owned());
        for command in ["serve", "check"] {
            let s = settings_from_args_with(args(&[command, "--config", "s.toml"]), &read).unwrap();
            assert_eq!(s.name, "example.org");
            assert_eq!(s.files.as_deref(), Some(std::path::Path::new("pub")));
        }
        for mixed in [
            &["serve", "--config", "s.toml", "--dotfiles"][..],
            &["serve", "--bind", "127.0.0.1:0", "--config", "s.toml"][..],
            &["serve", "--config", "s.toml", "--config", "t.toml"][..],
            &["serve", "--config"][..],
        ] {
            assert!(
                settings_from_args_with(args(mixed), &read).is_err(),
                "{mixed:?}"
            );
        }
        let typo = |_: &str| Ok("name = \"a\"\nfils = \"pub\"\n".to_owned());
        let e = settings_from_args_with(args(&["serve", "--config", "s.toml"]), &typo).unwrap_err();
        assert!(e.contains("s.toml") && e.contains("line 2"), "{e}");
        let e = settings_from_args(args(&["serve", "--config", "no/such.toml"])).unwrap_err();
        assert!(
            e.contains("cannot read") && e.contains("no/such.toml"),
            "{e}"
        );
    }

    #[test]
    fn mistakes_are_named() {
        for bad in [
            &["serve", "--flies", "x"][..],
            &["serve", "--staging"][..],
            &["serve", "--cert", "c.pem"][..],
            &["serve", "--proxy", "nope"][..],
            &["serve", "--files"][..],
            &["frobnicate"][..],
        ] {
            assert!(settings_from_args(args(bad)).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn a_site_option_without_acme_is_refused_for_each_flag_alone() {
        for flags in [
            &["--staging"][..],
            &["--acme-store", "d"],
            &["--secret-store", "f"],
            &["--secret-store-os"],
            &["--also-name", "x.example.org"],
            &["--acme-directory", "https://x/dir"],
            &["--acme-ca-root", "r.pem"],
            &["--renew-check-every", "5"],
        ] {
            let mut a = vec!["serve", "--files", "pub"];
            a.extend_from_slice(flags);
            let e = settings_from_args(args(&a)).unwrap_err();
            assert!(e.contains("only apply with"), "{flags:?}: {e}");
        }
    }

    #[test]
    fn a_certificate_and_its_key_together_are_accepted_and_one_alone_is_not() {
        let s = settings_from_args(args(&[
            "serve", "--files", "pub", "--cert", "c.pem", "--key", "k.pem",
        ]))
        .unwrap();
        let t = s.tls.unwrap();
        assert_eq!(t.cert.as_deref(), Some(std::path::Path::new("c.pem")));
        assert_eq!(t.key.as_deref(), Some(std::path::Path::new("k.pem")));
        assert!(settings_from_args(args(&["serve", "--files", "pub", "--cert", "c.pem"])).is_err());
    }

    #[test]
    fn a_config_file_error_names_the_line_and_the_column() {
        let e = settings_from_args_with(args(&["serve", "--config", "site.toml"]), &|_| {
            Ok("name = \"x\"\nbind = CANARY\n".to_owned())
        })
        .unwrap_err();
        assert!(e.contains("line 2, column 8"), "{e}");
    }

    #[test]
    fn a_mistyped_option_suggests_the_close_one_and_a_far_one_suggests_nothing() {
        assert_eq!(suggestion("--stagin"), Some("--staging"));
        assert_eq!(suggestion("--stagging"), Some("--staging"));
        assert_eq!(suggestion("--stoging"), Some("--staging"));
        assert_eq!(suggestion("--zzzzzzzzzz"), None);
        // A prefix of a long option is three or more edits away, so it is not close: skipping the rest of the option must cost something.
        assert_eq!(suggestion("--renew"), None);
        assert_eq!(suggestion("--acme-d"), Some("--acme"));
    }
}
