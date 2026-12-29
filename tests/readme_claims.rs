// SPDX-License-Identifier: MIT OR Apache-2.0
//! README claims that no other test pins: the default address, the plain-HTTP redirect of automatic HTTPS, and a body limit that applies
//! to the whole site and not only to proxy routes.

use std::time::Duration;

use httpant::BoxFuture;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use webservant::{Acme, AcmeClient, AcmeError, ChallengeKind, Challenges, Issued, Site};

async fn exchange(addr: std::net::SocketAddr, head: &str, body: &[u8]) -> String {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(head.as_bytes()).await.unwrap();
    let _ = s.write_all(body).await;
    let mut out = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(10), s.read_to_end(&mut out)).await;
    String::from_utf8_lossy(&out).into_owned()
}

#[test]
fn the_default_address_is_this_machine_only_on_port_8080() {
    let addr: std::net::SocketAddr = webservant::DEFAULT_BIND.parse().unwrap();
    assert!(
        addr.ip().is_loopback(),
        "the default must not be exposed: {addr}"
    );
    assert_eq!(addr.port(), 8080);
}

#[tokio::test]
async fn the_body_limit_applies_to_a_site_with_no_proxy() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "hi").unwrap();
    let site = Site::new("localhost")
        .files(dir.path())
        .bind("127.0.0.1:0")
        .max_body_bytes(1024)
        .start()
        .await
        .unwrap();
    let body = vec![b'x'; 8192];
    let head = format!(
        "POST / HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let reply = exchange(site.addr(), &head, &body).await;
    let status = reply.split_whitespace().nth(1).unwrap_or("");
    assert_eq!(
        status, "413",
        "an oversized body is refused on any path: {reply:?}"
    );
    site.shutdown().await.unwrap();
}

/// A CA that issues one self-signed certificate for the names asked, enough to start the site.
struct OneCert;

impl AcmeClient for OneCert {
    fn obtain<'a>(
        &'a self,
        names: &'a [String],
        _challenges: &'a Challenges,
        _kind: ChallengeKind,
    ) -> BoxFuture<'a, Result<Issued, AcmeError>> {
        Box::pin(async move {
            let key = rcgen::KeyPair::generate().unwrap();
            let cert = rcgen::CertificateParams::new(names.to_vec())
                .unwrap()
                .self_signed(&key)
                .unwrap();
            Ok(Issued {
                chain_pem: cert.pem(),
                key_pem: key.serialize_pem(),
            })
        })
    }
}

#[tokio::test]
async fn the_plain_port_redirects_to_https() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "hi").unwrap();
    let store = tempfile::tempdir().unwrap();
    let site = Site::new("localhost")
        .files(dir.path())
        .bind("127.0.0.1:0")
        .http_bind("127.0.0.1:0")
        .acme(
            Acme::new("me@example.test")
                .store(store.path())
                .client(OneCert)
                .check_every(Duration::from_secs(3600)),
        )
        .start()
        .await
        .unwrap();
    let https_port = site.addr().port();
    let reply = exchange(
        site.http_addr().unwrap(),
        "GET /page?x=1 HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
        b"",
    )
    .await;
    let status: u16 = reply.split_whitespace().nth(1).unwrap().parse().unwrap();
    assert!(
        (300..400).contains(&status),
        "expected a redirect: {reply:?}"
    );
    let want = format!("https://localhost:{https_port}/page?x=1");
    assert!(
        reply
            .lines()
            .any(|l| l.to_ascii_lowercase().starts_with("location:") && l.contains(&want)),
        "the Location must be {want}: {reply:?}"
    );
    site.shutdown().await.unwrap();
}

/// The README lists every environment variable the program reads; a new `env::var` in the source must be added there.
#[test]
fn the_readme_names_every_environment_variable_the_source_reads() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = std::fs::read_to_string(root.join("README.md")).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(root.join("src")).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for call in ["env::var(\"", "env::var_os(\""] {
            for part in text.split(call).skip(1) {
                if let Some(name) = part.split('"').next() {
                    seen.insert(name.to_string());
                }
            }
        }
    }
    let want: std::collections::BTreeSet<String> = [
        "HOME",
        "LOCALAPPDATA",
        "SystemRoot",
        "WEBSERVANT_SECRET_PASSPHRASE",
        "XDG_DATA_HOME",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    assert_eq!(
        seen, want,
        "the source reads a different set of variables; update the README sentence and this list"
    );
    for name in &want {
        assert!(
            readme.contains(&format!("`{name}`")),
            "the README must name `{name}`"
        );
    }
}

