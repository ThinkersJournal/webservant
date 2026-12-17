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
