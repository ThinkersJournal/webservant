// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Settings` filled by ConfigurAnt (published 0.8.14) through the schema in `configurant.toml`: layering, validation, and binding to the
//! struct. The same document read directly with serde is the cross-check, so a key the schema forgot shows up as a difference.

use configurant::{Loader, Schema};
use webservant::{AcmeSettings, ProxyRoute, Settings, Site, TlsFiles};

const SCHEMA: &str = include_str!("../configurant.toml");

const FILE: &str = r#"
name = "example.org"
files = "./public"
bind = "0.0.0.0:443"
http_bind = "0.0.0.0:80"
dotfiles = true
max_body_bytes = 10485760

[acme]
contact = "you@example.org"
staging = true
store = "/var/lib/webservant"
also_names = ["www.example.org"]
check_every_secs = 3600

[tls]
cert = "c.pem"
key = "k.pem"

[[proxy]]
prefix = "/api"
upstream = "http://127.0.0.1:3000"
connect_timeout_secs = 2
response_timeout_secs = 30
idle_timeout_secs = 45
"#;

fn settings_from(file: &str) -> Settings {
    let schema = Schema::parse(SCHEMA).expect("the shipped schema parses");
    let config = Loader::new(&schema)
        .file("webservant.toml", file)
        .build()
        .unwrap_or_else(|e| panic!("{e:?}"));
    config.deserialize::<Settings>().unwrap()
}

#[test]
fn configurant_fills_settings_the_same_as_reading_the_file_directly() {
    let via_configurant = settings_from(FILE);
    let direct: Settings = toml::from_str(FILE).unwrap();
    assert_eq!(
        via_configurant, direct,
        "ConfigurAnt and serde disagree about the same document"
    );
    // Spot checks, so the comparison above cannot pass by both being empty.
    assert_eq!(via_configurant.name, "example.org");
    assert_eq!(
        via_configurant.acme.as_ref().unwrap().also_names,
        vec!["www.example.org".to_string()]
    );
    assert_eq!(
        via_configurant.acme.as_ref().unwrap().check_every_secs,
        Some(3600)
    );
    assert_eq!(
        via_configurant.proxy,
        vec![ProxyRoute {
            prefix: "/api".into(),
            upstream: "http://127.0.0.1:3000".into(),
            connect_timeout_secs: Some(2),
            response_timeout_secs: Some(30),
            idle_timeout_secs: Some(45),
        }]
    );
    assert!(via_configurant.dotfiles);
    assert_eq!(via_configurant.max_body_bytes, Some(10_485_760));
}

#[tokio::test]
async fn with_nothing_set_under_acme_or_tls_the_site_is_plain_http() {
    let tmp = tempfile::tempdir().unwrap();
    std::fs::write(tmp.path().join("index.html"), "plain").unwrap();
    let doc = format!(
        "name = \"localhost\"
files = {}
bind = \"127.0.0.1:0\"
",
        serde_json::to_string(tmp.path()).unwrap()
    );
    let mut s = settings_from(&doc);
    // ConfigurAnt 0.8.14 leaves unset tables absent; 0.6.3 handed over empty ones, as other settings systems may.
    assert!(
        s.acme.is_none() && s.tls.is_none() && s.proxy.is_empty(),
        "{s:?}"
    );
    // So set the empty tables by hand: they must count as absent.
    s.acme = Some(AcmeSettings::default());
    s.tls = Some(TlsFiles::default());
    let site = Site::from_settings(&s).unwrap().start().await.unwrap();
    assert!(
        site.url().starts_with("http://"),
        "an empty acme table must not turn automatic certificates on"
    );
    let text = httpant::Client::new()
        .get(site.url())
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert_eq!(text, "plain");
    site.shutdown().await.unwrap();
}

#[test]
fn one_acme_key_turns_automatic_certificates_on() {
    let s =
        settings_from("name = \"example.org\"\nfiles = \"./p\"\n[acme]\ncontact = \"a@b.org\"\n");
    assert_eq!(
        s.acme,
        Some(AcmeSettings {
            contact: "a@b.org".into(),
            ..Default::default()
        })
    );
}

#[test]
fn configurant_validates_before_webservant_sees_anything() {
    let schema = Schema::parse(SCHEMA).unwrap();
    // A missing required name, an out-of-range number and a misspelled key are all refused by ConfigurAnt, with named errors.
    for (doc, mention) in [
        ("files = \"x\"\n", "name"),
        (
            "name = \"a\"\n[acme]\ncheck_every_secs = 0\n",
            "check_every_secs",
        ),
        ("name = \"a\"\nfils = \"x\"\n", "fils"),
    ] {
        let err = Loader::new(&schema)
            .file("w.toml", doc)
            .build()
            .err()
            .unwrap_or_else(|| panic!("{doc} was accepted"));
        assert!(
            format!("{err:?}").contains(mention) || err.to_string().contains(mention),
            "{doc}: {err:?}"
        );
    }
}

#[test]
fn environment_overrides_the_file_and_flags_override_both() {
    let schema = Schema::parse(SCHEMA).unwrap();
    let env = |pairs: &[(&str, &str)]| {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    };
    let s: Settings = Loader::new(&schema)
        .file("w.toml", FILE)
        .env(env(&[
            ("WEBSERVANT_NAME", "env.example.org"),
            ("WEBSERVANT_BIND", "0.0.0.0:8443"),
            ("WEBSERVANT_ACME_CHECK_EVERY_SECS", "60"),
            ("PATH", "/ignored"),
        ]))
        .cli(
            ["--name", "cli.example.org", "--max-body=5"]
                .map(String::from)
                .to_vec(),
        )
        .build()
        .unwrap_or_else(|e| panic!("{e:?}"))
        .deserialize()
        .unwrap();
    assert_eq!(s.name, "cli.example.org", "flag over environment over file");
    assert_eq!(s.bind.as_deref(), Some("0.0.0.0:8443"));
    assert_eq!(s.max_body_bytes, Some(5));
    assert_eq!(s.acme.unwrap().check_every_secs, Some(60));
    assert_eq!(s.http_bind.as_deref(), Some("0.0.0.0:80"), "file kept");
    assert_eq!(s.proxy.len(), 1);

    // With no file at all, and a misspelled variable under the prefix refused by name.
    let s: Settings = Loader::new(&schema)
        .env(env(&[
            ("WEBSERVANT_NAME", "a.org"),
            ("WEBSERVANT_ACME_CONTACT", "a@b.org"),
            ("WEBSERVANT_ACME_ALSO_NAMES", "www.a.org"),
        ]))
        .cli(vec!["--staging".into()])
        .build()
        .unwrap_or_else(|e| panic!("{e:?}"))
        .deserialize()
        .unwrap();
    let acme = s.acme.unwrap();
    assert!(acme.staging);
    assert_eq!(acme.also_names, ["www.a.org"]);
    let err = Loader::new(&schema)
        .env(env(&[("WEBSERVANT_NAME", "a"), ("WEBSERVANT_FILS", "x")]))
        .build()
        .expect_err("a typo under the prefix is refused");
    assert!(format!("{err:?}").contains("WEBSERVANT_FILS"), "{err:?}");
}

/// Every single-valued setting has an environment name, so a new key cannot be added without one.
#[test]
fn every_value_in_the_schema_has_an_environment_name() {
    let schema = Schema::parse(SCHEMA).unwrap();
    assert!(schema.values().len() >= 16);
    for v in schema.values() {
        let want = format!("WEBSERVANT_{}", v.key.replace('.', "_").to_uppercase());
        assert_eq!(v.env.as_deref(), Some(want.as_str()), "{}", v.key);
    }
}
