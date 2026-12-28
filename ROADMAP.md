# WebServAnt roadmap

The repo's own work list (a HANDOFF is current state and is rewritten; work that must not be lost lives here). Build order set by CireSnave
2026-10-28 (verbatim): *"I'm thinking WebHostAnt's local serving should wait until WebServAnt is available. Similarly, WebServAnt should wait until
HTTPAnt is available."* HTTPAnt is published (`httpant` 0.9.4 now; 0.7.1 from 0.4.6, 0.5.22 before), so this is the next tool. Design: [docs/DESIGN.md](docs/DESIGN.md) (draft).
Status: `next` (do now, in this order), `later`, `blocked` (needs a decision), `done`.

**What WebServAnt is:** a web server program, and the library under it, that works with any Rust web library because it is built on HTTPAnt: static
files, a reverse proxy, and in-process ACME certificates. Release gate (EXPECTATIONS 6.24, easy is the product): a ten-line hello world, compiled and
run in CI, and a fresh-eyes trial of the published package that reaches a working `https://` site from the README alone.

| # | Row | Status | Notes |
|---|---|---|---|
| 0 | Design note, this roadmap, open decisions | **done** (written 2026-11-08; D1, D2, D5, D8 settled by the PM and built in rows 1 to 3) | `docs/DESIGN.md`. Current state is the other rows: everything here is built and on crates.io at 0.4.12 (published 2026-11-16, tag v0.4.12); what remains needs a person (a person following QUICKSTART Part 2, production, a failed renewal on a real CA). |
| 1 | Slice 1: the crate, hello world, static files over HTTP, and over TLS from a certificate file pair | **done** (0.1.0, #2) | `Site`, `webservant serve`, traversal/symlink/range/304 tests, mutants. |
| 2 | Slice 2: in-process ACME | **HTTP-01 done (0.2.0)**; TLS-ALPN-01 code removed in 0.3.0 (PM 2026-11-08: keep it out of the first version) | `instant-acme` 0.8.5 behind our `AcmeClient` trait; store, renewal that keeps the last good certificate, events, status, `renew_now`. Tested against a fake CA (7 tests) and against Pebble in Docker (the real protocol, with controls; required in Linux CI). **Let's Encrypt staging on a real Debian 13 VPS (the PM's agent, `docs/FRESH-EYES-TRIAL.md` runs 4, 4b, 4c): `check` passed 2026-11-09; serving, reuse of the stored certificate, renewal at start and renewal on a running server (same PID) passed 2026-11-09/10. Not done: production, the systemd unit** (the Windows ACL on the store was done in 0.3.4). **TLS-ALPN-01:** measured on HTTPAnt 0.10.6 (2026-12-19) and again on 0.10.10 (2026-12-20), same result both times (a scratch test, not kept): `ServerCert::from_pem` accepts a certificate whose `acmeIdentifier` extension is critical (built with rcgen's `new_acme_identifier`); a non-critical one is accepted too, and a certificate with another certificate's key is still refused ("private key does not match the certificate"). The earlier rejection (on HTTPAnt 0.9.x, where `keys_match` failed) no longer happens, so HTTPAnt is not what blocks it. The option is still not offered: the PM kept it out of the first version (2026-11-08), and row 5 asks for a re-sweep before TLS-ALPN-01 ships. |
| 3 | Slice 3: reverse proxy | **done (0.2.1); proxy at `/` with files first in 0.4.1**; WebSocket upgrade refused with `501` (D3: no in v1) | `Site::proxy`, `--proxy`; prefix stripped; forwarded headers written by us, client's dropped; hop-by-hop and `Connection`-named headers stripped; streaming both ways; `502`/`504` without the upstream's address; dot segments refused (HTTPAnt's router already answers `400` for them, ours is a second layer covered by unit tests only). Not done: a per-route body limit (the limit is site-wide: `max_body_bytes`, 0.4.0), HTTP/2 upstream, load balancing, the less common methods (`PROPFIND`...). Timeouts per route are settings since 0.4.0. |
| 4 | Consumer contract for WebHostAnt local serving | **written, unreviewed** (`docs/CONSUMER-CONTRACT.md`; the WebHostAnt lane is suspended) | Twelve needs from WebHostAnt's own docs, each marked built / gap. Re-read against the code at this commit: the five gaps once named here are built. C6 `RunningSite::served_certificate` (`src/lib.rs`), C11 `shutdown_signal` (SIGTERM on Unix, console close and shutdown on Windows; its test runs on Linux only), C5 `Acme::on_event`, C10 `Settings` (`src/settings.rs`), C2 `check_reachable`. Still open: C1 (add a name to a running site), only if WebHostAnt shows it needs it. The contract itself is still unreviewed by WebHostAnt. |
| 5 | Patent sweep for the shipped techniques | **done for 0.2.x; CireSnave ruled 2026-11-08 ("402: A"): publish the first version on this sweep** | The record is kept privately, not in this repository. Re-sweep before TLS-ALPN-01, DNS-01, on-demand issuance or WebSocket ships. |
| 6 | Fresh-eyes trial, hub card, first-release gate table | **QUICKSTART written (0.4.2); trial: see `docs/FRESH-EYES-TRIAL.md`; hub card and gate table below (pm-ants [TASK] 2026-12-15)** | `docs/QUICKSTART.md`; the trial covers Part 1 and reading Part 2 (it cannot run the staging check without a domain). Same method as HTTPAnt's trial. The hub registry entry is pm-ants's to flip. |
| 8 | Settings as data for ConfigurAnt (contract C10) | **done (0.3.1, #7); tried with ConfigurAnt 0.6.3 in 0.3.3 (file layer)** | `Settings` + `Site::from_settings`, CLI goes through it; `configurant.toml` schema. `--config FILE` built (TOML, no layering). Environment and flag names are in the schema for programs that load through ConfigurAnt; the binary does not (no ConfigurAnt runtime dependency, DESIGN C10). |
| 9 | `check_reachable()` / `webservant check` (contract C2) | **done (0.3.2)** | One real issuance, throwaway store, staging forced over production; fake CA and Pebble (success and a real failed validation). Run against Let's Encrypt staging once, 2026-11-09, by an AI agent (the PM's session), not a person (passed). |
| 7 | SecretAnt backend for the account and certificate keys | **built (unreleased), on SecretAnt 0.2.28 `FileStore`** | `Acme::secret_store`, `--secret-store`. Tests: retry on a changed file, bounded; planted-canary check that no key or passphrase shows in an error or `Debug`; issue, restart, reuse against a fake CA. Run once on Windows, 2026-12-19 (a scratch test, not kept): a store made by the `secretant` 0.2.28 command line with `init --add-os`; the service, started through the library setting `SecretUnlock::Os` (the flag itself was not typed), stored the certificate key, a restart reused it (the fake CA was called once in all); the command line listed the entry while the service ran and after it stopped. Not run: the account key in that run, macOS or Linux, a real CA with the store, command-line writes while the service runs (not supported). |
| 10 | Kill or argue away three mutation survivors (`docs/MUTATION.md`, runs 4 to 6) | **done** | All three caught: `Site::server` and the `!=` in `InstantAcme::run` by the whole suite (run 5); `Site::serve` replaced with `Ok(())` by the new test `serve_with_nothing_to_serve_is_an_error_not_a_wait` (run 6: 1 mutant, 1 caught). |
| 11 | A read of the store file during a SecretAnt save | **done (SecretAnt 0.2.28)** | A save keeps the store file in place; a read during a save succeeds (tested: 1889 reads, 57 saves, 0 failed), by `tests/read_while_save.rs` (a reader reopens and reads while a writer saves; 8 s, registry `secretant` only, Windows, one run). Writing from two programs at once is still not supported. |
| 12 | Windows: a file symlink pointing out of the served folder | **blocked: needs CireSnave** | The test needs an elevated session or Windows Developer Mode to create a file symlink; neither is available to a lane here. Until it runs, the README says this case was not exercised on Windows. Done when: the test runs on a Windows box with the privilege and the result (a `404`, as on Linux) is recorded. |
| 13 | A connect timeout above the operating system's connect limit: clamp it, or warn | **built (unreleased): the warning option** (new 2026-12-26, pm-ants; design in `docs/DESIGN.md`) | Measured on 0.7.0: `connect_timeout_secs = 70` against an unroutable address ended at 21.0 s on Windows (control: a plain socket connect with a 70 s timeout also ended at 21.0 s; with 2 s it ended at 2.0 s). Docs now say the wait ends at the OS limit. Built as a warning above 21 s (`Site::proxy_warnings`, printed at startup), tests `a_connect_timeout_above_the_measured_limit_is_warned_about_and_one_at_it_is_not`, `a_site_names_each_route_whose_connect_timeout_is_above_the_measured_limit`, `the_program_warns_at_startup_about_a_connect_timeout_above_the_measured_limit`. The original done-when was: webservant either refuses or warns when `connect_timeout_secs` / `connect_timeout` is above a limit it can state, or clamps it and says so; a test shows the chosen behaviour; the README, rustdoc and `configurant.toml` text change to match. Not decided: which of the three; whether the limit is read from the OS or fixed. Not run: webservant itself on Linux. |


## First-release gate (EXPECTATIONS 6.24; same items as HTTPAnt's table)

State read at `origin/main` `6ea9bc1` plus this branch. "Done" claims only what the evidence column shows.

| # | gate item | state | evidence |
|---|---|---|---|
| G1 | A crate a stranger can depend on | **done** | `webservant` on crates.io (first published 0.4.4; latest published read here: 0.5.3; 0.5.4 not yet) |
| G2 | README opens with a short example a stranger can copy | **done** | `README.md`: a four-line program, then the same thing as a command |
| G3 | The examples are compiled in CI and the example is **run** | **done** | `examples/hello.rs` is run by `cargo run --locked --example hello` in CI (Linux and Windows); `tests/card.rs` keeps the card's line range on the code it means (checked by moving the range one line) |
| G4 | Fresh-eyes trial of the published shape | **partly** | `docs/FRESH-EYES-TRIAL.md`: runs 1 to 3 reached Part 1's result; run 4 ran Part 2 against Let's Encrypt staging on a Debian VPS, by an AI agent. **No person has followed Part 2; production never run** |
| G5 | What the package contains is right | **done** | `include` in `Cargo.toml` lists sources, examples, the settings schema, the quickstart, README, changelog and both licences |
| G6 | The package builds from its tarball | **done, kept by CI** | `package` job: `cargo publish --dry-run --locked` |
| G7 | Minimum Rust version is a claim that is checked | **done** | `rust-version = "1.89"`, kept by the `msrv` CI job. Measured: `cargo +1.89 check --locked` passes; 1.88 is refused because `httpant` 0.9.6 requires 1.89 |
| G8 | Hub card ready | **card written; registry entry not flipped** | `easyants-card.toml` (status `ready`, `cargo add webservant`, `examples/hello.rs` lines 12 to 20). The registry entry (`repo`, `card = "required"`) is pm-ants's to change, but only once a human has run QUICKSTART Part 2 against Let's Encrypt staging on a real domain; CireSnave may do it by his own choice (board 455 archived, ruled E 2026-11-16); recorded as a human run if he does |

**Open before the card is true to "ready":** G4's person-run Part 2 and a production issuance (board 455 and the host decisions below). The card says `ready` on the strength of the staging runs; pm-ants decides whether that is enough.

## G4 staging run with a real domain: exact steps (pm-ants [TASK] 2026-12-15, PM ruling B)

Purpose: the registry flip needs a real-domain run of QUICKSTART Part 2 against Let's Encrypt **staging**, by a person (no run is scheduled; CireSnave may do it by his own choice). Nothing here touches the real service, so it cannot use up production limits.

**A person supplies (about 30 minutes, plus DNS spread):**
1. A domain or subdomain he controls, with DNS he can edit (here `HOST`, e.g. `ws-test.example.org`).
2. A Linux server with its own public IPv4 address that he can SSH into (Debian or Ubuntu; a small rented VPS), ports 80 and 443 open in the host's firewall panel and in `ufw` if active.
3. An email address he can read (`ME`).
4. A phone on mobile data (not home wifi) for the outside-network check.

**Commands (QUICKSTART Part 2 is the full text; this is the staging-only path):**
1. DNS: add an A record `HOST` to the server's IPv4; no AAAA. Check: `nslookup HOST` shows that address; `nslookup -type=AAAA HOST` shows none.
2. On the server: `sudo apt install build-essential curl libcap2-bin`, then rustup (press `1`), new terminal.
3. `cargo install webservant`, then `sudo cp "$(which webservant)" /usr/local/bin/webservant`, `sudo setcap 'cap_net_bind_service=+ep' /usr/local/bin/webservant`, `cargo uninstall webservant`; `mkdir public; echo "<h1>My real site</h1>" > public/index.html`.
4. Port 80 check: `webservant serve --files ./public --bind 0.0.0.0:80`; on the phone (mobile data) open `http://HOST/` typed with `http://`. Ctrl-C afterwards.
5. `webservant check --name HOST --acme ME --files ./public`
6. Staging serve: `webservant serve --files ./public --name HOST --acme ME --staging --acme-store ~/ws-staging-store`, then `curl -k -sS -o /dev/null -w '%{http_code} %{ssl_verify_result}\n' https://HOST/` from the phone or another machine (`-k` because staging certificates are not trusted by browsers; a browser warning naming "(STAGING)" as the issuer is the expected padlock result). Ctrl-C.
7. Optional, the systemd path: Part 2 step 8's unit with `--staging` added to `ExecStart=`, `sudo systemctl enable --now webservant`, reboot the server, then repeat the `curl` in step 6. This is the only way the reboot claim gets tested.

**Pass criteria (each read from output, not assumed):**
- Step 1: the A lookup returns the server address and the AAAA lookup returns none.
- Step 4: the phone shows "My real site".
- Step 5: the single line `OK: https://acme-staging-v02.api.letsencrypt.org/directory issued a certificate for HOST. Nothing was kept.` and exit status 0 (`echo $?`).
- Step 6: the `serving https://0.0.0.0:443/  (Ctrl-C to stop)` line; `curl -k` returns `200`; the certificate's issuer line (`openssl s_client -connect HOST:443 -servername HOST </dev/null 2>/dev/null | openssl x509 -noout -issuer`) names Let's Encrypt staging; `http://HOST/` answers a redirect to `https://`.
- Step 7 (if run): `systemctl status webservant` says `active (running)` before and after the reboot, and the `curl` returns `200` after it.
- Every step where the page was wrong, unclear or needed a guess is written into `docs/FRESH-EYES-TRIAL.md` as a new run by a person, with the exact message, and fixed in the next PR window.

**What this does not cover (stay open):** production issuance (needs a decision from CireSnave, board 455), failed renewal on a real CA. Passing this closes only G4's "no person has followed Part 2", and the page's claims "by an AI agent" must be reworded to say what the person ran.

## Not in v1

DNS-01 and wildcard certificates; load balancing, caching, compression (compression is a later row), HTTP/3; any authentication of visitors; an admin
API or web UI; config reload on signal; installing itself as a service (WebHostAnt writes the service definition); IP-address certificates; OCSP
stapling; rendering Caddy or nginx configuration (WebHostAnt's edge adapters). Reasons are in `docs/DESIGN.md` section 6.
