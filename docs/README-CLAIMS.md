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
| 77, 78 | no handlers; no TLS-ALPN-01, DNS-01 or wildcard | compile-time absence checks for both halves; no run-time test of either (there is no handler and no other challenge to run) | absence claims. Read from the source at this head: the only challenge responder is `HttpResponder` (HTTP-01), `Site` has no handler or route method (the README says so and round 5a hit exactly that), and `ChallengeKind` has the one variant `Http01`: `http_01_is_the_only_challenge_kind` (`src/acme.rs`) is an exhaustive `match` on it that stops compiling if a variant is added. That is a compile guard, a named hand check and not a kill; the handler half is `NoHandlerApi` in `src/lib.rs` (a `cfg(doctest)` item): six `compile_fail,E0599` doc blocks for `route`, `handler`, `middleware`, `layer`, `fallback` and `service` (names a reader guessed in trial run 5a), and a control block that compiles. Red, for each of the six names, with a method of that name added to `Site` in a throwaway copy (six separate runs, hand-applied, not cargo-mutants): exactly that name's block fails (`5 passed; 1 failed` each time; the failing block's line is that name's, read against the source order) and the other five and the control stay green. The six names are a sample of what a reader might guess, not every possible name. |
| 81 | no compression | tested, red-first (the break adds a `content-encoding: gzip` header; the body is not really compressed, so this shows the test catches an encoding header, not real compression) | `files::a_file_is_sent_as_it_is_whatever_the_client_accepts` |
| 82 | no directory listings | tested, red-first | `files::a_directory_with_no_index_is_not_listed` |

## Proxy timeouts, measured on the published 0.7.0 (README "connect 5 s, response head 60 s, quiet body 60 s")

Measured on the installed binary `webservant 0.7.0` (crates.io, `cargo install webservant --version =0.7.0 --locked`) with free ports and a Python upstream, on 2026-12-26 (17:5xZ). Not a test in the crate; a run against the installed program, so it says what 0.7.0 did and nothing about a later version. After each case `GET /` returned 200 and no webservant process was left.

| Case | Command (CLI) | Printed | Time |
|------|---------------|---------|------|
| quiet body: upstream sends the head and 5 of 100 body bytes, then goes quiet | `webservant serve --files ./public --proxy /slow=http://127.0.0.1:<port> --proxy /dead=http://10.255.255.1:81 --bind 127.0.0.1:<port>`, client `GET /slow/x` (timeout 170 s) | 200 head, then `IncompleteRead(5 bytes read, 95 more expected)` | 60.0 s |
| connect timeout: upstream `10.255.255.1:81`, unroutable on this machine | same run, `GET /dead/x` | `504 gateway timeout` | 5.0 s |
| response head on a per-route setting: `response_timeout_secs = 3` on `/short`, none on `/dflt`, both to an upstream that accepts and never answers | `webservant serve --config head.toml` (proxy entries in the file), `GET /short/x` then `GET /dflt/x` (timeout 150 s) | `/short/x`: `504 gateway timeout`; `/dflt/x` (control): `504 gateway timeout` | 3.0 s; 60.0 s |

The README's three default timeouts and the per-route setting for the response head match. A connect to an unroutable address can be refused at once on another network; this one waited the full 5 s.

### The remaining per-route cases, same installed 0.7.0 (2026-12-26, about 18:1xZ)

Each custom route has a control: the default route, same upstream, same run. Times are the client's wall clock. After each run `GET /` returned 200 and no process was left.