/// The `toml` example under "A config file" parses as `Settings`, builds a site, and its `proxy` line is the one entry the README says it is.
#[test]
fn the_readme_config_file_example_parses_and_has_its_proxy_entry() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = std::fs::read_to_string(root.join("README.md"))
        .unwrap()
        .replace("\r\n", "\n");
    let block = readme
        .split("```toml\n")
        .nth(1)
        .and_then(|rest| rest.split("```").next())
        .expect("a toml block in the README");
    let text: String = block
        .lines()
        .map(|l| l.trim_start().to_owned() + "\n")
        .collect();
    let settings: webservant::Settings =
        toml::from_str(&text).expect("the example is valid Settings");
    assert_eq!(settings.proxy.len(), 1);
    assert_eq!(settings.proxy[0].prefix, "/api");
    assert_eq!(settings.proxy[0].upstream, "http://127.0.0.1:3000");
    // The key name a reader needs for a longer wait is in the example, with the value the README says is the default.
    assert_eq!(settings.proxy[0].response_timeout_secs, Some(60));
    webservant::Site::from_settings(&settings).expect("the example builds a site");
}

/// The README's first program: `Site::new(name).files(dir).serve().await` runs until stopped and answers requests (a bind is added so the
/// test does not take port 8080). The server is stopped by dropping its task.
#[tokio::test]
async fn the_three_call_serve_program_serves_files_until_it_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("index.html"), "from serve").unwrap();
    let addr = {
        let probe = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        probe.local_addr().unwrap()
    };
    let root = dir.path().to_owned();
    let task = tokio::spawn(async move {
        Site::new("localhost")
            .files(root)
            .bind(addr.to_string())
            .serve()
            .await
    });
    let mut reply = String::new();
    for _ in 0..100 {
        if let Ok(Ok(mut s)) =
            tokio::time::timeout(Duration::from_secs(1), TcpStream::connect(addr)).await
        {
            s.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                .await
                .unwrap();
            let mut out = Vec::new();
            let _ = tokio::time::timeout(Duration::from_secs(10), s.read_to_end(&mut out)).await;
            reply = String::from_utf8_lossy(&out).into_owned();
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        !task.is_finished(),
        "serve() returned: it must run until stopped"
    );
    task.abort();
    assert!(reply.starts_with("HTTP/1.1 200"), "{reply}");
    assert!(reply.ends_with("from serve"), "{reply}");
}

/// The connect-timeout sentences (README, `ProxyOptions`, `ProxyRoute`, `configurant.toml`) and the program use one number: the README names the
/// threshold of the startup warning, and a site warns above it and not at it. A wording or a number changed in one place and not the others fails.
#[test]
fn the_connect_timeout_texts_and_the_warning_threshold_agree() {
    use webservant::ProxyOptions;
    let readme = include_str!("../README.md");
    let marker = "connect timeout is above ";
    let at = readme
        .find(marker)
        .expect("the README names the warning threshold")
        + marker.len();
    let limit: u64 = readme[at..]
        .split(' ')
        .next()
        .unwrap()
        .parse()
        .expect("a number of seconds follows");
    for (name, text) in [
        ("README.md", readme),
        ("src/proxy.rs", include_str!("../src/proxy.rs")),
        ("src/settings.rs", include_str!("../src/settings.rs")),
        ("configurant.toml", include_str!("../configurant.toml")),
    ] {
        assert!(
            text.contains(&format!("about {limit} s on Windows; Linux not run")),
            "{name} does not carry the measured limit {limit}"
        );
    }
    let site = |secs: u64| {
        Site::new("localhost").proxy_with(
            "/x",
            "http://127.0.0.1:1",
            ProxyOptions {
                connect_timeout: Duration::from_secs(secs),
                ..ProxyOptions::default()
            },
        )
    };
    assert!(site(limit).proxy_warnings().is_empty(), "at {limit} s");
    assert_eq!(site(limit + 1).proxy_warnings().len(), 1, "above {limit} s");
}

/// What a reader of the README learns about the timeouts: where they are set (no command-line flag; the program refuses one), which one a slow
/// upstream meets (the behaviour is `proxy::a_response_timeout_makes_a_504_and_the_default_waits` and `proxy::an_idle_timeout_cuts_off_a_response_that_goes_quiet`),
/// and where the startup warning goes.
#[test]
fn the_readme_says_where_the_timeouts_are_set_and_which_one_a_slow_upstream_meets() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let readme = std::fs::read_to_string(root.join("README.md"))
        .unwrap()
        .replace("\r\n", " ")
        .replace('\n', " ");
    let readme: String = readme.split_whitespace().collect::<Vec<_>>().join(" ");
    for needle in [
        "There is no command-line flag for the timeouts",
        "an app that accepts the connection and sends nothing meets the response head timeout",
        "an app that sends its head and then goes quiet meets the quiet body timeout",
        "the program prints a warning on standard error",
    ] {
        assert!(readme.contains(needle), "README.md lacks: {needle}");
    }
    // The first sentence is true: the program refuses a timeout flag as a mistake (exit 2), for both spellings a reader might try.
    for flag in ["--connect-timeout-secs", "--proxy-timeout"] {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_webservant"))
            .args(["serve", flag, "5"])
            .output()
            .unwrap();
        assert_eq!(o.status.code(), Some(2), "{flag}");
    }
}

