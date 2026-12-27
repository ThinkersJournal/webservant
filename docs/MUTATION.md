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

## The rest of the crate, one file per run (2026-12-18 and 2026-12-19)

Tool: cargo-mutants 27.1.0. Base: `f1b2593` (main at 0.6.2) with this branch's earlier commits. Each run: `cargo mutants --file <file> --jobs 1 --timeout 300`, the whole suite as the test set (`cargo test`), its own output directory. `CARGO_TARGET_DIR` was unset for all six runs, so each built in cargo-mutants' own copy of this worktree. The first five ran back to back; `lib.rs` ran after them. These counts are the state BEFORE the tests added in this branch; they have not been re-run.

| file | mutants | caught | unviable | missed | timeout |
|---|---|---|---|---|---|
| `src/files.rs` | 75 | 52 | 7 | 16 | 0 |
| `src/proxy.rs` | 65 | 53 | 3 | 7 | 2 |
| `src/settings.rs` | 10 | 3 | 2 | 5 | 0 |
| `src/main.rs` | 48 | 34 | 1 | 12 | 1 |
| `src/error.rs` | 2 | 1 | 1 | 0 | 0 |
| `src/lib.rs` | 60 | 23 | 30 | 7 | 0 |

Missed, by name, and what this branch does about each (a test, or an argued equivalent). "Added a test" means the test is written and the whole suite passes with it (110 tests, 16 suites); it does NOT mean a re-run shows the mutant caught: no mutation run was repeated.

`files.rs`: `component_ok` `||` to `&&` (test: `.` and `..` refused with dotfiles on); `etag` to `String::new()` and to `"xyzzy"` (test: weak tag with the length); `truncate_secs` `+` to `-` (test); `plain` to `Default::default()` (test); `parse_range`: `!=` to `==` on `If-Range`, the guards `b.is_empty()` and `a.is_empty() && n > 0` to `true`, `&&` to `||` and `>` to `>=` in the suffix arm, and the five `-` replacements at lines 335, 342 and 349 (tests: ranges cut to the file, ranges that are not plain, `If-Range`). `serve_file` `>` to `>=` at line 291 (`start > 0` before a seek): **equivalent**, a seek to offset 0 of a freshly opened file changes nothing; not tested.

`proxy.rs`: `redact` to `String::new()` and to `"xyzzy"`, `wants_upgrade` `||` to `&&`, `has_dot_segment` `==` to `!=` at columns 72 and 85, and `decode` `<` to `<=` (tests added). `has_dot_segment` `&&` to `||` at column 39: **equivalent**, a segment with no backslash splits into itself, which the two checks before it already refuse. The two timeouts, `decode` `+=` to `*=` at lines 281 and 284, are an endless loop (the index stays 0); a timeout is not a catch and is recorded as a timeout.

`settings.rs`: the arm `(Some(c), Some(k))` deleted, and the guard `!v.is_empty()` to `true`, to `false` and with `!` deleted (tests: a certificate with its key; a secret store with an unset, an empty and a set passphrase, and with the OS wrap). The arm `(None, None)` deleted: **equivalent**, the table is only looked at when it differs from the default, so both being unset cannot reach it.

`main.rs`: `suggestion::distance` `+` to `*` (two); `settings_from_file` `+` to `*` and `!=` to `==` in the column count; `settings_from_args_with` `||` to `&&` at the five flag checks (lines 180 to 184) and the arm `(Some(c), Some(k))`; `main` `||` to `&&` twice (lines 271). Tests added for each (the usage and exit codes are in `tests/cli.rs`). The timeout, `main` `==` to `!=` at line 276 (`check` becomes true for `serve`), is not tested: it starts a server that does not stop.

`error.rs`: no miss; the one unviable is `From<httpant::Error>` returning `Default::default()`.

`lib.rs`: `Debug` for `Acme`, `TlsSink` and `RunningSite` to `Ok(Default::default())`, `Site::name` to `""` and to `"xyzzy"`, `default_store` to `None` and to `Some(Default::default())` (tests added). 30 more did not compile (unviable).

## Second run, with the tests added by #38 (started 2026-12-19; in progress)