| Case | Via | Custom route | Control (default route, same upstream) |
|------|-----|--------------|-----------------------------------------|
| connect timeout, upstream `10.255.255.1:81` | config file, `connect_timeout_secs = 1` | `504 gateway timeout` at 1.0 s | `504 gateway timeout` at 5.0 s |
| quiet body, upstream sends the head and 5 of 100 bytes, then goes quiet | config file, `idle_timeout_secs = 3` | `IncompleteRead(5 bytes read, 95 more expected)` at 3.0 s | the same read error at 60.0 s |
| response head, upstream accepts and never answers | library: `Site::proxy_with(.., ProxyOptions { response_timeout: 3 s, .. })` | `504 gateway timeout` at 3.0 s | `504 gateway timeout` at 60.0 s |
| connect timeout | library `proxy_with`, `connect_timeout: 1 s` | `504 gateway timeout` at 1.0 s | `504 gateway timeout` at 5.0 s |
| quiet body | library `proxy_with`, `idle_timeout: 3 s` | `IncompleteRead(5 bytes read, 95 more expected)` at 3.0 s | the same read error at 60.0 s |

The library program is a scratch example against `webservant = "=0.7.0"` (lock read: 0.7.0), built `--locked`: `Site::new("localhost").files("./public").bind(..)` with six routes, three `proxy_with` and three `proxy`. Every per-route timeout setting now has a measured case, through the config file or the library, with a control.

### Two or three custom timeouts on one route, and values above 60 s, same installed 0.7.0 (2026-12-26, run 20:55Z to 20:58Z)

One server (`webservant serve --config two.toml`, 18 proxy entries, config-file keys), 18 client requests started together, times are the client's wall clock. Upstreams, on free ports: `never` (accepts, reads the request, never answers), `delay70` (answers in full after 70 s), `delay62` (sends the head after 62 s and 5 of 100 body bytes, then goes quiet), `quiet` (head and 5 of 100 body bytes at once, then goes quiet), and `10.255.255.1:81` (unroutable here). Each custom route has a default-route control on the same upstream in the same run. After the run `GET /` returned 200; no webservant process was left.

| Case | Settings on the route | Custom route | Control (default route) |
|------|-----------------------|--------------|-------------------------|
| `never` | `connect 1`, `response 3` | `504` at 3.0 s | `504` at 60.0 s |
| `never` | `response 3`, `idle 90` | `504` at 3.0 s | `504` at 60.0 s |
| `quiet` | `response 90`, `idle 2` | 200 head at 0.0 s, then `IncompleteRead(5 bytes read, 95 more expected)` at 2.0 s | same read error at 60.0 s |
| unroutable | `connect 1`, `response 90`, `idle 90` | `504` at 1.0 s | `504` at 5.0 s |
| `never` | `response 90` | `504` at 90.0 s | `504` at 60.0 s |
| `delay70` | `response 90` | `200` head at 70.0 s, body 100 of 100 bytes | `504` at 60.0 s |
| `quiet` | `idle 90` | 200 head, then the same read error at 90.0 s | same read error at 60.0 s |
| `quiet` | `response 90`, `idle 75` | 200 head, then the same read error at 75.0 s | same read error at 60.0 s |
| `delay62` | `response 65`, `idle 75` | 200 head at 62.0 s, then the same read error at 137.0 s (62 + 75) | `504` at 60.0 s |
| unroutable | `connect 70` | `504` at **21.0 s** | `504` at 5.0 s |

Every value above 60 s that the server could act on was followed: `response_timeout_secs` 90 and 65, `idle_timeout_secs` 90 and 75, each at its own time, and an answer that took 70 s got through where the default route gave up at 60 s. When two settings share a route each governs its own wait (a `response 3` ends a hung head at 3 s whatever the `idle` or `connect` beside it; an `idle 2` ends a quiet body at 2 s whatever the `response` beside it; `response 65` plus `idle 75` gave 62 s to the head and 75 s of quiet after it). **`connect_timeout_secs = 70` did not wait 70 s:** the connect to the unroutable address failed at 21.0 s, with the setting at 70 s. What ended it at 21 s was not measured (the connect to an unroutable address may be failing at an operating-system limit on this machine; that is a guess, not a finding). A `connect` value above 60 s was therefore not shown to be honoured, and a setting of 70 s did not give a 70 s wait here. Not run: a `connect` value above 60 s that the connect could actually wait for (no upstream here makes a TCP accept slow), the three-setting combinations other than the one in the table, and any value above 90 s.