fn readme_text() -> String {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(root.join("README.md"))
        .unwrap()
        .replace("\r\n", "\n")
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The README's second `toml` block (a slow app, all three timeouts) parses as `Settings` and carries the three keys with the values the prose names.
#[test]
fn the_readme_shows_all_three_timeout_keys_in_a_parsed_toml_example() {
    let readme = readme_text();
    let block = readme
        .split("```toml\n")
        .nth(2)
        .and_then(|rest| rest.split("```").next())
        .expect("a second toml block in the README");
    let text: String = block
        .lines()
        .map(|l| l.trim_start().to_owned() + "\n")
        .collect();
    let settings: webservant::Settings =
        toml::from_str(&text).expect("the slow-app example is valid Settings");
    let route = &settings.proxy[0];
    assert_eq!(route.connect_timeout_secs, Some(10));
    assert_eq!(route.response_timeout_secs, Some(90));
    assert_eq!(route.idle_timeout_secs, Some(90));
    webservant::Site::from_settings(&settings).expect("the example builds a site");
}

/// The warning line the README quotes is the one the program builds (`src/proxy.rs` `connect_timeout_warning`, printed by `src/main.rs` with the `webservant: warning: ` prefix),
/// the `504` body it names is the one the proxy sends (`src/proxy.rs:210`; asserted by `proxy::a_response_timeout_makes_a_504_and_the_default_waits`), and the
/// `--config` mixing refusal it names is the one the program prints (`src/main.rs:172`).
#[test]
fn the_readme_quotes_the_warning_the_504_body_and_the_config_refusal_as_the_program_prints_them() {
    let readme = one_line(&readme_text());
    let settings: webservant::Settings = toml::from_str(
        "name = \"localhost\"\nproxy = [{ prefix = \"/slow\", upstream = \"http://127.0.0.1:1\", connect_timeout_secs = 70 }]\n",
    )
    .unwrap();
    let site = webservant::Site::from_settings(&settings).unwrap();
    let line = format!("webservant: warning: {}", site.proxy_warnings()[0]);
    assert!(readme.contains(&line), "README.md does not quote: {line}");
    assert!(
        readme.contains("`504` with the body `gateway timeout`"),
        "README.md does not name the 504 body"
    );
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_webservant"))
        .args(["serve", "--config", "s.toml", "--dotfiles"])
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
    let said = "`--config` cannot be combined with other site options";
    assert!(String::from_utf8_lossy(&o.stderr).contains(said));
    assert!(readme.contains(said), "README.md does not say: {said}");
}

/// What run 11's reader was unsure of: which keys are required (`settings::only_the_name_is_needed_and_the_rest_defaults`), that `proxy` takes several routes
/// (the README's slow-app block has two, parsed here), that a slow first answer needs only `response_timeout_secs` (`proxy::a_response_timeout_makes_a_504_and_the_default_waits`,
/// whose control lets a 3 s head wait through on the default idle timeout), and that the connect timeout is used as given (the warning line carries the 70 s).
#[test]
fn the_readme_answers_what_is_required_how_many_routes_and_what_a_slow_app_needs() {
    let readme = readme_text();
    let block = readme
        .split("```toml\n")
        .nth(2)
        .and_then(|rest| rest.split("```").next())
        .unwrap();
    let settings: webservant::Settings = toml::from_str(block).unwrap();
    assert_eq!(settings.proxy.len(), 2);
    // `name` is what a file must have: with it and a folder the site builds; a folder without a name is refused when the site is built (`src/settings.rs:99`).
    let built = |text: &str| webservant::Site::from_settings(&toml::from_str(text).unwrap());
    assert!(built("name = \"x\"\nfiles = \"x\"").is_ok());
    assert!(built("files = \"x\"").is_err());
    let readme = one_line(&readme);
    for needle in [
        "Only `name` is required",
        "`proxy` takes any number of routes",
        "To let a slow first answer through, set only `response_timeout_secs`",
        "`idle_timeout_secs` matters only once the answer has started and then goes quiet",
        "webservant does not cap `connect_timeout_secs`",
    ] {
        assert!(readme.contains(needle), "README.md lacks: {needle}");
    }
}