Base: main at `4e06e29`. Same method as above (one file per run, `--jobs 1`, `--timeout 300`, the whole suite, `CARGO_TARGET_DIR` unset). A first attempt on `files.rs` never tested a mutant: its unmutated baseline failed, because `tests/read_while_save.rs` demanded more than 20 saves in 8 seconds and the machine was loaded (1741 reads, 0 failed, 12 saves). That is a flaw in the test, not in webservant; the test now keeps reading until the writer has done more than 20 saves (at most 90 seconds).

`src/proxy.rs`: 65 mutants, 59 caught, 3 unviable, 2 timeouts, 1 missed (was 7 missed, 2 timeouts). Still not caught, by name: the two timeouts, `decode` `+=` to `*=` (lines 281 and 284), an endless loop. Missed: `Proxy::handle` `&&` to `||` at `src/proxy.rs:187:52` (the `parts.method != GET && parts.method != HEAD` test for a request body). **That one was caught in the first run and missed in this one**, with no change to `src/proxy.rs` between them, so its catch depends on something that is not stable (timing or test order); it is not explained here. Run 2026-12-20 on the same base:

`src/settings.rs`: 10 mutants, 7 caught, 2 unviable, 1 missed (was 5 missed). Missed: `src/settings.rs:159:17`, delete the arm `(None, None)` in `Site::from_settings`: argued equivalent, as above (the table is only looked at when it differs from the default, so both being unset cannot reach it).

`src/main.rs`: 48 mutants, 45 caught, 1 unviable, 1 missed, 1 timeout (was 12 missed, 1 timeout). Missed: `src/main.rs:52:37`, `suggestion::distance` `+` to `*` on the step that skips an option character (it then costs nothing, so `--renew` would suggest `--renew-check-every`). A test was added after this run (`--renew` has no suggestion; `--acme-d` suggests `--acme`); checked against a copy of the function, not by a repeat mutation run. Timeout: `src/main.rs:276:50`, `==` to `!=` in `main`, which starts a server that does not stop. The unmutated baseline took 68 s to build and 38 s to test and never hung; the limit was 300 s. The mutant timed out at that limit, so it is detected by timeout, not by an assertion.

`src/lib.rs`: 60 mutants, 29 caught, 30 unviable, 1 missed (was 7 missed). Missed: `src/lib.rs:563:13`, delete the arm `(Ok(mut close), Ok(mut shutdown))` in `shutdown_signal` (Windows only). Without it the code falls to the `_` arm and waits for Ctrl-C alone, so a console-close or system-shutdown event would not stop the server. No test in this suite can observe that: it needs a real console-close event delivered to the test process. Recorded as missed, not tested.

`src/files.rs` (redo, with the `read_while_save` fix): 75 mutants, 66 caught, 7 unviable, 2 missed, 0 timeouts (was 16 missed). Missed:
- `src/files.rs:291:18`, `>` to `>=` in `serve_file`: argued equivalent. It only changes whether a seek to offset 0 of a freshly opened file happens, and that seek gives the same bytes.
- `src/files.rs:166:24`, `||` to `&&` in `Files::component_ok`: argued equivalent, and applied by hand (not cargo-mutants): with the change, `cargo test --lib files::` still passes (9 passed, 0 failed), so no existing test tells the two apart. The reason: a `.` or `..` part passes that first check, but the same function then refuses it at `part.ends_with('.')`, so the result of `component_ok` is the same for every input. The unit test refuses `.`, `..`, a NUL, a backslash, `a:b` and `file.txt::$DATA`, with dotfiles on and off, and `tests/files.rs` sends `%2e%2e`, `%2E%2E`, `%2e%2e%2f` and `%2e%2e%5c` end to end and expects a refusal.

`main.rs:52:37` (`suggestion::distance` `+` to `*`): tests written (`--renew` has no suggestion, `--acme-d` suggests `--acme`); checked against a copy of the function by hand, not by cargo-mutants. The rerun then ran through the build slot at `fbca822` (`cargo mutants --file src/main.rs --re suggestion::distance --jobs 1 --timeout 300`; baseline 68 s build and 44 s test): 13 mutants matched, 13 caught, 0 missed, 0 timeouts. `src/main.rs:52:37: replace + with * in suggestion::distance` is among the caught, so that kill is confirmed by cargo-mutants.

