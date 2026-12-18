# Mutation run on the store-backed code

Tool: cargo-mutants 27.1.0. Scope: `src/acme.rs`, functions matching `SecretBackend|Store|secret_name|with_secrets|SecretUnlock` (25 mutants). Base: `b644d23` (PR #35 head) plus the tests of this branch.

| run | test set | caught | unviable | missed |
|---|---|---|---|---|
| 1 | `--lib`, `tests/secret_store.rs` | 12 | 5 | 8 |
| 2 | adds the two new tests and `tests/acme_fake.rs` | 17 | 5 | 3 |
| 3 | only `load_account` mutants, with the third new test | 4 of 5 | 1 | 0 |

Run 2 survivors, by name, all in the file-backed `Store::load_account` (`src/acme.rs:383`): the guard `e.kind() == std::io::ErrorKind::NotFound` replaced by `true`, by `false`, and `==` replaced by `!=`. A test for them was added after run 2 (`a_file_backed_account_is_none_when_missing_and_an_error_when_unreadable`); re-run with `--re load_account` (run 3): 5 mutants, 4 caught, 1 unviable, 0 missed. The 3 survivors are caught.

Run 1 survivors now caught by run 2: `SecretUnlock` Debug (new test asserts the text), `Store::load_account` and `save_account` with the secret store (new test), `ensure_private` and `account_file` (caught by `tests/acme_fake.rs`).

Not mutated: anything outside `src/acme.rs`; `src/settings.rs` and `src/main.rs` flag handling; `--secret-store-os`.

Run 4 (the open-at-start code, `Store::check_secrets` and its call in `src/lib.rs`; pattern `check_secrets|run|serve`, test set `--lib`, `tests/secret_store.rs`, `tests/acme_fake.rs`): 8 mutants, 3 caught, 2 unviable, 3 missed. None of the misses is `check_secrets`. The survivors, by name: `Site::server` replaced with `Ok(Default::default())` (`src/lib.rs:267`), `Site::serve` replaced with `Ok(())` (`src/lib.rs:512`), and `!=` replaced with `==` in `InstantAcme::run` (`src/acme.rs:697`). The broad pattern pulled these in; the test set did not include the tests that serve a site. They are not covered by this run and are not claimed as caught.

How the runs were made: every run (1 to 4) used `cargo mutants --jobs 1`, and `CARGO_TARGET_DIR` was unset, so each run built in its worktree's own `target/` (cargo-mutants copies the tree per mutant). No run used more than one job on a shared target directory, so no result here depends on that.

Run 5 (the three run-4 survivors again, with the whole suite instead of three test files; `--jobs 1`, `CARGO_TARGET_DIR` unset; pattern `Site::server|Site::serve |InstantAcme::run`): 4 mutants, 2 caught, 1 unviable, 1 missed. `Site::server` replaced with `Ok(Default::default())` and `!=` replaced with `==` in `InstantAcme::run` were caught by tests outside run 4's test set. `Site::serve` replaced with `Ok(())` (`src/lib.rs:512`) was still missed, because no test reached `serve`, which waits for Ctrl-C. Test added after run 5: `serve_with_nothing_to_serve_is_an_error_not_a_wait` (`tests/files.rs`), which fails under that mutant by design (the empty site returns `NothingToServe` at once); it passes on the real code. Run 6 (`--re 'Site::serve '`, same settings, with the new test): 1 mutant, 1 caught, 0 missed. So all three run-4 survivors are now caught.
