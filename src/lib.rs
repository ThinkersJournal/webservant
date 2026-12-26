// SPDX-License-Identifier: MIT OR Apache-2.0
//! # WebServAnt
//!
//! A web server that runs on the Rust web library you choose, because it is built on [HTTPAnt](https://crates.io/crates/httpant).
//! It serves a directory of static files over plain HTTP, over HTTPS from a certificate and key you already have, or over HTTPS with a
//! certificate it gets and renews itself ([`Acme`]). A reverse proxy is on the roadmap (`ROADMAP.md`), not in this release.
//!
//! ```no_run
//! # async fn run() -> webservant::Result<()> {
//! webservant::Site::new("example.org")
//!     .files("./public")
//!     .serve()
//!     .await
//! # }
//! ```
//!
//! That serves `./public` on `127.0.0.1:8080` until Ctrl-C. Nothing is exposed to the network until you ask: use `.bind("0.0.0.0:80")`, or
//! `.acme(Acme::new("me@example.org"))`, which listens on ports 80 and 443 and gets a certificate for the site's name.

pub mod acme;
mod error;
mod files;
mod proxy;
mod settings;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use http::Method;
use httpant::server::{FixedCert, HttpsRedirect, ServerCert, TlsAcceptor};
use httpant::{Request, RunningServer, Server};

pub use acme::{
    AcmeClient, AcmeError, AcmeEvent, CertInfo, CertificateStatus, ChallengeKind, Challenges,
    Issued, SecretUnlock,
};
pub use error::{Error, Result};
pub use httpant::server::{RefusalReason, ServedCert, TlsEvent};
pub use proxy::ProxyOptions;
pub use settings::{AcmeSettings, ProxyRoute, Settings, TlsFiles};

/// The address used when you do not choose one: this machine only.
pub const DEFAULT_BIND: &str = "127.0.0.1:8080";

/// Automatic certificates. `Acme::new("me@example.org")` asks Let's Encrypt (production) for a certificate for the site's name, answers the
/// HTTP-01 challenge on port 80, serves HTTPS on port 443 and renews before expiry. **Try `.staging()` first**: production has rate limits that
/// a mistake in DNS or ports can use up.
pub struct Acme {
    contact: Option<String>,
    directory: String,
    root_pem: Option<PathBuf>,
    store: Option<PathBuf>,
    secret_store: Option<(PathBuf, SecretUnlock)>,
    kind: ChallengeKind,
    extra_names: Vec<String>,
    client: Option<Box<dyn AcmeClient>>,
    sink: Option<acme::EventSink>,
    check_every: Duration,
}

impl std::fmt::Debug for Acme {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Acme")
            .field("directory", &self.directory)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

impl Acme {
    /// Certificates for the site's name, with this contact address (the CA writes to it about expiry and problems).
    pub fn new(contact: impl Into<String>) -> Self {
        Self {
            contact: Some(contact.into()),
            directory: acme::LETS_ENCRYPT_PRODUCTION.to_owned(),
            root_pem: None,
            store: None,
            secret_store: None,
            kind: ChallengeKind::Http01,
            extra_names: Vec::new(),
            client: None,
            sink: None,
            check_every: Duration::from_secs(12 * 3600),
        }
    }

    /// Use Let's Encrypt's staging CA: certificates it issues are not trusted by browsers, and its rate limits are generous.
    pub fn staging(mut self) -> Self {
        self.directory = acme::LETS_ENCRYPT_STAGING.to_owned();
        self
    }

    /// Use another certificate authority, by its ACME directory URL.
    pub fn directory(mut self, url: impl Into<String>) -> Self {
        self.directory = url.into();
        self
    }

    /// Trust this PEM file of root certificates when talking to the CA (a private CA or a test CA such as Pebble).
    pub fn ca_root_pem_file(mut self, path: impl Into<PathBuf>) -> Self {
        self.root_pem = Some(path.into());
        self
    }

    /// Keep the account and certificates here (default: your user data directory, under `webservant`). Contains private keys.
    pub fn store(mut self, dir: impl Into<PathBuf>) -> Self {
        self.store = Some(dir.into());
        self
    }