`src/proxy.rs:187:52` (`&&` to `||` in `Proxy::handle`, the `GET`/`HEAD` test for a request body), disposition: applied by hand, not cargo-mutants. With `||` a GET or HEAD that carries a body forwards that body. The new test `a_body_sent_with_a_get_is_not_forwarded` fails under it (the body reaches the upstream). The same test also **failed on the unmutated code**: a GET or HEAD with `Content-Length` had that header forwarded without its body, so the upstream waited for bytes that never came (the request stalled for 60 s). The fix is in this branch: GET and HEAD no longer forward `Content-Length` or `Transfer-Encoding`. After it the proxy suite passes (19 passed, 0 failed). Why it was caught once and missed once earlier: not established, and not needed now that the test fails under the mutant by a stated mechanism.

A hand-applied check on the other side: dropping `Content-Length` and `Transfer-Encoding` for every method (the known-bad for the fix) did **not** fail `forwards_path_with_prefix_removed_query_method_and_body`: the HTTP client puts its own framing on a POST body, so the upstream still saw `content-length: 100000`. The POST assertion therefore guards the behaviour but does not tell this change apart; recorded as a survivor of that hand-applied change, not as a kill.

The two `src/proxy.rs` timeouts, `decode` `+=` to `*=` (lines 281 and 284): an endless loop (the index stays 0). Unmutated baseline 53 s build and 37 s test; limit 300 s. Recorded as timeouts, **kill unconfirmed**, not counted as caught.

## Run of 2026-12-21: the two `decode` timeouts at 900 s, and all of `src/acme.rs`

Base: main at `4e06e29` (lane worktree), `cargo mutants --jobs 1`, `CARGO_TARGET_DIR` unset, each run through the build slot.

`src/proxy.rs` `decode` (`--re 'proxy.rs:(281|284):' --timeout 900`; baseline 76 s build and 46 s test): 4 mutants, 2 caught (`+=` to `-=` at lines 281 and 284), 2 timeouts (`+=` to `*=` at lines 281 and 284). Same two as at 300 s: an endless loop (the index stays 0), so no assertion can catch them; recorded as timeouts, not as caught.

`src/acme.rs` (whole file, `--timeout 300`; baseline 75 s build and 33 s test): 111 mutants, 55 caught, 41 unviable, **15 missed**, 0 timeouts. The earlier record covered 25 of these (the secret-store functions). Missed, by name (no test existed for them at this run; tests were added afterwards, see the run of 2026-12-23 below):
- `src/acme.rs:57:9: replace <impl fmt::Debug for Issued>::fmt -> fmt::Result with Ok(Default::default())`
- `src/acme.rs:81:9: replace <impl fmt::Debug for Challenges>::fmt -> fmt::Result with Ok(Default::default())`
- `src/acme.rs:92:9: replace Challenges::put_http with ()`
- `src/acme.rs:96:9: replace Challenges::clear_http with ()`
- `src/acme.rs:192:27: replace >= with < in CertInfo::not_after_time`
- `src/acme.rs:193:24: replace + with - in CertInfo::not_after_time`
- `src/acme.rs:452:5: replace restrict_dir -> Result<(), AcmeError> with Ok(())`
- `src/acme.rs:487:17: replace && with || in restrict_dir`
- `src/acme.rs:697:19: replace != with == in InstantAcme::run`
- `src/acme.rs:867:27: replace match guard info.not_after > now_secs() with true in Core::first`
- `src/acme.rs:867:42: replace > with >= in Core::first`
- `src/acme.rs:912:9: replace Core::keep_renewed with ()`
- `src/acme.rs:919:16: delete ! in Core::keep_renewed`
- `src/acme.rs:926:43: replace == with != in Core::keep_renewed`
- `src/acme.rs:929:31: replace * with / in Core::keep_renewed`

Tests added on this branch for README statements that no test covered: `the_default_waits_are_the_ones_the_readme_states` (connect 5 s, response head 60 s, quiet body 60 s) and `the_default_body_limit_is_two_mib_as_the_readme_says` (exactly 2 MiB accepted, 2 MiB and one byte refused with `413`). Known-bad, applied by hand in a throwaway copy: the connect timeout changed to 6 s fails the first (`left: 6s right: 5s`); a site limited to 1 MiB fails the second (`exactly 2 MiB is accepted`, got `413`). The test helper's own cap on the request body it reads went from 1 MiB to 4 MiB so that it does not answer for the site.

## Run of 2026-12-23: `src/acme.rs` again, after tests for its misses

