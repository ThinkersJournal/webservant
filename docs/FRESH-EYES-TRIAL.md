# Fresh-eyes trial of the quickstart

EXPECTATIONS 6.24: *an agent given only the README must reach the result* is part of the first-release gate. Method as HTTPAnt's
`docs/FRESH-EYES-TRIAL.md`: the packaged crate behind an offline directory source, a fresh agent that knows nothing else, its report quoted.
**HTTPAnt's gate had three runs. This file records run 1, run 2 on the pages as fixed after it, and run 3 on the pages as fixed after that. Run 3 still found problems (all in Part 2 and the edges of Part 1), which are fixed but have not been re-tried: the honest state is that the pages improved each time and no run has come back clean.**

## Run 1, 2026-11-08

A fresh `sonnet` subagent (no memory of the project), Windows 11, Git Bash, offline, at `slice11-quickstart` (0.4.2). **Result: Part 1 reached
the promised result on the first attempt, both ways; Part 2 could not be executed and was read.** The pages had 13 problems (below), all fixed
afterwards; none of the fixes has been re-tried by a second agent.

### What the agent was given, and what it was not

- `README.md` and `docs/QUICKSTART.md` exactly as the packaged crate ships them (`cargo package`; the README was checked byte-identical with the
  repository's with `cmp`), and nothing else about the project.
- A cargo configuration that replaces crates.io with a **directory source** holding the 288 crates `cargo vendor` produced for the dependency tree
  plus `webservant` exactly as `cargo package` made it (checksum of the `.crate` recorded). `cargo add webservant` resolves to the packaged 0.4.2.
- **`cargo install webservant` does not work against a directory source in this setup** ("could not find `webservant` in registry `crates-io`"), so the
  agent was told to install with `cargo install --path <packaged crate>`. That compiles the packaged sources but is not the command a stranger types.
- Rules: use only those two files, do not read other folders or search the web. **It was forbidden to run `webservant check` with real flags or
  `serve --acme`**, because they would contact a real certificate authority about names nobody here controls. So **Part 2's steps were not executed
  and none of the Part 2 commands was tried by the agent.**

### Limits of the method

- The agent was told, not prevented, from reading elsewhere. Its report lists no reads outside its folder.
- A directory source simulates publication; the crates.io page, docs.rs and download time are not exercised.
- One agent, one run, one platform (Windows). An AI is a proxy for a stranger with Rust knowledge a newcomer lacks. **Part 2 is written for Linux and
  was only read, on Windows, by someone who could not run it.** Nothing in this trial shows that Part 2 works on a real server. The evidence for its
  literal text is the Pebble test of the `check` command's two output sentences (tests/acme_pebble.rs) and the test that parses every documented
  command; no run against Let's Encrypt, staging or production, has happened.

### What the agent reported (model output, condensed; commands and quotes as it gave them)

- Part 1, command-line way: installed (about 1m30s of compiling), `webservant serve --files ./public` printed exactly
  `serving http://127.0.0.1:8080/  (Ctrl-C to stop)`; `curl` got `200` and the page. Rust way: `cargo add webservant` resolved, build 1m51s, page
  served. Both on the first attempt.
- Part 1 failure rows provoked: missing folder (matches), no `--files` (not in the table), two copies on one `--bind` (the message was Windows'
  `Only one usage of each socket address ... (os error 10048)`, not the table's "address already in use"; the advice worked), a typo (matched, but
  "the output is a 7-line wall of usage and the bad flag is only on line 1"), `--help` ("unknown option `--help` ... which is hostile").
- Part 2, read only. Its answers matched the page for which two ports and why, the exact test command and its success line, and what to check first
  for each failure row. Things it said it could not do from the page alone: the `setcap $(which webservant)` and the systemd unit's
  `/usr/local/bin/webservant` do not agree with where `cargo install` puts the binary; no way to check outside reachability before the real test; no
  `AAAA` check command; whether the email must be real; the Windows hand-wave.
- Verdict: "A non-expert who already has Rust installed can reach the Part 1 result from the page in one attempt ... Single biggest friction: waiting
  [about 4 to 5 minutes of silent compiling, and the Rust way printing nothing when it works so you cannot tell success from a hang]. Second: the stale
  'Honest note' at the top ... without giving a repository URL."

### The 13 findings, and what was done about each

| # | finding | done |
|---|---|---|
| 1 | The note that the install command may not work yet gave no repository address and read as alarming | now a short, plain block with the `git clone` and `cargo install --path .` lines; to be deleted at release |
| 2 | The Rust way prints nothing, so success looked like a hang; "same result" hid it | the page says so in bold, in the Rust way and in the failure table |
| 3 | "Put this in `src/main.rs`" did not say to replace the generated contents; compile time contradicted "5 minutes"; `echo` under Windows PowerShell 5 writes UTF-16 | "replace everything"; the heading and text say most of the time is compiling; "or make the file in any text editor" |
| 4 | The table promised the Linux wording "address already in use"; the "refused to connect" row's advice contradicted step 3 | both wordings listed; the row rewritten; a "nothing to serve" row added |
| 5 | A typo printed a 7-line usage wall with the flag on line 1; no "did you mean"; `--help` was an error | one line naming the flag with a suggestion (`Did you mean --files?`); `--help`, `-h`, `help`, `--version` work (tests in `src/main.rs`) |
| 6 | The README said `serve --files ./public` without creating `./public` | the README now creates it |
| 7 | The README was dense with unexplained jargon ("each needs a new patent re-sweep first" was baffling) | a plain lead-in saying the list is detail to skip; the patent wording removed from the README. **Run 2 found that one sentence, "each is explained where it matters in the quickstart", was still there and false** (the edit had been in a command that failed to run, and I had recorded it as done); fixed after run 2 |
| 8 | "prints one line starting with NOT REACHABLE or `webservant:`" was false for a typo (several lines, no prefix) | the lead-in now says the messages start in a few different ways; the typo row names its start |
| 9 | Step 7 read as though `check` took `--staging`; the README and page disagreed about when to use staging | step 6 says `check` always uses staging; step 7 says it uses the real service and why you tested first; the README now says "Run `webservant check` first" |
| 10 | The Windows data directory was unverified | removed from the page (Linux only is claimed) |
| 11 | "step 2" and "step 6" were ambiguous between Part 1 and Part 2 | Part 1 has no numbered cross-references; Part 2's steps are referred to as "steps N" inside Part 2 only |
| 12 | The README said CI runs `examples/hello.rs` and told a crates.io user to "add it" | reworded: the example exists for the repository's CI, and the library use is `cargo add` |
| 13 | A newcomer's terminal may not see the new binary | the page says to open a new terminal if the command is not found |

Also found by the agent and fixed: `cargo install` puts the binary in `~/.cargo/bin` while the `setcap` and systemd instructions assumed
`/usr/local/bin`; step 4 now copies it there and applies `setcap` to the copy. And the missing outside-reachability check became step 5 (a plain HTTP
server on port 80 and a phone on mobile data; that step has not been run by anyone).

### What this trial does not show

That Part 2 works. That a Linux newcomer succeeds. That the fixed pages are better (no second run). That `cargo install webservant` works from
crates.io. One of the agent's compound commands, which included a valid `check` without `--acme`, was stopped by the harness before it ran; nothing
was sent to any certificate authority.

## Run 2, 2026-11-08, on the pages as fixed after run 1

A second fresh `sonnet` agent, same setup (the packaged crate rebuilt from the fixed branch, a new sandbox folder, the first run's installed binary
removed from the shared cargo bin first so that nothing pre-answered it), same rules, same tasks, plus two asks: try to get help from the program as
a newcomer would, and read Part 2 commands-first for contradictions between steps. It was not told what run 1 found. Again it did not run `check`
with real flags or `--acme`. Its install was again `cargo install --path` (a directory registry cannot do `cargo install webservant`).

**Result: Part 1 on the first attempt both ways again; every Part 1 failure row matched what it saw; `--help`, `help`, `serve --help` and
`--version` worked; the typo printed one line with the suggestion (`unknown option `--fles` ... Did you mean `--files`?`).** Its answers to the
Part 2 questions (ports and why, the test command and its success line, what to check first per failure row) were again right. It found **no problem
in Part 1's flow** except the install story and two small things, and 12 in Part 2 and the README, all from reading:

| # | finding (run 2) | done |
|---|---|---|
| 1 | "It is installed to ~/.cargo/bin" was wrong on its machine (CARGO_HOME elsewhere) | the page says cargo prints the path on its last line, and `~/.cargo/bin` is only "normally" |
| 2 | The install-from-source box did not flow into the steps (where to `mkdir public` after `cd webservant`; steps still said `cargo install webservant`) | the box says "wherever this page says `cargo install webservant`, do this instead", and ends with `cd ..` |
| 3 | `cargo add webservant` prints a wall of feature names that looks like an error; the Rust way gives no sign it is running | the page says the wall is normal and that cargo's `Running ...` line is the last thing you see |
| 4 | PowerShell 5 / cmd and `echo` | "use a text editor in PowerShell or cmd" |
| 5 | README: "That serves ./public ..." came right after the code with no context; the sentence "each is explained where it matters in the quickstart" was false | "The program above serves ..."; the sentence now says to skip the terms until needed |
| 6 | Part 2 step 5's server must be stopped before step 6 (port 80), whether or not step 5 worked | "Either way, press Ctrl-C ... before step 6" |
| 7 | Two copies of the binary (`~/.cargo/bin` first on PATH, no `setcap`) would give "Permission denied" | step 4 ends with `cargo uninstall webservant` so only the permitted copy remains; "repeat the three lines after an upgrade" |
| 8 | `cargo install` needs a C compiler on a fresh server | listed in "What you need" with the Ubuntu package |
| 9 | The systemd unit used `/srv/site` but nothing copied `public` there; no `daemon-reload`; a second, empty store would make a second order | copy and reload commands added; the page says the service has its own store and not to alternate many times |
| 10 | `ufw` without allowing SSH locks you out | warning added |
| 11 | "0.0.0.0" in the success URL; the AAAA check's "no answer" wording; "About 20 minutes" vs DNS taking hours | each explained; the time is "20 minutes of work plus waiting for DNS" |
| 12 | `--bind foo` gets the advice "if the address is in use ... `.bind(...)`" (Rust API wording) | the message now also gives the command-line form `--bind 127.0.0.1:8081` |

Verdict of the agent: "Part 1 is followable by a non-expert: it worked first try both ways, every error message matched the table ... The single
biggest friction is the install story ... For Part 2, the biggest risk is the binary-copy / setcap / PATH confusion and leaving the step 5 server
running before step 6."

What run 2 does not show is the same list as run 1's: Part 2 was read, not run; one platform; an AI as the stranger.

## Run 3, 2026-11-08, on the pages as fixed after run 2

A third fresh `sonnet` agent, same setup and rules (sandbox rebuilt from the fixed branch, no program left installed from the previous run, forbidden
to run `check` with real flags or `--acme`, told nothing of earlier findings). Its tasks asked it to read Part 2 line by line, commands-first, and to
separate "would block a newcomer" from "small".

**Result: Part 1 on the first attempt both ways for the third time; every Part 1 failure row matched.** `--help`, `--version`, the "did you mean"
and the missing-value messages worked. Its answers about the ports, the test command and its success line, and what to check first per failure row
were right again. What it found:

| # | finding (run 3) | would it block? | done |
|---|---|---|---|
| 1 | Step 2 says to create a `www` record, but steps 6 and 7 only ever request `example.org`; the `--also-name` flag appears only in `--help`, so a `www` visitor gets a certificate error | yes | step 2 says to add `--also-name www.example.org` to steps 6 and 7 and explains why; step 6 shows the two-name `check` command and step 7 the same flag (the documented-command test parses the new line) |
| 2 | Rust and git are not listed as needs; a fresh Ubuntu server has neither | yes | listed with the install lines (`build-essential git curl`, rustup); `nslookup` package (`dnsutils`) added in step 2 |
| 3 | Step 8 does not say to stop the step-7 foreground server before `systemctl enable --now`; step 9's commands are foreground runs, and a service needs the unit edited | yes | both said, with the `daemon-reload` and `restart` lines |
| 4 | The README's `cargo install webservant` has no pre-release caveat for readers who skip the quickstart | yes (if the quickstart is skipped) | one sentence added to the README |
| 5 | "(do not run it as root)" next to `sudo setcap` reads as a contradiction | small | reworded: the program does not run as root; only the two `sudo` lines do |
| 6 | The "last line" of the install output is not the one with the path; `~/.cargo/bin` was wrong on its machine again | small | "a line starting with `Installing` near the end"; `cp` now uses `"$(which webservant)"` instead of assuming `~/.cargo/bin` |
| 7 | `--bind 8081`, `--bind 127.0.0.1:abc` and `--bind 127.0.0.1:99999` ended with "check that the address is free ... If the address is in use, choose another", advice that does not apply | small, but a likely first typo | the address is checked before anything starts and the error says what an address looks like (tests in `tests/settings.rs`); a table row added |
| 8 | `--bind localhost:8082` listened on `[::1]` only; `127.0.0.1:8082` was refused | small | a table row says so |
| 9 | PowerShell and `echo` wording made it sound harder than it is | small | softened to say which shells run the lines as written |
| 10 | Step 5 shows no expected line; `check` and `serve` mention neither port 80 nor 443 being used; "two tests" vs "optional" | small | each stated |
| 11 | Messages for `--files` use Rust-API wording on the command line | small | **not changed** (each message already gives the command-line form in its text) |
| 12 | The GitHub links in the packaged README cannot be followed offline | small | **not changed**: they are absolute on purpose, so they work on crates.io |

Verdict of the agent: "Part 1 works completely from the page: both routes, success lines exactly as promised, error table accurate ... Single biggest
friction: Part 2 never covers the `www` name that step 2 tells you to create, and never says how to get Rust onto the server."

**Reading the three runs together.** Part 1 passed on the first attempt every time, so that path is solid for an agent on Windows with Rust
installed. Part 2 was never run by any agent and each reading found a different set of gaps (13, 12, then 4 that would block); the sequence suggests
the page is converging but not that it is finished, and the real test of Part 2 is a person following it on a real Linux server with a real domain.
Nothing in these runs touched a certificate authority.

## Run 4, 2026-11-09: Part 2 on a real Linux server, against Let's Encrypt staging (the first run of the page against a real CA)

**Who:** the PM's session (an AI agent, not the author's lane, not a person), over SSH, following the numbered steps of Part 2 at `main` 6874883 (0.4.3) and
reporting raw output. **Where:** vps-62960c17 (OVH, Debian 13 "trixie"), name `staging.thinkersjournal.com` (A 147.135.113.216, DNS only), non-root user
`debian`. Built on the server with `cargo install --path .` (1m02s, `Installed package webservant v0.4.3`), then the page's `cp` and `setcap` lines.