    /// Keep the account key and the certificate's private key in this SecretAnt store file instead of files in [`Acme::store`]. The store
    /// must already exist (made with `secretant`); it is opened for each read and write, so the `secretant` command line can use it between.
    /// The certificate chain and names are public and stay in the store directory.
    pub fn secret_store(mut self, path: impl Into<PathBuf>, unlock: SecretUnlock) -> Self {
        self.secret_store = Some((path.into(), unlock));
        self
    }

    /// Cover one more name with the same certificate.
    pub fn also_name(mut self, name: impl Into<String>) -> Self {
        self.extra_names.push(name.into());
        self
    }

    /// Receive [`AcmeEvent`]s (issued, loaded, renewal failed). They never contain key material.
    pub fn on_event(mut self, f: impl Fn(&AcmeEvent) + Send + Sync + 'static) -> Self {
        self.sink = Some(Arc::new(f));
        self
    }

    /// Use this protocol client instead of the built-in one (tests use a fake CA here).
    pub fn client(mut self, client: impl AcmeClient) -> Self {
        self.client = Some(Box::new(client));
        self
    }

    /// How often the renewal loop looks at the certificate (default twelve hours). Renewal itself is decided by the certificate's own dates.
    pub fn check_every(mut self, every: Duration) -> Self {
        self.check_every = every;
        self
    }
}

/// What to serve and how. Built with chained calls, started with [`Site::serve`] (runs until Ctrl-C) or [`Site::start`] (returns a handle).
#[derive(Debug)]
pub struct Site {
    name: String,
    files: Option<PathBuf>,
    bind: Option<String>,
    http_bind: Option<String>,
    tls: Option<(PathBuf, PathBuf)>,
    acme: Option<Acme>,
    proxies: Vec<(String, String, ProxyOptions)>,
    max_body_bytes: Option<u64>,
    tls_events: Option<TlsSink>,
    adapter: Option<String>,
    dotfiles: bool,
}

impl Site {
    /// A site called `name`: the host name it is for, which is also the name its certificate is requested for.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            files: None,
            bind: None,
            http_bind: None,
            tls: None,
            acme: None,
            proxies: Vec::new(),
            max_body_bytes: None,
            tls_events: None,
            adapter: None,
            dotfiles: false,
        }
    }

    /// Serve the files in this directory.
    pub fn files(mut self, dir: impl Into<PathBuf>) -> Self {
        self.files = Some(dir.into());
        self
    }

    /// Listen here (default [`DEFAULT_BIND`], or `0.0.0.0:443` with automatic certificates).
    pub fn bind(mut self, addr: impl Into<String>) -> Self {
        self.bind = Some(addr.into());
        self
    }

    /// With automatic certificates: the plain-HTTP listener that answers the HTTP-01 challenge and redirects everything else to HTTPS
    /// (default `0.0.0.0:80`).
    pub fn http_bind(mut self, addr: impl Into<String>) -> Self {
        self.http_bind = Some(addr.into());
        self
    }

    /// Serve HTTPS with this certificate chain (leaf first) and private key, both PEM files. They are read when the site starts.
    pub fn tls_pem_files(mut self, cert: impl Into<PathBuf>, key: impl Into<PathBuf>) -> Self {
        self.tls = Some((cert.into(), key.into()));
        self
    }

    /// Get and renew the certificate automatically. See [`Acme`].
    pub fn acme(mut self, acme: Acme) -> Self {
        self.acme = Some(acme);
        self
    }

    /// Forward requests under `prefix` (such as `/api`) to the app at `upstream` (such as `http://127.0.0.1:3000`), with the prefix removed:
    /// `/api/users?x=1` becomes `/users?x=1` upstream. Proxy routes are checked before the files. A prefix of `/` alone makes the app the answer
    /// for everything else, with the path unchanged, and then the files come **first**: a GET or HEAD for something that exists under the files
    /// directory is served from disk and every other request (other methods, no such file, a directory with no `index.html`, a dotfile) goes to the
    /// app. There can be only one proxy at `/`; prefix proxies still win over it. The forwarding headers (`X-Forwarded-For`,
    /// `-Proto`, `-Host`) are written by this server and the client's own are dropped; WebSocket upgrades are refused with `501` in this
    /// release; an upstream that is down is a `502` (`504` on a timeout) that does not say where it is.
    pub fn proxy(mut self, prefix: impl Into<String>, upstream: impl Into<String>) -> Self {
        self.proxies
            .push((prefix.into(), upstream.into(), ProxyOptions::default()));
        self
    }

    /// Like [`Site::proxy`], with this route's own timeouts ([`ProxyOptions`]).
    pub fn proxy_with(
        mut self,
        prefix: impl Into<String>,
        upstream: impl Into<String>,
        options: ProxyOptions,
    ) -> Self {
        self.proxies.push((prefix.into(), upstream.into(), options));
        self
    }

    /// The largest request body accepted, in bytes (HTTPAnt's default is 2 MiB). A larger one is refused with `413` before any handler or
    /// upstream sees it. It applies to the whole site: a proxied upload endpoint needs this raised, and so does every other route.
    pub fn max_body_bytes(mut self, bytes: u64) -> Self {
        self.max_body_bytes = Some(bytes);
        self
    }

    /// Receive TLS events from the HTTPS listener: a handshake refused (and why), and a certificate that is not the one served before for a
    /// name (a renewal taking effect). They hold names and serial numbers, never key material. The function runs on the connection's task, so it
    /// must not block.
    pub fn on_tls_event(mut self, f: impl Fn(&TlsEvent) + Send + Sync + 'static) -> Self {
        self.tls_events = Some(TlsSink(Arc::new(f)));
        self
    }

    /// Run on this web library instead of the default (hyper): any id HTTPAnt knows and was built with.
    pub fn adapter(mut self, id: impl Into<String>) -> Self {
        self.adapter = Some(id.into());
        self
    }

    /// Also serve files and directories whose names start with a dot (off by default: `.git`, `.env`).
    pub fn dotfiles(mut self, on: bool) -> Self {
        self.dotfiles = on;
        self
    }

    /// The name given to [`Site::new`].
    pub fn name(&self) -> &str {
        &self.name
    }

    fn server(&self) -> Result<Server> {
        let server = match &self.adapter {
            Some(id) => Server::with_adapter(id)?,
            None => Server::new(),
        };
        Ok(match self.max_body_bytes {
            Some(n) => server.limits(httpant::server::Limits::default().max_body_bytes(n)),
            None => server,
        })
    }

    /// Start serving and return a handle. Everything that can be wrong with the settings is reported here, before anything listens; with
    /// automatic certificates this returns once a certificate is in service.
    pub async fn start(self) -> Result<RunningSite> {
        if self.files.is_none() && self.proxies.is_empty() {
            return Err(Error::NothingToServe);
        }
        for (what, value) in [("bind", &self.bind), ("http_bind", &self.http_bind)] {
            if let Some(v) = value {
                check_address(what, v)?;
            }
        }
        if self.acme.is_some() && self.tls.is_some() {
            return Err(Error::TwoCertificateSources);
        }
        let plain_server = self.server()?;
        let mut server = self.server()?;
        let files = match &self.files {
            Some(dir) => {
                Some(
                    files::Files::new(dir, self.dotfiles).map_err(|e| Error::FilesDir {
                        path: dir.clone(),
                        reason: e.to_string(),
                    })?,
                )
            }
            None => None,
        };
        const ALL: [Method; 7] = [
            Method::GET,
            Method::HEAD,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ];
        // Proxy routes with a prefix first: the router takes the first route that matches. The proxy at `/` (if any) and the files come last,
        // because they match everything.
        let mut root_proxy = None;
        for (prefix, upstream, options) in &self.proxies {
            let proxy = proxy::Proxy::new(prefix, upstream, *options)?;
            if proxy.is_root() {
                if root_proxy.is_some() {
                    return Err(Error::Proxy {
                        what: format!("/ -> {upstream}"),
                        reason: "there can be only one proxy at `/`".into(),
                    });
                }
                root_proxy = Some(proxy);
                continue;
            }
            let handler = {
                let proxy = proxy.clone();
                move |req: Request| {
                    let proxy = proxy.clone();
                    async move { proxy.handle(req).await }
                }
            };
            for m in ALL {
                server = server
                    .route(m.clone(), proxy.prefix(), handler.clone())
                    .route(m, &format!("{}/*rest", proxy.prefix()), handler.clone());
            }
        }
        if let Some(proxy) = root_proxy {
            // Files first, then the app: a GET or HEAD for something that exists under the files directory is served from disk, everything
            // else (other methods, paths with no file) goes to the app.
            let handler = move |req: Request| {
                let (proxy, files) = (proxy.clone(), files.clone());
                async move {
                    if let Some(files) = &files
                        && (req.method() == Method::GET || req.method() == Method::HEAD)
                    {
                        let rest = req
                            .extensions()
                            .get::<httpant::PathParams>()
                            .and_then(|p| p.get("rest"))
                            .unwrap_or("")
                            .to_owned();
                        if files.serves(&rest).await {
                            return files.handle(req).await;
                        }
                    }
                    proxy.handle(req).await
                }
            };
            for m in ALL {
                server = server.route(m.clone(), "/", handler.clone()).route(
                    m,
                    "/*rest",
                    handler.clone(),
                );
            }
        } else if let Some(files) = files {
            let handler = move |req: Request| {
                let files = files.clone();
                async move { files.handle(req).await }
            };
            server = server.get("/", handler.clone()).get("/*rest", handler);
        }

        let tls_sink = self.tls_events.clone();
        let Some(acme) = self.acme else {
            let tls = self.tls.is_some();
            if let Some((cert, key)) = &self.tls {
                server = server.tls(acceptor(&tls_sink, FixedCert::new(load_pem(cert, key)?)));
            }
            let bind = self.bind.as_deref().unwrap_or(DEFAULT_BIND);
            let running = server.bind(bind).await?;
            return Ok(RunningSite {
                servers: vec![running],
                tls,
                acme: None,
            });
        };

        // Automatic certificates: the HTTPS listener first (its port goes into the redirect), then the plain one, then ask for the certificate.
        let mut names = vec![self.name.to_ascii_lowercase()];
        names.extend(acme.extra_names.iter().map(|n| n.to_ascii_lowercase()));
        let store_dir = match &acme.store {
            Some(d) => d.clone(),
            None => default_store().ok_or(Error::NoStore)?,
        };
        let mut store = acme::Store::new(store_dir);
        if let Some((path, unlock)) = acme.secret_store {
            store = store.with_secrets(acme::SecretBackend { path, unlock });
        }
        // A store that cannot be opened is found now, before a port is bound or the CA is asked for a certificate it could not keep.
        store.check_secrets().map_err(Error::Acme)?;
        let challenges = Arc::new(Challenges::default());
        let client: Box<dyn AcmeClient> = match acme.client {
            Some(c) => c,
            None => Box::new(acme::InstantAcme {
                directory_url: acme.directory.clone(),
                contact: acme.contact.clone(),
                root_pem: acme.root_pem.clone(),
                store: store.clone(),
            }),
        };
        let core = acme::Core::new(acme::CoreParams {
            names: names.clone(),
            kind: acme.kind,
            directory_url: acme.directory.clone(),
            client,
            store,
            challenges: Arc::clone(&challenges),
            sink: acme.sink,
            check_every: acme.check_every,
        });
        let https = server
            .tls(acceptor(&tls_sink, core.certs()))
            .bind(self.bind.as_deref().unwrap_or("0.0.0.0:443"))
            .await?;
        let http = match plain_server
            .acme_challenge(acme::HttpResponder(Arc::clone(&challenges)))
            .redirect_to_https(HttpsRedirect::new(&names).port(https.addr().port()))
            .bind(self.http_bind.as_deref().unwrap_or("0.0.0.0:80"))
            .await
        {
            Ok(h) => h,
            Err(e) => {
                let _ = https.shutdown().await;
                return Err(e.into());
            }
        };
        if let Err(e) = core.first().await {
            let _ = http.shutdown().await;
            let _ = https.shutdown().await;
            return Err(Error::Acme(e));
        }
        let renewal = tokio::spawn(Arc::clone(&core).keep_renewed());
        Ok(RunningSite {
            servers: vec![https, http],
            tls: true,
            acme: Some((core, renewal)),
        })
    }

    /// Answer "will automatic certificates work here?" with **one real issuance**, then clean up. The site is started exactly as configured
    /// (same listeners, same names, same challenge), a certificate is requested from the certificate authority using a **throwaway store**
    /// (nothing is kept, your real account and certificates are untouched), and the site is stopped again. If the configured authority is Let's
    /// Encrypt production it is **replaced by staging**, so this cannot spend production rate limits; any other directory is used as given.
    ///
    /// The outcome is in the returned [`Reachability`]: `issued` on success, or `failure`, whose text names the step that failed (for example the
    /// certificate authority could not reach port 80 on this machine). An `Err` is a problem with the settings or the listeners (an address in
    /// use), not an answer about reachability. Each call creates a new account at the authority; Let's Encrypt staging limits those per address, so
    /// do not call it in a loop.
    pub async fn check_reachable(mut self) -> Result<Reachability> {
        let Some(acme) = self.acme.as_mut() else {
            return Err(Error::Settings(
                "`check_reachable` needs automatic certificates: add `.acme(Acme::new(\"you@example.org\"))` (or `--acme you@example.org`) to the site first."
                    .into(),
            ));
        };
        if acme.directory == acme::LETS_ENCRYPT_PRODUCTION {
            acme.directory = acme::LETS_ENCRYPT_STAGING.to_owned();
        }
        let scratch = std::env::temp_dir().join(format!(
            "webservant-check-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        acme.store = Some(scratch.clone());
        let directory = acme.directory.clone();
        let mut names = vec![self.name.to_ascii_lowercase()];
        names.extend(acme.extra_names.iter().map(|n| n.to_ascii_lowercase()));

        let started = self.start().await;
        let result = match started {
            Ok(site) => {
                let issued = site.certificates().and_then(|c| c.status().cert);
                let stopped = site.shutdown().await;
                stopped.map(|()| Reachability {
                    names,
                    directory,
                    issued,
                    failure: None,
                })
            }
            Err(Error::Acme(e)) => Ok(Reachability {
                names,
                directory,
                issued: None,
                failure: Some(e.0),
            }),
            Err(other) => Err(other),
        };
        let _ = std::fs::remove_dir_all(&scratch);
        result
    }

    /// Start serving and run until Ctrl-C, then finish the requests in flight.
    pub async fn serve(self) -> Result<()> {
        let site = self.start().await?;
        shutdown_signal().await;
        site.shutdown().await
    }
}

#[derive(Clone)]
struct TlsSink(Arc<dyn Fn(&TlsEvent) + Send + Sync>);

impl std::fmt::Debug for TlsSink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TlsSink")
    }
}

