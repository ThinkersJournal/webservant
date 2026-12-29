# WebServAnt

**Serve a folder of files as a website, on the Rust web library you choose.**

> **Pre-release (0.x).** Until 1.0 a breaking change bumps the second number (0.6 to 0.7), so pin the newest release of the line you want (`webservant = "0.7"`) and read the [changelog](https://github.com/ThinkersJournal/webservant/blob/main/CHANGELOG.md) before upgrading. Every Let's Encrypt staging run so far was done by an AI agent, not a person, and production has never been run. What has not been run yet is listed in [docs/FRESH-EYES-TRIAL.md](https://github.com/ThinkersJournal/webservant/blob/main/docs/FRESH-EYES-TRIAL.md).

```rust
#[tokio::main]
async fn main() -> webservant::Result<()> {
    webservant::Site::new("example.org").files("./public").serve().await
}
```

**New here? Follow [docs/QUICKSTART.md](https://github.com/ThinkersJournal/webservant/blob/main/docs/QUICKSTART.md)**: a page on your screen in five minutes, then a real `https://` site, tested first.

The program above serves `./public` at `http://127.0.0.1:8080/` until Ctrl-C (`--bind 127.0.0.1:3000` picks another port). It listens on this machine only, so nothing is exposed until you say so.
The same thing without writing code:

```sh
cargo install webservant
mkdir public && echo "<h1>Hello</h1>" > public/index.html
webservant serve --files ./public
```

Building needs a C compiler (HTTPAnt 0.10 uses `aws-lc-rs` for TLS, which compiles a C library; NASM is not needed on Windows). The Rust version prints nothing while it runs (that is success); the command prints one `serving ...` line. (Before 0.4.4, the first release, `cargo install webservant` could not find it.)

To use it as a library: `cargo add webservant` and `cargo add tokio --features macros,rt-multi-thread`. The repository's CI also runs
[`examples/hello.rs`](https://github.com/ThinkersJournal/webservant/blob/main/examples/hello.rs), a version that serves a file, fetches it, checks it
and stops by itself, so the example cannot go stale.

More settings chain on the same builder, each with the name the command line has:

```rust
webservant::Site::new("localhost")
    .files("./public")
    .dotfiles(true)                          // --dotfiles
    .proxy("/api", "http://127.0.0.1:3000")  // --proxy /api=http://127.0.0.1:3000
    .max_body_bytes(5 * 1024 * 1024)         // --max-body
    .bind("127.0.0.1:8080")                  // --bind
    .serve()
    .await
```

## What this release does

The list below is the detail; you do not need any of it to get started (the quickstart above is enough). Terms such as `ETag` or HTTP-01 are the
standard names of the mechanisms; skip them until you need them.

- **Static files.** `Content-Type`, `ETag` and `304`, `Range`, `HEAD`, `index.html` for a directory (and a redirect from `/docs` to `/docs/`).
  A path that leaves the folder never reaches a file: a `404`, the same as a missing file, for a drive or stream name or a symlink out of the folder, and a `400` for the spellings HTTPAnt's router refuses before our code runs (deliberate, not a bug) (checked on 0.4.13, and again on 0.6.2 with the registry binary on Windows on 2026-12-19: `..`, `%2e%2e/`, `%2e%2e%2f`, `%5c`, a backslash). Either way no file outside is returned. Names starting with a dot (`.git`, `.env`) are not served unless you ask
  with `.dotfiles(true)` / `--dotfiles`. Windows device names (`CON`, `NUL`, `COM1`) are refused on every system.
- **HTTPS from a certificate you already have.** `.tls_pem_files("cert.pem", "key.pem")` or `--cert cert.pem --key key.pem`, served by HTTPAnt's
  rustls acceptor (TLS 1.2 and 1.3). A certificate and key that do not belong together are refused at start, and the error never shows the key.
- **Automatic HTTPS.** `Site::new("example.org").files("./public").acme(Acme::new("you@example.org").staging())` (or
  `webservant serve --files ./public --name example.org --acme you@example.org --staging`) gets a certificate from Let's Encrypt, answers the
  HTTP-01 challenge on port 80, serves HTTPS on port 443, redirects port 80 to it, and renews before expiry with no restart (a failed renewal keeps
  the current certificate and reports the failure). `RunningSite::served_certificate(name)` reads back what the HTTPS listener really presents
  (the proof; `status()` only says what we put in service), `Site::on_tls_event` reports refused handshakes and a renewal taking effect, and
  `SIGTERM` (`systemctl stop`, `docker stop`) stops the server cleanly, as Ctrl-C does. **Run `webservant check` first** (it always uses staging): production has rate limits that a DNS or port mistake
  can use up, and staging certificates are not trusted by browsers. A name that cannot get a certificate stops the start with a sentence that says
  which step failed; the site never falls back to plain HTTP. The account and certificates are kept in your user data directory (private keys: made readable by you alone, mode 0700 on Unix and
  an `icacls`-restricted ACL on Windows, before anything is written; `--acme-store DIR` to choose another).
- **Reverse proxy.** `.proxy("/api", "http://127.0.0.1:3000")` (or `--proxy /api=http://127.0.0.1:3000`, repeatable) sends `/api/...` to your app
  with the prefix removed, next to the files (a proxy prefix is answered before a file at the same path). The client's `X-Forwarded-*` and `Forwarded` headers are dropped and replaced with what this server
  established, hop-by-hop headers stop here, bodies stream both ways, and an upstream that is down is a `502` (`504` on a timeout) that does not say
  where it is. WebSocket upgrades are refused with `501` in this release; only the common methods are forwarded. The timeouts (connect 5 s,
  response head 60 s, quiet body 60 s) are settings per route (`proxy_with`, or `connect_timeout_secs`, `response_timeout_secs` and `idle_timeout_secs` in `Settings`; e.g. `response_timeout_secs = 60` in the config file below). There is no command-line flag for the timeouts; an app that accepts the connection and sends nothing meets the response head timeout (`504`), and an app that sends its head and then goes quiet meets the quiet body timeout (the response is cut off); the connect time is the wait to open a connection (the program prints a warning on standard error at startup for a route whose connect timeout is above 21 s), up to the operating system's own connect limit; a larger value is ended by the OS first (measured: about 21 s on Windows; Linux not run); and the request body limit (2 MiB; a larger body is refused with `413`) is
  `max_body_bytes` / `--max-body`: it applies to the whole site, so raise it for an upload endpoint knowing it raises it everywhere.
  In Git Bash on Windows, run `export MSYS_NO_PATHCONV=1` first: otherwise the shell rewrites `/api=...` into a Windows path and the prefix is refused.
  `--proxy /=http://127.0.0.1:3000` (prefix `/` alone) makes your app answer everything else, with your files served first when they exist: a GET or
  HEAD for a file under `--files` comes from disk, anything else (another method, no such file, a directory with no `index.html`, a dotfile) goes to
  the app.
- **Will it work here?** `webservant check --name example.org --acme you@example.org --files ./public` (or `Site::check_reachable()`) does one real
  issuance against Let's Encrypt **staging** with a throwaway store, keeps nothing, and tells you which step failed (for example that the certificate
  authority could not reach port 80 on this machine). Run it before the real thing.
- **A config file.** `webservant serve --config site.toml` (or `check`) takes the whole site from a TOML file of `Settings`; `--config` cannot be combined with other site options (the program refuses it and says so): put them in the file.
  A misspelled key or a wrong value is refused with its line and column (the file is never quoted). Relative paths are relative to the directory you run it from.

  ```toml
  # site.toml
  name = "localhost"
  files = "./public"
  bind = "127.0.0.1:8080"
  proxy = [{ prefix = "/api", upstream = "http://127.0.0.1:3000", response_timeout_secs = 60 }]  # optional: the same as `--proxy /api=http://127.0.0.1:3000`
  ```

  ```sh
  webservant serve --config site.toml
  ```

  To proxy an app that is slow to answer, set the timeouts on its route in the file (there is no command-line flag for them; all three are whole
  seconds; the app's response head is the wait for its first answer, the quiet body is the longest gap while it sends):

  ```toml
  name = "localhost"
  files = "./public"
  proxy = [{ prefix = "/slow", upstream = "http://127.0.0.1:3000", connect_timeout_secs = 10, response_timeout_secs = 90, idle_timeout_secs = 90 },
          { prefix = "/api", upstream = "http://127.0.0.1:4000" }]
  ```

  Only `name` is required, besides something to serve (`files` or a `proxy` entry); every other key has a default. `proxy` takes any number of routes (one `{ ... }` each, as above); each has its own timeouts. To let a slow first answer through, set only `response_timeout_secs`: `idle_timeout_secs` matters only once the answer has started and then goes quiet. webservant does not cap `connect_timeout_secs`: the value is used as given, and the operating system may end the wait sooner (the warning below says so).

  When the response head is not there in time the answer is `504` with the body `gateway timeout` (an app that refuses the connection is `502` with `bad gateway`; a connect that times out is also `504`).
  A connect timeout above 21 s makes the program print one line on standard error at startup, then start anyway; for a route `/slow` with
  `connect_timeout_secs = 70` the line is: `webservant: warning: proxy /slow: the connect timeout 70s is above 21s; the operating system may end a connect sooner (measured on Windows only: about 21s)`.

- **Configuration as data.** `Settings` (serde; a misspelled key is an error that names it) and `Site::from_settings` build the same site as the
  builder and the command line, so a settings system or a file in any serde format can drive it with no code. `configurant.toml` is the schema that lets
  [ConfigurAnt](https://crates.io/crates/configurant) fill it (layering, required keys and ranges are checked there; tested with ConfigurAnt 0.15.0). Loaded that way, `WEBSERVANT_*` variables override the file and flags override both; the `webservant` program itself reads one environment variable that carries a setting, `WEBSERVANT_SECRET_PASSPHRASE` (see the SecretAnt store below); apart from that it reads only the variables that name your user data directory (`LOCALAPPDATA` on Windows, `XDG_DATA_HOME` or `HOME` elsewhere) and, on Windows, `SystemRoot`.
- **The web library is a setting.** Hyper by default; after `cargo add webservant --features axum` (or actix-web, poem, salvo, warp),
  `.adapter("axum")` picks another and nothing else changes. Without the feature, the error says to turn it on. With the poem feature, a response body stream that errors part way is ended as a complete response (HTTPAnt <= 0.9.5; fixed in HTTPAnt 0.9.6).
- **Keys in a SecretAnt store (optional).** `Acme::secret_store(path, SecretUnlock)`, or `--secret-store FILE` with the passphrase in `WEBSERVANT_SECRET_PASSPHRASE` (or `--secret-store-os`), keeps the account key and the certificate's private key in an encrypted [SecretAnt](https://crates.io/crates/secretant) store you made beforehand with the `secretant` command line (webservant never creates the store; it adds its own two entries, `webservant/account/<directory URL>` and `webservant/cert-key/<directory URL>`, so you add no keys by hand), instead of files. `--secret-store-os` takes no value and opens the store with its OS wrap instead of a passphrase. The certificate chain and the names list stay files in the usual `--acme-store` directory (they are public). A store that is missing, or opened with the wrong passphrase, stops the start with an error that names the file, before a port is bound and before the CA is asked for anything. Keys already in plain files are not moved into the store: with a store, a new certificate is requested. A second open handle sees the file as of its open, so the service opens the store for each read and write and reopens before writing. **By design the service and the `secretant` command line must not both write the same store at once**: change it with the service stopped. With SecretAnt 0.2.28 a save keeps the store file in place; a read during a save succeeds (tested: 1889 reads, 57 saves, 0 failed), on Windows (`tests/read_while_save.rs`). Writing at the same time is still not supported. Run once on Windows (2026-12-19, secretant 0.2.28 command line, a store made with `secretant init --add-os`, a fake CA): the service, started through the library setting `SecretUnlock::Os` (the one the `--secret-store-os` flag selects; the flag itself was not typed), kept the certificate key in the store, and a restart reused it without asking the CA again; `secretant list --os` showed the entry while the service ran and after it stopped. The account key was not part of that run (the fake CA has none). Not run: `--secret-store-os` on macOS or Linux, a real CA with the secret store, writing to the store from the command line while the service runs (not supported).
- **Errors name the problem.** Messages say what went wrong and, where we know the fix (turn on a feature, free port 80, correct a key), what to do about it. Not every message has a fix to give.

## What it does not do yet

WebServAnt has no handlers and no middleware of its own: it serves a folder and forwards paths to your application (`.proxy`). Routes, response headers you compute, and any check on who may see a page (a key, a login) belong in that application, which can use any web framework; this server sits in front of it.

The TLS-ALPN-01 and DNS-01 challenges (and so wildcard certificates), issuing a certificate on demand for a name nobody configured, WebSocket forwarding (planned, not in this release), compression, directory listings and anything for visitors to sign in with are not in this release.
The plan and the reasons are in [ROADMAP.md](https://github.com/ThinkersJournal/webservant/blob/main/ROADMAP.md) and [docs/DESIGN.md](https://github.com/ThinkersJournal/webservant/blob/main/docs/DESIGN.md).

## Status

Pre-1.0: a breaking change bumps the second number (0.2 to 0.3). Not exercised against the published version (tests only, or never run): ACME against a real CA (the registry binary was run against Pebble only, on 2026-11-20), SIGTERM under systemd or on Windows (SIGTERM was run on Linux in a container only, on 2026-11-26: `kill -TERM` gave a clean exit 0), the systemd unit, and a file symlink out of the folder on Windows. Built on [HTTPAnt](https://crates.io/crates/httpant). Licence: MIT or Apache-2.0.
