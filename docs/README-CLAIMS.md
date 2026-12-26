# README claims: the rows that were not fully tested

Read at the audit head `0d3d723` (84 claims: 45 tested, 18 weak, 11 untested, 10 not runnable here). This file lists only the rows that were not
"tested" then, with where each stands at the head of this branch. "Red-first" means a break applied by hand (not cargo-mutants) in a throwaway copy
made the test fail by name; "red-first not shown" means the test passes but no such break has been run.

| # | Claim | Now | Test or reason |
|---|-------|-----|----------------|
| 3 | the three-line `serve().await` program | tested; red-first below | `the_three_call_serve_program_serves_files_until_it_is_stopped` (`tests/readme_claims.rs`) spawns `Site::new(..).files(..).bind(..).serve()` (a bind added so it does not take port 8080), checks it has not returned, and GETs `/` (200, the file). Red with the index name in `Files` changed to `index.htmx` (hand-applied in a throwaway copy, not cargo-mutants). The default bind itself is `the_default_address_is_this_machine_only_on_port_8080`. |
| 4, 5 | serves on `127.0.0.1:8080`, this machine only | tested, red-first | `readme_claims::the_default_address_is_this_machine_only_on_port_8080` |
| 9 | the Rust version prints nothing; the command prints one line | WEAK | `signal.rs` asserts only that the first line starts with `serving http://`. |
| 13 | `Content-Type` | tested, red-first | `files::content_types_follow_the_extension_and_text_says_utf_8` (html, css, json, png, unknown) |
| 19 | `400` for the refused path spellings | WEAK | the test accepts 400 or 404 for each target. |
| 25 | TLS 1.2 and 1.3 | tested, red-first (TLS off, not a version restriction: versions are HTTPAnt's) | `tls::both_tls_1_2_and_1_3_are_accepted` |
| 28 | the challenge answered on port 80 | NOT RUNNABLE here | Pebble validates on port 5002; port 80 needs a privileged bind (see `CANNOT-RUN-ON-GITHUB.md`). |
| 29 | HTTPS on port 443 by default | tested where port 443 can be bound | `automatic_certificates_serve_https_on_port_443_by_default` (`tests/acme_fake.rs`), with a control (a bind set: not 443). Where 443 cannot be bound (a normal user on Linux) it prints that and proves nothing. It bound 443 on the Windows machine of this run. Red with the default changed to `0.0.0.0:444` (hand-applied, not cargo-mutants). |
| 30 | port 80 redirects to HTTPS | tested, red-first | `readme_claims::the_plain_port_redirects_to_https` |
| 37, 39, 68, 69, 70 | start errors, key privacy, secret-store details | WEAK | parts are asserted, the rest is not (see the audit rows). |
| 38 | certificates kept in the user data directory by default | tested | `default_store` now passes the three variables to `default_store_in` as arguments, and two tests in `src/lib.rs` give it made-up values: `LOCALAPPDATA` on Windows, `XDG_DATA_HOME` then `HOME` on Unix, each ignoring the other platform's variables, and none set gives no store. Red with the Windows lookup reading `HOME` (hand-applied, not cargo-mutants, re-run at `70c08a5`); a cargo-mutants run over these two functions is 4 of 4 caught (see `docs/MUTATION.md`). That a store is written there is the older path-shape test plus the ACME tests with a fixed store. |
| 40, 41, 58 | `--acme-store`, repeatable `--proxy`, relative paths in the file | tested | `main::flags_become_settings`, `config_file::a_relative_path_in_the_file_is_relative_to_where_the_program_runs`; red-first not shown |
| 45 | bodies stream both ways | tested, red-first | `proxy::a_request_body_reaches_the_upstream_before_it_has_all_arrived` |
| 47 | `504` on a timeout | tested, red-first | `proxy::a_connect_timeout_makes_a_504_and_not_a_hang` (on a machine that refuses `192.0.2.1` at once it prints a note and returns) |
| 49 | only the common methods are forwarded | tested, red-first | `proxy::options_and_head_are_forwarded_with_their_own_method`, `proxy::a_method_outside_the_common_seven_is_refused_and_never_reaches_the_upstream` |
| 52 | the body limit applies to the whole site | tested, red-first | `readme_claims::the_body_limit_applies_to_a_site_with_no_proxy` |
| 63 | one environment variable | fixed in the README and tested, red-first | `readme_claims::the_readme_names_every_environment_variable_the_source_reads` |
| 71 | keys already in plain files are not moved | tested, red-first | `secret_store::keys_already_in_plain_files_are_not_moved_into_the_store` |
| 77, 78 | no handlers; no TLS-ALPN-01, DNS-01 or wildcard | partly: compile guard for the challenge half, handler half UNTESTED | absence claims. Read from the source at this head: the only challenge responder is `HttpResponder` (HTTP-01), `Site` has no handler or route method (the README says so and round 5a hit exactly that), and `ChallengeKind` has the one variant `Http01`: `http_01_is_the_only_challenge_kind` (`src/acme.rs`) is an exhaustive `match` on it that stops compiling if a variant is added. That is a compile guard, a named hand check and not a kill; the handler half has no test, since it would assert that a method does not exist. |
| 81 | no compression | tested, red-first (the break adds a `content-encoding: gzip` header; the body is not really compressed, so this shows the test catches an encoding header, not real compression) | `files::a_file_is_sent_as_it_is_whatever_the_client_accepts` |
| 82 | no directory listings | tested, red-first | `files::a_directory_with_no_index_is_not_listed` |