impl httpant::server::TlsAudit for TlsSink {
    fn event(&self, event: &TlsEvent) {
        (self.0)(event);
    }
}

fn acceptor(sink: &Option<TlsSink>, source: impl httpant::server::CertSource) -> TlsAcceptor {
    let acceptor = TlsAcceptor::new(source);
    match sink {
        Some(s) => acceptor.audit(s.clone()),
        None => acceptor,
    }
}

/// Completes when the process is asked to stop: Ctrl-C everywhere, and also `SIGTERM` on Unix (what `systemctl stop` and `docker stop` send) or
/// console close and system shutdown on Windows. A program that serves with [`Site::start`] can await this itself.
pub async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(windows)]
    {
        use tokio::signal::windows::{ctrl_close, ctrl_shutdown};
        match (ctrl_close(), ctrl_shutdown()) {
            (Ok(mut close), Ok(mut shutdown)) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = close.recv() => {}
                    _ = shutdown.recv() => {}
                }
            }
            _ => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// An address must be `host:port` with a port that fits. Without this a typo such as `8081` or `127.0.0.1:99999` reaches the socket layer and comes
/// back as "address in use" advice that does not apply.
fn check_address(what: &str, value: &str) -> Result<()> {
    use std::net::ToSocketAddrs;
    if value.parse::<std::net::SocketAddr>().is_ok()
        || (value.contains(':') && value.to_socket_addrs().is_ok())
    {
        return Ok(());
    }
    Err(Error::Settings(format!(
        "`{what}` is `{value}`, which is not an address: write the host, a colon and the port, for example `127.0.0.1:8080` (this computer only) or `0.0.0.0:8080` (every address), with a port from 0 to 65535."
    )))
}