**Result: step 6 printed exactly the success line and exited 0:**
`OK: https://acme-staging-v02.api.letsencrypt.org/directory issued a certificate for staging.thinkersjournal.com. Nothing was kept.`
Port 80 was reachable from the internet without any change at the hosting panel (the authority validated it). The `AAAA` lookup returned no answer, as the page says it should.

| # | difference from the page | done |
|---|---|---|
| 1 | Debian 13 has no `ufw`, and the host firewall was accept-all, so the page's `ufw` lines did nothing there | step 3 says a server may have no `ufw` (use the system's own firewall tool, or nothing if none is active) |
| 2 | `getcap` (package `libcap2-bin`) was not installed; not needed to follow the page | none |
| 3 | The rustup installer printed `CFLAGS` noise lines at the end of its output | one sentence in step 1 saying it is harmless |

**Run 4b, 2026-11-10: serve and renewal at start, same server, binary 0.4.3, `--staging` on every command (the PM's agent again).** A: `serve --staging` printed
`serving https://0.0.0.0:443/`, `curl -k` returned the page, the certificate's issuer was `(STAGING) Artificial Amaranth YE1` with 90 days, the store files were mode 0600,
Ctrl-C exited cleanly. B: a second start printed `serving` in about a second and `chain.pem` was unchanged. C: a self-signed certificate (same key and name, 4 hours
of life, already due, not expired) was planted in the store; the next start printed `serving` and the stored chain became `(STAGING) Baloney Bulgur YE2` with a
notBefore of now and 90 days, a different hash, and `openssl s_client` showed the same new certificate. So: reuse of a stored certificate, and replacing a due one at
start, both work against a real CA. **Not shown by 4b:** the 12-hourly renewal loop on a *running* server (the command line could not shorten the interval; `--renew-check-every`
in 0.4.5 does), a renewal that fails and keeps the old certificate, and production.

**Run 4c, 2026-11-10: the renewal loop on a RUNNING server, same VPS, binary 0.4.5 (`--renew-check-every 30`), `--staging` (the PM's agent).** A self-signed certificate
(same key and name, lifetime 185 min, notBefore 13:10:40Z, notAfter 16:15:40Z, so due at about 15:13:57Z and not expired) was planted and the server started at 15:10:44Z; it
served the planted certificate (sha256 prefix `32b6dd89cc1eff89`) unchanged to 15:14:15Z. At 15:14:45Z the served issuer was `(STAGING) Artificial Amaranth YE1`, a new
chain (`17aba6882bcf3aac`), the **same process (PID 955892)** on every later watch line: a running server replaced a due certificate by itself, at the due time, against a
real CA. The first attempt that day failed on the PM's side (`cargo` not on PATH over a non-interactive ssh, so the old 0.4.3 binary refused the new flag) and was rerun.
**Not shown by 4c:** a renewal that fails and keeps the old certificate (covered by the fake-CA and Pebble tests only; the PM judged a firewall trick on the VPS not worth it),
production, and a person following the page.

**Run 4d, 2026-11-11: the systemd unit (QUICKSTART step 8) on the same Debian VPS, binary 0.4.5, `--staging` added to `ExecStart`, no reboot (the PM's agent).** `systemctl enable --now`
made the symlink; after 60 s `is-active` was `active` and `curl -ks https://staging.thinkersjournal.com/` returned the site's page; issuer `(STAGING) Baloney Bulgur YE2`. **Restart:**
still active, certificate fingerprint unchanged (the stored certificate was reused). **Crash (`SIGKILL`):** active again, `NRestarts=1`, new MainPID. **Stop:** `Result=success`,
`ExecMainStatus=0`, inactive. The unit was then removed. **One gap:** `journalctl -u webservant` printed "No entries" because the login user was in neither `adm` nor
`systemd-journal`, so the "serving https://..." log line was never seen, though the service clearly served. The page now says to use `sudo journalctl`.
**Not shown by 4d:** a reboot (it is the owner's VPS), production, and a person following the page.

**What this run does not show.** Step 5 (the phone on mobile data, a visitor's browser) was skipped (the systemd unit was run in 4d); nothing has run against Let's Encrypt **production** (not to be run until the PM says
so). One server, one distribution, one name. The runner is an AI agent, so "a person following it" is still untested.

## Run 5, 2026-12-24: the README on a route-and-middleware task, and the published 0.7.0 as a stranger would take it

Three fresh agents (Claude Sonnet for the first two, Haiku for the third; AI agents, not people), each given only the text named below. Model output, condensed.

**5a. Route and middleware, `main` at `fce5be6` (0.7.3), README only, a path dependency (the registry has 0.7.0 only).** Task: `GET /hello` and `GET /api/ping` from code, a middleware adding a response header to every response, and a 401 for `/admin` without a key. **Failed:** the agent could not build it. WebServAnt has no route, handler or middleware API (it serves a folder and proxies), and the README never said so. The agent guessed `route`, `get`, `handler`, `wrap`, `layer`, `middleware`, `with_middleware`, `app`, `fallback`, `handle`, `router`, `service` and `mount` on `Site`, all compile errors (`E0599`); only the README's own example compiled (`cargo check`, nothing was run, no requests were made). The task asked for something the crate does not do; the README's gap was that it did not say so. **Done:** "What it does not do yet" now opens with that statement (routes, computed headers and access checks belong in the proxied application).

**5b. The newest published version, from crates.io, README as shipped.** crates.io said 0.7.0 was newest (control: serde 1.0.230, read the same way). `webservant = "0.7.0"` as a normal dependency; static files and a proxy to a small upstream the agent wrote. Seen: static file 200, `GET /api/ping` through the proxy 200 with the prefix removed, `HEAD` 200 and prompt, a missing file 404, index at `/`. Four guesses, all right: `.bind("127.0.0.1:8081")` for the library's address (the README shows `--bind` for the command line only); a relative `.files` path is relative to the working directory; `Site::new("localhost")` for plain local use; the prefix is removed before the upstream sees the path (the README says so, the agent confirmed it). Whether a C compiler was needed was not observed (the agent did not read its build output). **Found:** the README inside 0.7.0 said the newest version was 0.6.2 and to pin `0.6`. **Done:** the sentence is gone and the pin is `0.7`; `the_readme_pins_the_current_minor_version` (`tests/card.rs`) fails when the README's pin stops matching the crate's `major.minor`.

**5c. A narrow check of the two edited places (Haiku, text only, no tools).** Given the pre-release line, the quickstart and "What it does not do yet". It stopped looking for a route or middleware method, put the access check in the application, and wrote `webservant = "0.7"`. Its two remaining guesses: the `.proxy` signature, and `cargo update -p webservant` for a newer 0.7.x. It asked whether a file at `/api/...` would be served in front of a proxy on `/api`. **Done:** the README now says a proxy prefix is answered before a file at the same path, and `a_prefix_proxy_answers_before_a_file_of_the_same_path` (`tests/proxy.rs`, with a control that serves the file when no proxy is configured) pins it.

**5d. A second narrow check, on the proxy-first sentence (Haiku, text only, no tools).** It read the sentence correctly: with a proxy on `/api`, a request for `/api/secret.txt` goes to the application, which sees `/secret.txt`, and `public/readme.txt` answers `/readme.txt`. It noted that the sentence does not make the order a protection for a file. **Done:** nothing to change; the sentence states the order and no more.

**What this run does not show.** One agent per question, none of them a person; 5c saw only excerpts; nothing about TLS, ACME or the command line was tried.

## Run 6, 2026-12-26: the README on the command line, from crates.io 0.7.0 (flags, then a config file)

One fresh agent (Claude Sonnet; an AI agent, not a person), given only the README. Task: serve a folder on `127.0.0.1:8090`, forward `/api` to a small server it wrote on `127.0.0.1:9100`, check `/`, `/style.css`, a missing file, `/api/ping` and a POSTed body, then do it again from a config file. It ran `cargo install webservant` (the registry has 0.7.0, which matches the README's `0.7` line) and nothing else was built. Model output, condensed.

**Worked:** with flags and with `--config`, all five requests behaved as the README says (200, 200 as `text/css`, 404, the proxied request arriving as `GET /ping` with the prefix removed, the body intact).

**Gaps hit (2):**
1. The config-file example had no `proxy`, so the agent guessed `proxy = [{ prefix = "/api", upstream = "..." }]`; the guess was right. **Done:** the example in the README now has that line, and `the_readme_config_file_example_parses_and_has_its_proxy_entry` (`tests/readme_claims.rs`) parses the README's `toml` block as `Settings` and builds a site from it. Red first: with the `proxy` line deleted from the README in a throwaway copy (applied by hand, not by cargo-mutants), that test fails by name (`assertion left == right failed`, `tests/readme_claims.rs:174`); with the line present it passes.
2. In Git Bash on Windows the shell rewrote `--proxy /api=http://...` into a Windows path and the program refused it (its message was clear); `export MSYS_NO_PATHCONV=1` fixed it. **Done:** one sentence in the README. A hand check only; no test.

**Not changed:** the agent found the sentence "prints nothing while it runs (that is success); the command prints one `serving ...` line" confusing; its behaviour matched it.

**What this run does not show.** One agent, not a person; plain HTTP only (no TLS, ACME or the quickstart); Windows with Git Bash; the agent waited about an hour for a build slot before building.

## Run 7, 2026-12-26: the same command-line task on the fixed README (`411f2db`)

One fresh agent (Claude Sonnet; an AI agent, not a person), the same task as run 6, given only the README at `411f2db`; it built the program from that tree (one build, exit 0) because crates.io has only 0.7.0, which lacks the fixes. Model output, condensed.

**Worked first time:** flags and `--config` (the README's example TOML with `bind` and `proxy` changed), every one of the five requests as the README says; it followed the Git Bash sentence and it was right.

**Verified README gaps hit: 0.** Run 6 had 2, so the two fixes held on this task. What the agent listed besides:
- Port 9100 was already taken on this machine by a process that is not ours, and the agent's Python server bound it too (Python sets `SO_REUSEADDR`, which on Windows lets two programs share a port), so curl answered from the other server. It noticed, moved to 9101 and went on. That is the machine, not the README, and is not counted.
- Not tried, so not gaps: a down upstream (`502`), combining `--config` with other site options, whether `name` is needed for plain HTTP (it copied the example and it worked), relative paths from another directory, and whether the README alone suffices without `docs/QUICKSTART.md` (it was not allowed to read it).
- Its first attempt to stop its processes with `taskkill //PID` failed because of `MSYS_NO_PATHCONV=1`, which the README tells Git Bash users to set; that is the shell's doing and affects only stopping a process.

**Stop rule (set by the PM): 0 verified gaps, or two equal counts with a reason.** Counts by run on this task: run 6 = 2, run 7 = 0. Met by the zero.

**What this run does not show.** One agent, not a person; plain HTTP only; Windows with Git Bash; the same task twice, so it says nothing about other tasks (run 5a to 5d covered a library task).

## Run 9, 2026-12-27: the proxy timeout task on the README at `3f78d7d` (0.7.6 plus the connect warning)

One fresh agent (Claude Sonnet; an AI agent, not a person), given only the README (copied out of `3f78d7d`) and a prebuilt `webservant.exe` of that tree (built at `117e7ae`, whose `src/` is the same; no building, no source). Task: serve a folder and forward `/slow` to a Python server that answers after 75 s; make that work using only what the README names; then set the connect timeout for the route to 70 s and report what the program prints at startup. Model output, condensed; the quoted README sentences were checked against the file.

**Worked:** the default run answered `504` after 60.01 s (the README's 60 s head default). With a config file and `response_timeout_secs = 100` on the route, `/slow/x` answered `200 done` after 75.01 s. With `connect_timeout_secs = 70` added, startup printed on stderr `webservant: warning: proxy /slow: the connect timeout 70s is above 21s; the operating system may end a connect sooner (measured on Windows only: about 21s)` and the request still answered. The agent's own processes were stopped by PID and the ports were free.

**Verified README gaps hit: 4.**
1. MISSING: the key name. README line 67 says the timeouts are "settings per route (`proxy_with`, or `*_timeout_secs` in `Settings`)"; it does not say that `response_timeout_secs` is the 60 s head timeout, or that it goes inside a `proxy = [{ ... }]` entry. The agent tried `response_head_timeout_secs`, `head_timeout_secs` and `read_timeout_secs` first (each refused with a line and column) and then `response_timeout_secs`.
2. MISSING: the README lists no command-line flag for the timeouts and does not say a config file is the way. (The agent also quoted "each with the name the command line has" for this; that sentence, line 31, is about the Rust builder, so it is not a gap of this kind.)
3. MISSING: which timeout a slow upstream meets. The agent had to infer that waiting 75 s before answering is the "response head" case.
4. UNCLEAR: the warning is written to stderr; the README says "prints a warning at startup" and not which stream.

**Not counted:** `The Rust version prints nothing while it runs (that is success); the command prints one serving line` is about a run with no warning; with the warning the command also prints a warning line on stderr. The sentence is true of a site with no long connect timeout; it was not changed. The agent ran `--help` once, which the README does not mention. Other python processes on the machine were not touched.

**Not changed in this commit:** no README text was changed on this branch; the four gaps are recorded here for a README change that gets its own test (a timeout key in the README's config example, which `the_readme_config_file_example_parses_and_has_its_proxy_entry` would parse).

**What this run does not show.** One agent, not a person; one task on Windows with Git Bash; a prebuilt binary, so installation was not exercised; the agent never ran a connect to an unreachable address, so the 21 s limit was not observed by it.

## Run 10, 2026-12-27: the same task as run 9, on the README at `f27ce0a` (the fixes branch)

Like-for-like with run 9: one fresh Claude Sonnet agent (an AI agent, not a person), README only (copied out of `f27ce0a`) plus the program built by the gate of that tree (`src/` identical to `f27ce0a`); same task (a Python upstream that answers after 75 s; make it work from the README; then a 70 s connect timeout and what is printed at startup). Ports 18080/18081 this time. Model output, condensed.

**Worked:** default run `504` (body `gateway timeout`) at 60.01 s; with a config file and `response_timeout_secs = 90`, `200` at 75.01 s; with `connect_timeout_secs = 70` the program printed the warning on stderr and `serving ...` on stdout, and started. Its processes were stopped by PID.

**The four gaps of run 9 were not hit:** it took the key name from the README's example, knew from the README there is no command-line flag and went to a config file, read the 60 s `504` as the response head case from the new sentence, and named stderr correctly. One of them came back as a weaker UNCLEAR: it said the README never states which timeout a 75 s answer meets, though it inferred it correctly from the sentence.

**Gaps the agent reported, by kind (not fixed here):** MISSING 4: `connect_timeout_secs` and `idle_timeout_secs` are not shown in a TOML example (it guessed the same inline table, and that worked); the exact warning text is not given; no worked example of a slow upstream in one place; the `504` body text is not named. UNCLEAR 1: that `--proxy` cannot take timeouts and a config file cannot be mixed with other site flags (the README says "with no other site option beside it"). WRONG 0. Also noted and not README gaps: stopping a background process under Git Bash on Windows.

**What this run does not show.** One agent, not a person; Windows with Git Bash; a prebuilt program; the 21 s limit not observed by it.

## Run 11, 2026-12-27: the run-9 task on the README at `55cc526` (the five gap fixes)

Like-for-like with runs 9 and 10: one fresh Claude Sonnet agent (an AI agent, not a person), README only (copied out of `55cc526`) plus the program built from a tree whose `src/` is identical to `55cc526`'s; same task. Ports 19080/19081. Model output, condensed; the agent's labels are kept.

**Worked, first attempt, no failed tries:** default `504` with body `gateway timeout` at 60.008 s; with `response_timeout_secs = 90` and `idle_timeout_secs = 90`, `200` at 75.011 s; with `connect_timeout_secs = 70` the program printed the exact warning line (the one the README quotes) on stderr and `serving ...` on stdout and started. The agent redirected the streams to separate files to check. Its processes were stopped by PID.

**Counts by kind: MISSING 0, UNCLEAR 4 (agent: three mild), WRONG 0.** Run 10 had MISSING 4, UNCLEAR 1. UNCLEAR: (a) the README never says in one place that a 75 s answer fails at 60 s by default so set `response_timeout_secs`; the agent did not test whether `idle_timeout_secs` is also needed (its worked example sets both); (b) the README says "`--proxy` is repeatable" only for the flag, not several routes in the file (the agent did not need it); (c) whether a 70 s connect timeout is honoured or capped (README: "a larger value is ended by the OS first (measured: about 21 s on Windows ...)"; not tested by the agent); (d) which keys of the first config example are required.

**What this run does not show.** One agent, not a person; Windows with Git Bash; a prebuilt program; the agent never ran a connect to an unreachable address. The counts are one reader's, not a measure of the README.

## Run 12: README and program at 6d8b618 (2026-12-27)

Like-for-like with runs 9 to 11: one fresh Claude Sonnet agent (an AI agent, not a person), README only (identical to `6d8b618`) plus the program built by the gate of that tree; same task. Ports 20080/20081. A first attempt was cut off by a laptop reboot and left no report; this is a fresh agent in a clean directory. Model output, condensed; the agent's labels are kept.

**Worked:** default `504` with body `gateway timeout` at 60.06 s; with a config file and `response_timeout_secs = 90`, `200` at 75.01 s; with `connect_timeout_secs = 70` added, the warning the README quotes appeared on stderr, `serving ...` on stdout, and the request still returned `200`.

**Counts by kind: MISSING 3, UNCLEAR 1, WRONG 0.** MISSING: the `serving ...` line's text and stream are not given; nothing says whether a proxy timeout is logged (the 504 printed nothing); what a request for the bare route prefix (`/slow`) does is not described (it matched, and the upstream received `/`). UNCLEAR: the connect-timeout sentence in "Reverse proxy" is long and does not say plainly what "a larger value" is compared with.

**What this run does not show.** One agent, not a person; Windows; a prebuilt program; no connect to an unreachable address; the program was launched from Python, so the Git Bash path form was not exercised.