Base: branch `lane/webservant-2026-12-21` at `43fedff` (main `0692320` plus the tests below, before the small helpers). `cargo mutants --jobs 1 --timeout 300 --file src/acme.rs`, `CARGO_TARGET_DIR` unset, through the build slot (mutation-run slot wait 13,211 s). `--list --file src/acme.rs` printed 111 mutants first (the same population as the run above). This run's mutants built in about 14 s and tested in 44 to 48 s.

Result: 111 mutants, **67 caught, 41 unviable, 3 missed, 0 timeouts** (was 55 caught, 15 missed). The 12 now caught: the two `Debug` impls (57, 81), `put_http` and `clear_http` (92, 96), both mutants in `CertInfo::not_after_time` (192, 193), `InstantAcme::run` (697), the `first` match guard (867:27), and the four in `keep_renewed` (912, 919, 926, 929).

Tests added for them, all in `src/acme.rs`: `small_tests` (Debug text and no key in it; a challenge is answered until cleared; the end of validity read as a time, including 0 and a negative value) and `core_tests`, which run `Core` against a certificate authority written for the test that can be told to fail, on tokio's paused clock: a stored certificate with time left is used without asking the authority; one due but not expired survives a failed renewal; an expired one is an error when renewal fails; failed renewals retry after 60, 120, 240 and 480 s; the wait stops doubling at an hour; the loop leaves a certificate alone until it is due and renews one that is. `lib acme::` after adding them: 17 passed, 0 failed.

`src/acme.rs:697:19` (`!=` to `==` in `InstantAcme::run`) is caught by `tests/acme_pebble.rs`, which needs Docker. It ran here (Docker Desktop up; `pebble_issues_for_http01` passed in 10.8 s with no SKIPPED line). Why the earlier run did not catch it is not established.

The three still missed at `43fedff`:
- `src/acme.rs:452:5` (`restrict_dir` to `Ok(())`): this is the `#[cfg(unix)]` function. It is not compiled on this Windows machine, so no mutation run here can test it. `on_unix_the_store_directory_is_mode_0700` in `tests/acme_fake.rs` asserts mode 0700 and runs on the Linux CI job (`cargo test`, not a mutation run). Measured on Linux in the run of 2026-12-24 below: caught.
- `src/acme.rs:487:17` (`&&` to `||` in the Windows `restrict_dir`, the check that `whoami` printed a SID): caught by the targeted rerun below, not by the full run above.
- `src/acme.rs:867:42` (`>` to `>=` in `Core::first`, certificate not expired): caught by the targeted rerun below, not by the full run above.