fn default_store() -> Option<PathBuf> {
    default_store_in(
        cfg!(windows),
        std::env::var_os("LOCALAPPDATA"),
        std::env::var_os("XDG_DATA_HOME"),
        std::env::var_os("HOME"),
    )
}

/// The default store for the given platform from the values of `LOCALAPPDATA`, `XDG_DATA_HOME` and `HOME` (so a test needs no real environment).
fn default_store_in(
    windows: bool,
    local_app_data: Option<std::ffi::OsString>,
    xdg_data_home: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> Option<PathBuf> {
    let base = if windows {
        local_app_data.map(PathBuf::from)
    } else {
        xdg_data_home
            .map(PathBuf::from)
            .or_else(|| home.map(|h| Path::new(&h).join(".local").join("share")))
    };
    base.map(|b| b.join("webservant"))
}

fn load_pem(cert: &Path, key: &Path) -> Result<ServerCert> {
    let read = |p: &Path| {
        std::fs::read(p).map_err(|e| Error::Certificate {
            path: Some(p.to_owned()),
            reason: e.kind().to_string(),
        })
    };
    let (chain, key_pem) = (read(cert)?, read(key)?);
    ServerCert::from_pem(&chain, &key_pem).map_err(|e| Error::Certificate {
        path: None,
        reason: e.to_string(),
    })
}

/// The answer of [`Site::check_reachable`].
#[derive(Debug, Clone)]
pub struct Reachability {
    /// The names the check asked for.
    pub names: Vec<String>,
    /// The ACME directory it asked (staging unless another was configured).
    pub directory: String,
    /// The certificate it got, on success. It was thrown away.
    pub issued: Option<CertInfo>,
    /// Why it failed, in a sentence that names the step and what to do.
    pub failure: Option<String>,
}

impl Reachability {
    /// Did the certificate authority issue a certificate?
    pub fn is_reachable(&self) -> bool {
        self.issued.is_some()
    }
}

/// The certificate in service, for a site with automatic certificates.
#[derive(Clone)]
pub struct Certificates(Arc<acme::Core>);

impl Certificates {
    /// Names, the certificate's dates and issuer, and how the last attempt ended.
    pub fn status(&self) -> CertificateStatus {
        self.0.status()
    }

    /// Get a new certificate now. If it fails the current one stays in service.
    pub async fn renew_now(&self) -> Result<()> {
        self.0.renew().await.map_err(Error::Acme)
    }
}

/// A site that is listening.
pub struct RunningSite {
    servers: Vec<RunningServer>,
    tls: bool,
    acme: Option<(Arc<acme::Core>, tokio::task::JoinHandle<()>)>,
}

impl std::fmt::Debug for RunningSite {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RunningSite")
            .field("addr", &self.addr())
            .field("tls", &self.tls)
            .finish()
    }
}

