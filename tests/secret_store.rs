// SPDX-License-Identifier: MIT OR Apache-2.0
//! The account and certificate keys kept in a SecretAnt store: issued once, reused after a restart, never written to the store directory.

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use httpant::BoxFuture;
use secretant::{FileStore, KdfParams, SecretValue, Store as _};
use webservant::{
    Acme, AcmeClient, AcmeError, ChallengeKind, Challenges, Issued, SecretUnlock, Site,
};

#[derive(Clone, Default)]
struct FakeCa {
    calls: Arc<AtomicUsize>,
}

impl AcmeClient for FakeCa {
    fn obtain<'a>(
        &'a self,
        names: &'a [String],
        _c: &'a Challenges,
        _k: ChallengeKind,
    ) -> BoxFuture<'a, Result<Issued, AcmeError>> {
        Box::pin(async move {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let params = rcgen::CertificateParams::new(names.to_vec()).unwrap();
            let key = rcgen::KeyPair::generate().unwrap();
            let cert = params.self_signed(&key).unwrap();
            Ok(Issued {
                chain_pem: cert.pem(),
                key_pem: key.serialize_pem(),
            })
        })
    }
}

fn site(dir: &std::path::Path, secrets: &std::path::Path, pass: &str, ca: FakeCa) -> Site {
    let root = dir.join("public");
    fs::create_dir_all(&root).unwrap();
    Site::new("localhost")
        .files(&root)
        .bind("127.0.0.1:0")
        .http_bind("127.0.0.1:0")
        .acme(
            Acme::new("me@example.test")
                .store(dir.join("store"))
                .secret_store(secrets, SecretUnlock::Passphrase(pass.into()))
                .client(ca)
                .check_every(Duration::from_secs(3600)),
        )
}

#[tokio::test]
async fn the_key_lives_in_the_secret_store_and_survives_a_restart() {
    let tmp = tempfile::tempdir().unwrap();
    let secrets = tmp.path().join("keys.secrets");
    let pass = &right_pass();
    FileStore::create_with_params(
        &secrets,
        &SecretValue::from_string(pass.into()),
        KdfParams {
            m_kib: 8,
            t: 1,
            p: 1,
        },
    )
    .unwrap();
    let ca = FakeCa::default();
    let running = site(tmp.path(), &secrets, pass, ca.clone())
        .start()
        .await
        .unwrap();
    running.shutdown().await.unwrap();
    assert_eq!(ca.calls.load(Ordering::SeqCst), 1);

    // The key is in the secret store and no key file is in the store directory.
    let store = FileStore::open(&secrets, &SecretValue::from_string(pass.into())).unwrap();
    let names = store.list();
    assert!(
        names.iter().any(|n| n.starts_with("webservant/cert-key/")),
        "{names:?}"
    );
    let key = store
        .get(
            names
                .iter()
                .find(|n| n.starts_with("webservant/cert-key/"))
                .unwrap(),
        )
        .unwrap();
    assert!(
        std::str::from_utf8(key.expose())
            .unwrap()
            .contains("PRIVATE KEY")
    );
    let files: Vec<_> = walk(&tmp.path().join("store"));
    assert!(files.iter().any(|f| f.ends_with("chain.pem")), "{files:?}");
    assert!(!files.iter().any(|f| f.ends_with("key.pem")), "{files:?}");
    for f in &files {
        assert!(
            !fs::read_to_string(f)
                .unwrap_or_default()
                .contains("PRIVATE KEY"),
            "{f}"
        );
    }
    drop(store);

    // A restart reads the same key back instead of asking the CA again.
    let running = site(tmp.path(), &secrets, pass, ca.clone())
        .start()
        .await
        .unwrap();
    running.shutdown().await.unwrap();
    assert_eq!(
        ca.calls.load(Ordering::SeqCst),
        1,
        "the stored certificate and key were reused"
    );
}

#[tokio::test]
async fn a_wrong_passphrase_stops_the_site_without_echoing_it() {
    let tmp = tempfile::tempdir().unwrap();
    let secrets = tmp.path().join("keys.secrets");
    FileStore::create_with_params(
        &secrets,
        &SecretValue::from_string(right_pass()),
        KdfParams {
            m_kib: 8,
            t: 1,
            p: 1,
        },
    )
    .unwrap();
    let ca = FakeCa::default();
    let err = match site(tmp.path(), &secrets, &wrong_pass(), ca.clone())
        .start()
        .await
    {
        Ok(_) => panic!("started with the wrong passphrase"),
        Err(e) => e.to_string(),
    };
    assert!(err.contains("secret store"), "{err}");
    assert_eq!(
        ca.calls.load(Ordering::SeqCst),
        0,
        "the CA was not asked for a certificate that could not be kept"
    );
    assert!(
        !err.contains(&wrong_pass()) && !err.contains(&right_pass()),
        "{err}"
    );
}

fn walk(dir: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p.display().to_string());
        }
    }
    out
}

/// Planted values are built at run time, so no secret-shaped literal is committed; the checks still search for exactly these strings.
fn right_pass() -> String {
    ["right", "pass", "6b2e"].join("-")
}

fn wrong_pass() -> String {
    ["wrong", "pass", "5d1f"].join("-")
}

/// "Keys already in plain files are not moved into the store: with a store, a new certificate is requested."
#[tokio::test]
async fn keys_already_in_plain_files_are_not_moved_into_the_store() {
    let tmp = tempfile::tempdir().unwrap();
    let secrets = tmp.path().join("keys.secrets");
    let pass = &right_pass();
    FileStore::create_with_params(
        &secrets,
        &SecretValue::from_string(pass.into()),
        KdfParams {
            m_kib: 8,
            t: 1,
            p: 1,
        },
    )
    .unwrap();
    let ca = FakeCa::default();

    // First: the same store directory, with no secret store, so the key is a plain file.
    let root = tmp.path().join("public");
    fs::create_dir_all(&root).unwrap();
    let plain = Site::new("localhost")
        .files(&root)
        .bind("127.0.0.1:0")
        .http_bind("127.0.0.1:0")
        .acme(
            Acme::new("me@example.test")
                .store(tmp.path().join("store"))
                .client(ca.clone())
                .check_every(Duration::from_secs(3600)),
        )
        .start()
        .await
        .unwrap();
    plain.shutdown().await.unwrap();
    assert_eq!(ca.calls.load(Ordering::SeqCst), 1);
    let before = walk(&tmp.path().join("store"));
    assert!(before.iter().any(|f| f.ends_with("key.pem")), "{before:?}");

    // Then: the secret store over that directory asks the CA again, and the key goes into the store.
    let with_store = site(tmp.path(), &secrets, pass, ca.clone())
        .start()
        .await
        .unwrap();
    with_store.shutdown().await.unwrap();
    assert_eq!(
        ca.calls.load(Ordering::SeqCst),
        2,
        "a new certificate is requested; the plain key is not reused"
    );
    let store = FileStore::open(&secrets, &SecretValue::from_string(pass.into())).unwrap();
    assert!(
        store
            .list()
            .iter()
            .any(|n| n.starts_with("webservant/cert-key/")),
        "the new key is in the store"
    );
}
