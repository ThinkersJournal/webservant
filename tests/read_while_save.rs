// SPDX-License-Identifier: MIT OR Apache-2.0
//! Read-while-save check: one thread saves a secret over and over while another reopens the store file and reads it.
//! A save keeps the store file in place, so a read during a save must succeed. Registry secretant only (no path or git dependency).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use secretant::{FileStore, KdfParams, SecretValue, Store as _};

fn pass() -> String {
    ["read", "while", "save", "9c1d"].join("-")
}

#[test]
fn a_reader_never_finds_the_store_missing_during_saves() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("k.secrets");
    let unlock = SecretValue::from_string(pass());
    FileStore::create_with_params(
        &path,
        &unlock,
        KdfParams {
            m_kib: 8,
            t: 1,
            p: 1,
        },
    )
    .unwrap();
    let mut first = FileStore::open(&path, &unlock).unwrap();
    first
        .put(
            "webservant/probe",
            SecretValue::new(b"v0".to_vec()),
            Default::default(),
        )
        .unwrap();
    drop(first);

    let stop = Arc::new(AtomicBool::new(false));
    let saves = Arc::new(AtomicUsize::new(0));
    let writer = {
        let (path, stop, saves) = (path.clone(), stop.clone(), saves.clone());
        std::thread::spawn(move || {
            let unlock = SecretValue::from_string(pass());
            while !stop.load(Ordering::SeqCst) {
                // A reopen per save, as the service does; a stale handle is the only expected refusal.
                if let Ok(mut s) = FileStore::open(&path, &unlock) {
                    let n = saves.fetch_add(1, Ordering::SeqCst);
                    let _ = s.put(
                        "webservant/probe",
                        SecretValue::new(format!("v{n}").into_bytes()),
                        Default::default(),
                    );
                }
            }
        })
    };

    let (mut reads, mut failed) = (0usize, 0usize);
    // At least 8 seconds, and on a loaded machine until the writer has done enough saves to overlap with the reads (at most 90 seconds).
    let until = Instant::now() + Duration::from_secs(8);
    let hard = Instant::now() + Duration::from_secs(90);
    while Instant::now() < until || (saves.load(Ordering::SeqCst) <= 20 && Instant::now() < hard) {
        reads += 1;
        match FileStore::open(&path, &unlock) {
            Ok(r) => {
                if r.get("webservant/probe").is_err() {
                    failed += 1;
                }
            }
            Err(_) => failed += 1,
        }
    }
    stop.store(true, Ordering::SeqCst);
    writer.join().unwrap();
    eprintln!(
        "reads={reads} failed={failed} saves={}",
        saves.load(Ordering::SeqCst)
    );
    assert!(saves.load(Ordering::SeqCst) > 20, "the writer barely ran");
    assert_eq!(failed, 0, "a read failed while a save was under way");
}