impl RunningSite {
    /// The address actually bound for the site itself (HTTPS if there is TLS), useful with port 0.
    pub fn addr(&self) -> std::net::SocketAddr {
        self.servers[0].addr()
    }

    /// With automatic certificates, the address of the plain-HTTP listener (challenge and redirect).
    pub fn http_addr(&self) -> Option<std::net::SocketAddr> {
        self.acme
            .as_ref()
            .and_then(|_| self.servers.get(1))
            .map(RunningServer::addr)
    }

    /// `https://addr/` or `http://addr/`.
    pub fn url(&self) -> String {
        format!(
            "{}://{}/",
            if self.tls { "https" } else { "http" },
            self.addr()
        )
    }

    /// The certificate handle, when the site has automatic certificates.
    pub fn certificates(&self) -> Option<Certificates> {
        self.acme.as_ref().map(|(c, _)| Certificates(Arc::clone(c)))
    }

    /// What the HTTPS listener **actually presents** for `server_name`, read back over a real handshake (nothing is sent after it, and the
    /// certificate is not validated: this reports what is served, including an expired or self-signed certificate). Unlike
    /// [`Certificates::status`], which says what we put in service, this is the proof. A name the site does not hold is refused by the
    /// listener, so this returns an error for it.
    pub async fn served_certificate(&self, server_name: &str) -> Result<ServedCert> {
        if !self.tls {
            return Err(Error::ReadBack(
                "this site is not serving HTTPS, so there is no certificate to read back".into(),
            ));
        }
        let mut addr = self.addr();
        if addr.ip().is_unspecified() {
            addr.set_ip(if addr.is_ipv4() {
                std::net::Ipv4Addr::LOCALHOST.into()
            } else {
                std::net::Ipv6Addr::LOCALHOST.into()
            });
        }
        httpant::server::read_back(addr, server_name, Duration::from_secs(10))
            .await
            .map_err(|e| Error::ReadBack(e.to_string()))
    }