For the last two, the check was moved into two functions that tests can call: `sid_from_whoami` and `CertInfo::valid_at`, with `only_a_sid_is_read_from_the_whoami_output` (digits and dashes alone, and `S-1-5-x`, are refused) and `a_certificate_is_valid_until_its_end_second` (not valid at the end second). Both pass (5 of 5 in `small_tests`). Targeted rerun at `926c60c` (main `0692320` plus the tests and helpers; the same tests and helpers are on main since 0.7.3): `cargo mutants --jobs 1 --timeout 300 --file src/acme.rs --re 'valid_at|sid_from_whoami|Core::first|restrict_dir'`, 24 mutants listed first. Unmutated baseline 88 s build and 54 s test. Result: **22 caught, 1 unviable, 1 missed, 0 timeouts**. The two mutants above are among the caught (by function, of the 24 listed: `valid_at` 5, all caught; `sid_from_whoami` 8, all caught; `Core::first` 5, 4 caught and 1 unviable, `865:13` `&&` to `||`; `restrict_dir` 6, the Windows one's 5 caught and the unix one missed). The one missed is `src/acme.rs:457:5`, `restrict_dir` to `Ok(())`: the `#[cfg(unix)]` function, which this Windows run cannot compile; it is measured on Linux below.

A first attempt at this rerun tested no mutants: its unmutated baseline failed on `pebble_issues_for_http01` ("handshake with the Pebble root"). A whole-suite run of mine was using the same Pebble container name and ports at that moment; that is the likely cause, not confirmed. The test passed when run alone and in the rerun above.

## Run of 2026-12-24: the unix `restrict_dir` on Linux

Source: a copy of main at `fce5be6` (0.7.3). Environment: the `rust:latest` Docker image (rustc 1.100.0) on this machine, `cargo install cargo-mutants --locked` inside it (cargo-mutants 27.1.0), `CARGO_TARGET_DIR` inside the container, run through the build slot. Command: `cargo mutants --jobs 1 --timeout 600 --file src/acme.rs --re restrict_dir -- --test acme_fake`, so only the `acme_fake` test binary is the check, not the whole suite. Unmutated baseline: 82 s build and 29 s test, passed. 6 mutants listed, tested, 1 caught, 5 missed.

Caught: `src/acme.rs:457:5` (`restrict_dir` to `Ok(())`, the `#[cfg(unix)]` function). The test that fails under it is `on_unix_the_store_directory_is_mode_0700`; that is inferred from what it asserts, not read from the run's output, which names only the mutant.

Missed: the five mutants in the Windows `restrict_dir` (`484:5`, `509:8`, `531:29`, `531:60`, `531:63`). That function is `#[cfg(windows)]` and is not compiled on Linux, so no test can reach it there. Those five are caught in the Windows run of 2026-12-23 above (22 of 24, the lone miss being the unix function). Between the two platforms every `restrict_dir` mutant is caught on the platform that compiles it. These results depend on the platform (`cfg`): the Windows `restrict_dir` mutants were caught on Windows only, at `926c60c`; the unix one was caught on Linux only, at `fce5be6`. Neither was caught on both. `487` and `867:42` were caught in the Windows run at `926c60c`.

## Run of 2026-12-24: `Core::first` and `CertInfo::valid_at` on Linux

Linux container (`rust:latest`, rustc 1.100.0, cargo-mutants 27.1.0), tree `0d3d723`: `cargo mutants --jobs 1 --timeout 300 --file src/acme.rs --re "Core::first|valid_at" -- --lib`. Unmutated baseline 114 s build and 58 s test (passed). **10 mutants: 9 caught, 1 unviable, 0 missed, 0 timeouts.** These functions are not `cfg`-gated, so this is the same code the Windows run measured at `926c60c` (caught there too); the `restrict_dir` mutants stay one platform each, as written above.

## `examples/hello.rs` has no mutation record, and cannot have one from cargo-mutants

Read at `fce5be6` with cargo-mutants 27.1.0 (`cargo mutants --list`): `--file examples/hello.rs` lists **0** mutants: nothing to mutate; the control, `--file src/files.rs`, lists **75**, so the filter works and `hello.rs` is simply not a source it mutates. `cargo mutants --list-files` names the files it considers: `src/lib.rs`, `src/main.rs`, `src/acme.rs`, `src/error.rs`, `src/files.rs`, `src/proxy.rs`, `src/settings.rs`. No example and no test file is on it. The reason is not read from cargo-mutants' documentation; it is what the tool prints here (it takes the library and binary targets, not examples).

What covers `examples/hello.rs` instead: CI runs it (it builds a site, fetches a file from it and stops, so a broken example fails the job), and `tests/card.rs` keeps the hub card's line range on the code the card means.

## `src/files.rs` at `b5ef75c` (run of 2026-12-25)

`cargo mutants --file src/files.rs --jobs 1 --timeout 300`, cargo-mutants 27.1.0, the whole suite as the test set, in a throwaway copy at `b5ef75c` with its own `CARGO_TARGET_DIR`, through the build slot (wait 2602 s). `--list --file src/files.rs` printed 75 mutants first. Unmutated baseline: 120 s build, 35 s test, passed. **75 mutants: 66 caught, 7 unviable, 2 missed, 0 timeouts** (66 + 7 + 2 + 0 = 75; the output files hold 66, 7, 2 and 0 lines).

Missed, the same two as the run at `4e06e29`, both still argued equivalent and **not proven**:
- `src/files.rs:291:18`, `>` to `>=` in `serve_file`: it only changes whether a seek to offset 0 of a freshly opened file happens, and that seek gives the same bytes.
- `src/files.rs:166:24`, `||` to `&&` in `Files::component_ok`: a `.` or `..` part passes the first check but the same function then refuses it at `part.ends_with('.')`, so the result is the same for every input (applied by hand earlier: the existing unit tests still pass).

The totals are the same as at `4e06e29` (75, 66, 7, 2); why the new tests did not move them is not established.

## `src/proxy.rs` at `4fbd858` (run of 2026-12-26)

`cargo mutants --file src/proxy.rs --jobs 1 --timeout 300`, cargo-mutants 27.1.0, the whole suite as the test set, in a throwaway copy at `4fbd858` with its own `CARGO_TARGET_DIR`, through the build slot (wait 70 s). `--list --file src/proxy.rs` printed 67 mutants first. Unmutated baseline: 124 s build, 51 s test, passed. **67 mutants: 62 caught, 3 unviable, 0 missed, 2 timeouts** (62 + 3 + 0 + 2 = 67; the output files hold 62, 3, 0 and 2 lines).

The two timeouts are not catches:
- `src/proxy.rs:285:15`, `+=` to `*=` in `decode` (`i += 3` after a decoded `%XX`).
- `src/proxy.rs:288:15`, `+=` to `*=` in `decode` (`i += 1` for any other byte).

Mechanism, read from the code and not measured separately: `i` starts at 0, and `0 * 3` and `0 * 1` are 0, so under either mutant the loop never moves past its first byte and `out.push` runs without end. The test run hangs and the 300 s timeout ends it; no assertion can fail, because the function never returns. They stay recorded as timeouts. Whether a test that bounds `decode` by time would be worth having is not decided.

Rerun of only these two (`--re 'replace \+= with \*= in decode'`, `--timeout 300`, same settings, a copy at `ff09819`, whose code is that of `4fbd858`; build-slot wait 331 s): `--list` printed exactly the two mutants first. Unmutated baseline 152 s build and 42 s test, passed. Both timed out again at 300 s, 7.1 times the baseline test time: 2 mutants, 2 timeouts. Classification: **detected by hang** for both: the baseline never hangs, and the mutant does, for the reason read from the code above. This is a detection by the harness's timeout and not by a failed assertion, so these two stay counted as timeouts, not as caught.

## `src/lib.rs` at `1170b4f` (run of 2026-12-26)

`cargo mutants --file src/lib.rs --jobs 1 --timeout 300`, cargo-mutants 27.1.0, the whole suite as the test set, in a throwaway copy at `1170b4f` with its own `CARGO_TARGET_DIR`, through the build slot (wait 475 s). `--list --file src/lib.rs` printed 60 mutants first. Unmutated baseline: 112 s build, 41 s test, passed. **60 mutants: 29 caught, 30 unviable, 1 missed, 0 timeouts** (29 + 30 + 1 + 0 = 60; the output files hold 29, 30, 1 and 0 lines). The earlier record for this file (`f1b2593`) was 60 mutants, 23 caught, 30 unviable, 7 missed.

Missed: `src/lib.rs:563:13`, delete match arm `(Ok(mut close), Ok(mut shutdown))` in `shutdown_signal` (the `#[cfg(windows)]` block). With the arm gone, the `_` arm waits for Ctrl-C alone. The two differ only when Windows sends a console-close or system-shutdown event, which no test here sends: a test would have to close the console of the process under test. Disposition: **reasoned equivalent for every test that can run here, not proven.** The Unix block of the same function is not compiled on this run, and has no mutation record.

## `src/acme.rs` at `8c2b6b4` (run of 2026-12-26)

`cargo mutants --file src/acme.rs --jobs 1 --timeout 300`, cargo-mutants 27.1.0, the whole suite as the test set, in a throwaway copy at `8c2b6b4` (code identical to the tested head `4fbd858` for `src/`; the commits after it change only `docs/MUTATION.md`) with its own `CARGO_TARGET_DIR`, through the build slot. `--list --file src/acme.rs` printed 116 mutants first. Unmutated baseline: 192 s build, 45 s test, passed. **116 mutants: 74 caught, 41 unviable, 1 missed, 0 timeouts** (74 + 41 + 1 + 0 = 116; the finished run's output files hold 74, 41, 1 and 0 lines). The earlier record in the run of 2026-12-21 was 111 mutants, 55 caught, 41 unviable, 15 missed.

Missed: `src/acme.rs:457:5`, replace `restrict_dir` with `Ok(())`. That line is the `#[cfg(unix)]` variant of `restrict_dir`; this run is on Windows, so the mutated body is not compiled and no test can fail. It is not a catch and not shown missed on Unix. `on_unix_the_store_directory_is_mode_0700` (`tests/acme_fake.rs:683`) is the test that would be expected to fail under it on Linux; that was **not run here** and is not claimed. The Windows variant (`restrict_dir` at line 483, with `sid_from_whoami`) was mutated and none of its mutants survived.

Two runs of this ticket were started by mistake and ran at once against the same output directory; the second was stopped before it finished. The figures above are from the first, which ran to its end (its output was moved to `mutants.out.old` by the second one's start, and its summary line is the one quoted).

## `src/main.rs` at `4557834` (run of 2026-12-26)

`cargo mutants --file src/main.rs --jobs 1 --timeout 300`, cargo-mutants 27.1.0, the whole suite as the test set, in a throwaway copy at `4557834` with its own `CARGO_TARGET_DIR`, through the build slot (wait 4206 s). `--list --file src/main.rs` printed 48 mutants first. Unmutated baseline: 128 s build, 40 s test, passed. **48 mutants: 46 caught, 1 unviable, 0 missed, 1 timeout** (46 + 1 + 0 + 1 = 48; the output files hold 46, 1, 0 and 1 lines). The earlier record (`fbca822`) was 48 mutants, 45 caught, 1 unviable, 1 missed, 1 timeout; the missed `suggestion::distance` mutant is now caught.

The timeout is not a catch: `src/main.rs:276:50`, `==` to `!=` in `main`, the same one as before. It starts a server that does not stop, so the run ends at the 300 s limit (baseline test time 40 s, so 7.5 times) and no assertion fails. Detected by timeout, counted as a timeout.

## `src/settings.rs` at `2c01c9a` (run of 2026-12-26)

`cargo mutants --file src/settings.rs --jobs 1 --timeout 300`, cargo-mutants 27.1.0, the whole suite as the test set, in a throwaway copy at `2c01c9a` with its own `CARGO_TARGET_DIR`, through the build slot (wait 1361 s). `--list --file src/settings.rs` printed 10 mutants first. Unmutated baseline: 141 s build, 56 s test, passed. **10 mutants: 7 caught, 2 unviable, 1 missed, 0 timeouts** (7 + 2 + 1 + 0 = 10; the output files hold 7, 2, 1 and 0 lines).

Missed: `src/settings.rs:159:17`, delete match arm `(None, None)` in `Site::from_settings`. That arm is reached only if the `tls` table differs from `TlsFiles::default()` while both `cert` and `key` are `None`. `TlsFiles` has exactly those two fields (`src/settings.rs:44-49`), so a table that is not the default has at least one of them set, and the arm cannot be reached. Disposition: **reasoned equivalent, not proven**. It would stop being equivalent if `TlsFiles` gained a field.

## `src/error.rs` at `221ff5f` (run of 2026-12-26)

`cargo mutants --file src/error.rs --jobs 1 --timeout 300`, cargo-mutants 27.1.0, the whole suite as the test set, in a throwaway copy at `221ff5f` with its own `CARGO_TARGET_DIR`, through the build slot (wait 1841 s). `--list --file src/error.rs` printed 2 mutants first. Unmutated baseline: 127 s build, 38 s test, passed. **2 mutants: 1 caught, 1 unviable, 0 missed, 0 timeouts** (1 + 1 + 0 + 0 = 2; the output files hold 1, 1, 0 and 0 lines).

With this, every file cargo-mutants mutates in this crate (`src/acme.rs`, `error.rs`, `files.rs`, `lib.rs`, `main.rs`, `proxy.rs`, `settings.rs`) has a record by name above. Code behind `#[cfg(unix)]` is not compiled on this machine and has no mutation result here.

## Tests added for the misses (2026-12-26)

- `src/acme.rs:457:5` (the `#[cfg(unix)]` `restrict_dir`): `on_unix_a_store_directory_that_already_exists_open_to_all_is_made_0700` (`tests/acme_fake.rs`) creates the store with mode 0777 before the site starts and expects 0700, so it does not depend on the process's umask. It compiles on Linux only and was **not run here**; the ubuntu job of CI is where it runs. It has not been shown red under the mutant.
- `src/settings.rs:159:17` (the `(None, None)` arm): `tls_files_has_only_a_cert_and_a_key` (`src/settings.rs`) destructures `TlsFiles` with both fields, so it stops compiling if a field is added. It passes (1 of 1 here). It is a named hand check on the reasoning above, not a mutation kill: the mutant still survives.
- `src/main.rs:276:50` (timeout): the unmutated baseline was run once (40 s test), so "never hangs" rests on that one sample and on the code. A second unmutated run (`cargo test --locked` at `411f2db`, through the build slot, build cached) passed in full: 17 result lines for 17 test binaries, none failed, exit 0, and the binaries' own times add up to about 35 s. Two samples now, both passing, against the 300 s limit.

## `default_store` (the README claim 38 code), two runs of 2026-12-26

`cargo mutants --file src/lib.rs --re default_store --jobs 1 --timeout 300`, cargo-mutants 27.1.0, the whole suite as the test set, throwaway copies, own `CARGO_TARGET_DIR`, through the build slot.

- **At `966ac8c`** (`--list` printed 6; baseline 99 s build, 36 s test, passed): **6 mutants: 4 caught, 0 unviable, 2 missed, 0 timeouts** (4 + 0 + 2 + 0 = 6). Missed: `src/lib.rs:600:9` and `601:9`, delete the `"LOCALAPPDATA"` and `"XDG_DATA_HOME"` match arms in the closure `default_store` passed to `default_store_in`. They stayed missed; they were not argued away. The code was changed instead: `default_store_in` takes the three values as arguments, and there is no closure or arm.
- **At `70c08a5`** (the changed code; `--list` printed 4): **4 mutants: 4 caught, 0 unviable, 0 missed, 0 timeouts** (4 + 0 + 0 + 0 = 4). They are `default_store` and `default_store_in` each replaced with `None` and with `Some(Default::default())`.

Red-first for the claim 38 tests at `70c08a5`, by hand in a throwaway copy (not cargo-mutants): with the Windows branch reading `home` instead of `local_app_data`, `the_store_is_under_localappdata_on_windows_and_ignores_the_unix_variables` fails by name and the other store test passes; unbroken, both pass.

## Run of 2026-12-27: the connect-timeout warning (row 13)

`cargo mutants --jobs 1 --timeout 300 --re 'connect_timeout_warning|proxy_warnings'`, cargo-mutants 27.1.0, the whole suite as the test set, in `webservant-wt-l` at `9035264` (the same `src/` and `tests/` as `117e7ae` on `main` `900112e`: `git diff 9035264 117e7ae -- src tests` is empty), through the build slot (mutation-slot wait 11,678 s, build-slot wait 931 s). `--list` printed 11 mutants first, and they are the 11 below. Unmutated baseline: 111 s build, 45 s test, passed. **11 mutants: 11 caught, 0 unviable, 0 missed, 0 timeouts** (11 + 0 + 0 + 0 = 11; `caught.txt` holds 11 lines and `missed.txt`, `unviable.txt` and `timeout.txt` hold 0).

- `src/lib.rs:238:9`, `Site::proxy_warnings` replaced with `vec![]`, `vec![String::new()]` and `vec!["xyzzy".into()]`: caught.
- `src/proxy.rs:299:5`, `connect_timeout_warning` replaced with `None`, `Some(String::new())` and `Some("xyzzy".into())`: caught.
- `src/proxy.rs:300:30`, `>` replaced with `==`, `<` and `>=` in `connect_timeout_warning`: caught (the `>=` one is the boundary: 21 s is silent, 22 s warns).
- `src/main.rs:223:17` and `224:17`, delete the field `prefix` and the field `upstream` from the `ProxyRoute` expression in `settings_from_args_with`: caught. Why these two matched the pattern is not explained here: they are not in the new functions. They stay in the count as listed.

The control: `--list` for the same pattern at the same head names the new functions, so the pattern reaches the warning code (nine of the eleven are in it). Which test caught each mutant was not read from the output. The red-first run of the tests (before the function was written, against a stub returning `None`) is in the branch history: the three warning tests failed and the two control tests passed.

### Follow-up to the run of 2026-12-27: the two `main.rs` mutants

`src/main.rs:223:17` and `224:17` (delete the field `prefix`, delete the field `upstream`, in the `ProxyRoute` expression in `settings_from_args_with`) were listed with the 9 mutants of the new functions and are in the 11. Read from the run's `mutants.out`: both are **caught, by `tests::flags_become_settings`** (the test panics at `src/main.rs:414`; `10 passed; 1 failed` in each log). Why they were listed: `cargo mutants --list --re zzzzqq` (a pattern that matches nothing in the source) at `3f78d7d` prints exactly these two lines and no others, so cargo-mutants 27.1.0 lists them for every `--re`, and the pattern was not what selected them. The cause inside cargo-mutants was not found. The count of 11 stands as the run printed it; nine of the eleven are in `Site::proxy_warnings` and `connect_timeout_warning`.