    /// Stop accepting and wait for requests in flight (HTTPAnt's grace period applies).
    pub async fn shutdown(self) -> Result<()> {
        if let Some((_, task)) = &self.acme {
            task.abort();
        }
        let mut first_error = None;
        for s in self.servers {
            if let Err(e) = s.shutdown().await {
                first_error.get_or_insert(e);
            }
        }
        match first_error {
            Some(e) => Err(e.into()),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_store_is_a_webservant_folder_under_the_users_data_folder() {
        let p = default_store().expect("this box has a data folder");
        assert!(p.ends_with("webservant"), "{p:?}");
        assert!(p.components().count() > 1, "{p:?}");
    }

    fn s(v: &str) -> Option<std::ffi::OsString> {
        Some(v.into())
    }

    #[test]
    fn the_store_is_under_localappdata_on_windows_and_ignores_the_unix_variables() {
        assert_eq!(
            default_store_in(true, s("L"), s("X"), s("H")),
            Some(Path::new("L").join("webservant"))
        );
        assert_eq!(default_store_in(true, None, s("X"), s("H")), None);
    }

    #[test]
    fn the_store_is_under_xdg_data_home_then_home_on_unix_and_ignores_localappdata() {
        assert_eq!(
            default_store_in(false, s("L"), s("X"), s("H")),
            Some(Path::new("X").join("webservant"))
        );
        assert_eq!(
            default_store_in(false, s("L"), None, s("H")),
            Some(
                Path::new("H")
                    .join(".local")
                    .join("share")
                    .join("webservant")
            )
        );
        assert_eq!(default_store_in(false, s("L"), None, None), None);
    }

    #[test]
    fn a_tls_sink_prints_its_name_and_nothing_it_holds() {
        let sink = TlsSink(Arc::new(|_| {}));
        assert_eq!(format!("{sink:?}"), "TlsSink");
    }
}

/// README claims 77 and 78, the handler half: `Site` has no route, handler or middleware API (it serves a folder and proxies; the README says
/// routes, computed headers and access checks belong in the proxied application). Each name below was guessed by a reader in trial run 5a and
/// does not exist; `E0599` is "no method named", so a block does not go green for some other compile error. A method added under one of these names
/// turns the matching block red. The last block is the control: it compiles, so the compile_fail blocks are not failing for a broken setup.
///
/// ```compile_fail,E0599
/// webservant::Site::new("x").route("/a", "b");
/// ```
///
/// ```compile_fail,E0599
/// webservant::Site::new("x").handler("/a", "b");
/// ```
///
/// ```compile_fail,E0599
/// webservant::Site::new("x").middleware("/a", "b");
/// ```
///
/// ```compile_fail,E0599
/// webservant::Site::new("x").layer("/a", "b");
/// ```
///
/// ```compile_fail,E0599
/// webservant::Site::new("x").fallback("/a", "b");
/// ```
///
/// ```compile_fail,E0599
/// webservant::Site::new("x").service("/a", "b");
/// ```
///
/// ```
/// webservant::Site::new("x").files(".");
/// ```
#[cfg(doctest)]
#[allow(dead_code)]
struct NoHandlerApi;
