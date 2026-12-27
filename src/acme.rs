// SPDX-License-Identifier: MIT OR Apache-2.0
//! Automatic certificates (ACME, RFC 8555). The protocol is `instant-acme`'s, behind our own small [`AcmeClient`] trait so it can be replaced and
//! so tests can use a fake CA; everything around it is ours: what to ask for, answering the challenges, the store, renewal and its failures.
//!
//! HTTPAnt serves the connections. It is handed our certificate source as its `CertSource` (asked on every handshake, so a renewed certificate serves
//! the next connection) and [`Challenges`] as its HTTP-01 responder.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use httpant::BoxFuture;
use httpant::server::{CertSource, CertSourceError, ChallengeResponder, ServerCert};
use instant_acme::{
    Account, AccountCredentials, AuthorizationStatus, ChallengeType, Identifier, NewAccount,
    NewOrder, OrderStatus, RetryPolicy,
};

/// The Let's Encrypt production directory. Used only when the person did not choose staging or another CA.
pub const LETS_ENCRYPT_PRODUCTION: &str = "https://acme-v02.api.letsencrypt.org/directory";
/// The Let's Encrypt staging directory: certificates it issues are not trusted by browsers, and its limits are generous. The documented first run.
pub const LETS_ENCRYPT_STAGING: &str = "https://acme-staging-v02.api.letsencrypt.org/directory";

/// Which challenge to answer. Only HTTP-01 exists in this version: it needs port 80 reachable from the internet. (TLS-ALPN-01 and DNS-01 are
/// deliberately not offered in this version.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ChallengeKind {
    /// Answer on port 80 (`/.well-known/acme-challenge/<token>`).
    Http01,
}

/// A certificate request failed. The text says which step and what to do.
#[derive(Debug, Clone)]
pub struct AcmeError(pub String);

impl fmt::Display for AcmeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for AcmeError {}

/// A certificate chain and its private key, as PEM. `Debug` shows neither.
pub struct Issued {
    /// The chain, leaf first.
    pub chain_pem: String,
    /// The private key.
    pub key_pem: String,
}

impl fmt::Debug for Issued {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Issued { chain_pem: <pem>, key_pem: <redacted> }")
    }
}

/// The protocol layer: ask a certificate authority for a certificate for `names`, answering challenges through `challenges`. Implemented over
/// `instant-acme` here; a fake CA implements it in tests.
pub trait AcmeClient: Send + Sync + 'static {
    /// Obtain one certificate covering every name in `names`.
    fn obtain<'a>(
        &'a self,
        names: &'a [String],
        challenges: &'a Challenges,
        kind: ChallengeKind,
    ) -> BoxFuture<'a, Result<Issued, AcmeError>>;
}

/// The challenge answers that are pending right now. Shared between the issuer (which adds and removes) and the listeners (which read).
#[derive(Default)]
pub struct Challenges {
    http: Mutex<HashMap<String, String>>,
}

impl fmt::Debug for Challenges {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Challenges { .. }")
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Challenges {
    /// Answer `token` with this key authorization until [`Challenges::clear_http`].
    pub fn put_http(&self, token: &str, key_authorization: &str) {
        lock(&self.http).insert(token.to_owned(), key_authorization.to_owned());
    }
    /// Stop answering `token`.
    pub fn clear_http(&self, token: &str) {
        lock(&self.http).remove(token);
    }
}

/// HTTPAnt asks this for an HTTP-01 token.
#[derive(Clone, Debug)]
pub(crate) struct HttpResponder(pub(crate) Arc<Challenges>);

impl ChallengeResponder for HttpResponder {
    fn key_authorization<'a>(&'a self, token: &'a str) -> BoxFuture<'a, Option<String>> {
        let found = lock(&self.0.http).get(token).cloned();
        Box::pin(async move { found })
    }
}

/// HTTPAnt's certificate source: the issued certificate for the names we hold.
/// A name we do not hold, and a client that sends no name, are refused: never another site's certificate.
#[derive(Clone)]
pub(crate) struct AcmeCerts {
    served: Arc<RwLock<HashMap<String, Arc<ServerCert>>>>,
}

impl AcmeCerts {
    fn new() -> Self {
        Self {
            served: Arc::default(),
        }
    }
    fn install(&self, names: &[String], cert: ServerCert) {
        let cert = Arc::new(cert);
        let mut map = self.served.write().unwrap_or_else(|e| e.into_inner());
        map.clear();
        for n in names {
            map.insert(n.to_ascii_lowercase(), Arc::clone(&cert));
        }
    }
}

impl CertSource for AcmeCerts {
    fn cert_for<'a>(
        &'a self,
        server_name: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<Arc<ServerCert>>, CertSourceError>> {
        let found = server_name.and_then(|n| {
            self.served
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .get(&n.to_ascii_lowercase())
                .cloned()
        });
        Box::pin(async move { Ok(found) })
    }
}

/// What a certificate says about itself.
#[derive(Debug, Clone)]
pub struct CertInfo {
    /// Start of validity, seconds since the epoch.
    pub not_before: i64,
    /// End of validity, seconds since the epoch.
    pub not_after: i64,
    /// The issuer's common name (or its full name if it has none).
    pub issuer: String,
}

impl CertInfo {
    /// Read the first certificate in a PEM chain.
    pub fn from_chain_pem(chain_pem: &str) -> Result<Self, AcmeError> {
        let pem = x509_parser::pem::Pem::iter_from_buffer(chain_pem.as_bytes())
            .next()
            .ok_or_else(|| AcmeError("the certificate chain holds no certificate".into()))?
            .map_err(|e| AcmeError(format!("the certificate chain is not valid PEM: {e}")))?;
        let (_, cert) = x509_parser::parse_x509_certificate(&pem.contents)
            .map_err(|e| AcmeError(format!("the certificate cannot be read: {e}")))?;
        let issuer = cert
            .issuer()
            .iter_common_name()
            .next()
            .and_then(|cn| cn.as_str().ok())
            .map_or_else(|| cert.issuer().to_string(), str::to_owned);
        Ok(Self {
            not_before: cert.validity().not_before.timestamp(),
            not_after: cert.validity().not_after.timestamp(),
            issuer,
        })
    }

    /// Renewal is due when a third of the lifetime or less is left (30 days of a 90-day certificate). Read from the certificate, never a constant,
    /// so shorter lifetimes work without a change.
    pub fn due(&self, now: i64) -> bool {
        let lifetime = (self.not_after - self.not_before).max(0);
        now >= self.not_after - lifetime / 3
    }

    /// Whether the certificate is still valid at `now` (seconds since the epoch): its last second is not yet past.
    pub(crate) fn valid_at(&self, now: i64) -> bool {
        self.not_after > now
    }

    /// The end of validity as a `SystemTime`.
    pub fn not_after_time(&self) -> SystemTime {
        if self.not_after >= 0 {
            UNIX_EPOCH + Duration::from_secs(self.not_after as u64)
        } else {
            UNIX_EPOCH
        }
    }
}

fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

// ---------------------------------------------------------------------------------------------------------------------------------------
// The store
// ---------------------------------------------------------------------------------------------------------------------------------------

/// Where the account and the certificate live (they include private keys). Files are written atomically, mode 0600 on Unix. The store
/// directory itself is made private before the first write: mode 0700 on Unix; on Windows its inherited permissions are removed and only the
/// current user is granted access (`icacls`), whatever the location. If that cannot be done nothing is written (a private key is never put
/// somewhere other users can read it).
///
/// With a [`SecretBackend`] the two private keys (the account's and the certificate's) go into a SecretAnt store instead of files; the
/// certificate chain and the list of names are public and stay in the directory.
#[derive(Debug, Clone)]
pub(crate) struct Store {
    dir: PathBuf,
    private: Arc<Mutex<bool>>,
    secrets: Option<SecretBackend>,
}

/// How to open the SecretAnt store that holds the keys.
#[derive(Clone)]
pub enum SecretUnlock {
    /// The store's passphrase.
    Passphrase(String),
    /// The operating system, as the same user on the same machine (Windows always; macOS and Linux need SecretAnt's `os-keystore`).
    Os,
}

impl std::fmt::Debug for SecretUnlock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Passphrase(_) => f.write_str("Passphrase(<redacted>)"),
            Self::Os => f.write_str("Os"),
        }
    }
}

/// A SecretAnt store file and what opens it. The file must exist already (made with `secretant`); this program never creates one.
#[derive(Debug, Clone)]
pub(crate) struct SecretBackend {
    pub(crate) path: PathBuf,
    pub(crate) unlock: SecretUnlock,
}

/// A second open handle sees the file as of its open, so a write can find the file changed: open again and repeat, a few times.
const SECRET_TRIES: usize = 4;

impl SecretBackend {
    fn open(&self) -> Result<secretant::FileStore, AcmeError> {
        let pass;
        let unlock = match &self.unlock {
            SecretUnlock::Passphrase(p) => {
                pass = secretant::SecretValue::from_string(p.clone());
                secretant::Unlock::Passphrase(&pass)
            }
            SecretUnlock::Os => secretant::Unlock::Os,
        };
        secretant::FileStore::open_with(&self.path, unlock).map_err(|e| self.fail("open", &e))
    }

    /// Only SecretAnt's own error text, which never carries a name, a value or file text.
    fn fail(&self, what: &str, e: &secretant::StoreError) -> AcmeError {
        AcmeError(format!(
            "cannot {what} the secret store `{}`: {e}. The file must already exist (make it with the `secretant` command line) and be opened with its passphrase or the OS wrap.",
            self.path.display()
        ))
    }

    fn get(&self, name: &str) -> Result<Option<Vec<u8>>, AcmeError> {
        let store = self.open()?;
        match secretant::Store::get(&store, name) {
            Ok(v) => Ok(Some(v.expose().to_vec())),
            Err(secretant::StoreError::NotFound) => Ok(None),
            Err(e) => Err(self.fail("read", &e)),
        }
    }

    fn put(&self, name: &str, value: &[u8]) -> Result<(), AcmeError> {
        self.put_with(name, value, |_| ())
    }

    /// `between(n)` runs after attempt `n` opened the store and before it writes (tests change the file there).
    fn put_with(
        &self,
        name: &str,
        value: &[u8],
        mut between: impl FnMut(usize),
    ) -> Result<(), AcmeError> {
        let mut last = None;
        for attempt in 0..SECRET_TRIES {
            let mut store = self.open()?;
            between(attempt);
            match secretant::Store::put(
                &mut store,
                name,
                secretant::SecretValue::new(value.to_vec()),
                Default::default(),
            ) {
                Ok(_) => return Ok(()),
                Err(secretant::StoreError::Changed) => last = Some(secretant::StoreError::Changed),
                Err(e) => return Err(self.fail("write to", &e)),
            }
        }
        Err(self.fail("write to", &last.unwrap_or(secretant::StoreError::Changed)))
    }
}

impl Store {
    pub(crate) fn new(dir: impl Into<PathBuf>) -> Self {
        Self {
            dir: dir.into(),
            private: Arc::default(),
            secrets: None,
        }
    }

    /// Keep the account key and the certificate's private key in this SecretAnt store.
    pub(crate) fn with_secrets(mut self, backend: SecretBackend) -> Self {
        self.secrets = Some(backend);
        self
    }

    /// Open the secret store once (if there is one), so a wrong passphrase or a missing file is an error at start, not after issuance.
    pub(crate) fn check_secrets(&self) -> Result<(), AcmeError> {
        match &self.secrets {
            Some(s) => s.open().map(drop),
            None => Ok(()),
        }
    }

    fn secret_name(kind: &str, url: &str) -> String {
        format!("webservant/{kind}/{url}")
    }

    /// Create the store directory and make it private, once per store.
    fn ensure_private(&self) -> Result<(), AcmeError> {
        let mut done = lock(&self.private);
        if *done {
            return Ok(());
        }
        std::fs::create_dir_all(&self.dir).map_err(|e| {
            AcmeError(format!(
                "cannot create the store `{}`: {e}. Choose a directory you can write with `Acme::store(...)`.",
                self.dir.display()
            ))
        })?;
        restrict_dir(&self.dir)?;
        *done = true;
        Ok(())
    }

    fn account_file(&self, directory_url: &str) -> PathBuf {
        // Staging and production accounts are different accounts, so each directory gets its own file.
        let tag: String = directory_url
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.dir.join("accounts").join(format!("{tag}.json"))
    }

    fn cert_dir(&self, directory_url: &str) -> PathBuf {
        let tag: String = directory_url
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        self.dir.join("certs").join(tag)
    }

    pub(crate) fn load_account(&self, url: &str) -> Result<Option<AccountCredentials>, AcmeError> {
        if let Some(s) = &self.secrets {
            return match s.get(&Self::secret_name("account", url))? {
                Some(b) => serde_json::from_slice(&b).map(Some).map_err(|e| {
                    AcmeError(format!(
                        "the account in the secret store is damaged (line {}, column {}).",
                        e.line(),
                        e.column()
                    ))
                }),
                None => Ok(None),
            };
        }
        match std::fs::read(self.account_file(url)) {
            Ok(b) => serde_json::from_slice(&b)
                .map(Some)
                // Only the position: a parser's own message can quote the file, which holds the account's private key.
                .map_err(|e| AcmeError(format!("the stored account file is damaged (line {}, column {}). Delete `{}` to create a new account.", e.line(), e.column(), self.account_file(url).display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(AcmeError(format!("cannot read the stored account: {e}. Check the permissions of `{}`.", self.dir.display()))),
        }
    }

    pub(crate) fn save_account(
        &self,
        url: &str,
        creds: &AccountCredentials,
    ) -> Result<(), AcmeError> {
        let bytes = serde_json::to_vec(creds).map_err(|e| AcmeError(e.to_string()))?;
        if let Some(s) = &self.secrets {
            return s.put(&Self::secret_name("account", url), &bytes);
        }
        self.ensure_private()?;
        write_private(&self.account_file(url), &bytes)
    }

    /// The stored certificate for exactly these names, if there is one.
    pub(crate) fn load_cert(&self, url: &str, names: &[String]) -> Option<Issued> {
        let dir = self.cert_dir(url);
        let stored_names = std::fs::read_to_string(dir.join("names.txt")).ok()?;
        if stored_names.lines().map(str::trim).collect::<Vec<_>>()
            != names.iter().map(String::as_str).collect::<Vec<_>>()
        {
            return None;
        }
        let key_pem = match &self.secrets {
            // An unreadable secret store here means "no stored certificate": the caller then asks for a new one, and the save reports the cause.
            Some(s) => String::from_utf8(s.get(&Self::secret_name("cert-key", url)).ok()??).ok()?,
            None => std::fs::read_to_string(dir.join("key.pem")).ok()?,
        };
        Some(Issued {
            chain_pem: std::fs::read_to_string(dir.join("chain.pem")).ok()?,
            key_pem,
        })
    }

    pub(crate) fn save_cert(
        &self,
        url: &str,
        names: &[String],
        issued: &Issued,
    ) -> Result<(), AcmeError> {
        self.ensure_private()?;
        let dir = self.cert_dir(url);
        match &self.secrets {
            Some(s) => s.put(
                &Self::secret_name("cert-key", url),
                issued.key_pem.as_bytes(),
            )?,
            None => write_private(&dir.join("key.pem"), issued.key_pem.as_bytes())?,
        }
        write_private(&dir.join("chain.pem"), issued.chain_pem.as_bytes())?;
        // Written last: a crash before this leaves a certificate that is not used, never one for the wrong names.
        write_private(&dir.join("names.txt"), names.join("\n").as_bytes())
    }
}

#[cfg(unix)]
fn restrict_dir(dir: &Path) -> Result<(), AcmeError> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| {
        AcmeError(format!(
            "cannot make the store `{}` private: {e}. Choose a directory you own with `Acme::store(...)`.",
            dir.display()
        ))
    })
}

/// The user's SID from `whoami /user /fo csv /nh` output (`"DOMAIN\\user","S-1-5-21-..."`), or `None` if the last field is not a SID.
#[cfg(windows)]
fn sid_from_whoami(text: &str) -> Option<String> {
    text.trim()
        .rsplit(',')
        .next()
        .map(|f| f.trim().trim_matches('"').to_owned())
        .filter(|s| {
            s.starts_with("S-1-")
                && s.bytes()
                    .all(|b| b.is_ascii_digit() || b == b'-' || b == b'S')
        })
}

/// Remove the directory's inherited permissions and grant the current user (by SID, so no name lookup) full control, recursively. Uses the
/// system's own `whoami.exe` and `icacls.exe` by full path, not whatever is first on `PATH`.
#[cfg(windows)]
fn restrict_dir(dir: &Path) -> Result<(), AcmeError> {
    use std::process::Command;
    let fail = |why: String| {
        AcmeError(format!(
            "cannot make the store `{}` private: {why}. Choose a directory only you can use with `Acme::store(...)`, or fix its permissions yourself.",
            dir.display()
        ))
    };
    let system32 = std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("System32");
    let who = Command::new(system32.join("whoami.exe"))
        .args(["/user", "/fo", "csv", "/nh"])
        .output()
        .map_err(|e| fail(format!("cannot run whoami: {e}")))?;
    let text = String::from_utf8_lossy(&who.stdout).into_owned();
    let sid = sid_from_whoami(&text)
        .ok_or_else(|| fail("cannot read the current user's identifier".into()))?;
    let out = Command::new(system32.join("icacls.exe"))
        .arg(dir)
        .args(["/inheritance:r", "/grant:r"])
        .arg(format!("*{sid}:(OI)(CI)F"))
        .arg("/T")
        .arg("/Q")
        .output()
        .map_err(|e| fail(format!("cannot run icacls: {e}")))?;
    if !out.status.success() {
        return Err(fail(format!(
            "icacls failed: {}",
            String::from_utf8_lossy(&out.stdout).trim()
        )));
    }
    // Removing inheritance leaves EXPLICIT entries alone, and some systems create directories with explicit entries for SYSTEM and
    // Administrators (a CI runner did): remove every principal that is not the current user until only the user is left.
    let user = text
        .trim()
        .split(',')
        .next()
        .map(|f| f.trim().trim_matches('"').to_ascii_lowercase())
        .unwrap_or_default();
    let others = || -> Result<Vec<String>, AcmeError> {
        let listing = Command::new(system32.join("icacls.exe"))
            .arg(dir)
            .output()
            .map_err(|e| fail(format!("cannot run icacls: {e}")))?;
        Ok(
            acl_principals(&String::from_utf8_lossy(&listing.stdout), dir)
                .into_iter()
                .filter(|p| !p.eq_ignore_ascii_case(&user) && !p.eq_ignore_ascii_case(&sid))
                .collect(),
        )
    };
    for _ in 0..4 {
        let extra = others()?;
        if extra.is_empty() {
            return Ok(());
        }
        for principal in extra {
            let target = if principal.starts_with("S-1-") {
                format!("*{principal}")
            } else {
                principal
            };
            Command::new(system32.join("icacls.exe"))
                .arg(dir)
                .arg("/remove")
                .arg(&target)
                .args(["/T", "/Q"])
                .output()
                .map_err(|e| fail(format!("cannot run icacls: {e}")))?;
        }
    }
    let left = others()?;
    if left.is_empty() {
        Ok(())
    } else {
        Err(fail(format!(
            "other accounts still have access ({})",
            left.join(", ")
        )))
    }
}

/// The principals in `icacls <dir>` output: lines look like `<path> DOMAIN\user:(OI)(CI)(F)` first and `<spaces>DOMAIN\user:(I)(F)` after,
/// with a summary line last.
#[cfg(windows)]
fn acl_principals(listing: &str, dir: &Path) -> Vec<String> {
    let path = dir.display().to_string();
    listing
        .lines()
        .filter_map(|l| {
            let l = l.trim();
            let l = l.strip_prefix(&path).map_or(l, str::trim);
            let (who, rights) = l.rsplit_once(":(")?;
            rights.contains(')').then(|| who.trim().to_owned())
        })
        .collect()
}

#[cfg(not(any(unix, windows)))]
fn restrict_dir(_dir: &Path) -> Result<(), AcmeError> {
    Ok(())
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), AcmeError> {
    let fail = |e: std::io::Error| {
        AcmeError(format!(
            "cannot write `{}`: {e}. Check that the store directory exists and is writable.",
            path.display()
        ))
    };
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(fail)?;
    }
    let tmp = path.with_extension("tmp");
    {
        use std::io::Write;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp).map_err(fail)?;
        f.write_all(bytes).map_err(fail)?;
        f.sync_all().map_err(fail)?;
    }
    std::fs::rename(&tmp, path).map_err(fail)
}

// ---------------------------------------------------------------------------------------------------------------------------------------
// instant-acme
// ---------------------------------------------------------------------------------------------------------------------------------------

/// [`AcmeClient`] over `instant-acme`.
pub(crate) struct InstantAcme {
    pub(crate) directory_url: String,
    pub(crate) contact: Option<String>,
    pub(crate) root_pem: Option<PathBuf>,
    pub(crate) store: Store,
}

fn api<E: fmt::Display>(step: &str) -> impl FnOnce(E) -> AcmeError + '_ {
    move |e| {
        AcmeError(format!(
            "the certificate authority refused or failed at `{step}`: {e}"
        ))
    }
}

impl InstantAcme {
    async fn account(&self) -> Result<Account, AcmeError> {
        let builder = || match &self.root_pem {
            Some(p) => Account::builder_with_root(p),
            None => Account::builder(),
        };
        if let Some(creds) = self.store.load_account(&self.directory_url)? {
            return builder()
                .map_err(api("start"))?
                .from_credentials(creds)
                .await
                .map_err(api("load account"));
        }
        let mailto = self.contact.as_ref().map(|c| format!("mailto:{c}"));
        let contacts: Vec<&str> = mailto.iter().map(String::as_str).collect();
        let (account, creds) = builder()
            .map_err(api("start"))?
            .create(
                &NewAccount {
                    contact: &contacts,
                    terms_of_service_agreed: true,
                    only_return_existing: false,
                },
                self.directory_url.clone(),
                None,
            )
            .await
            .map_err(api("create account"))?;
        self.store.save_account(&self.directory_url, &creds)?;
        Ok(account)
    }

    async fn run(
        &self,
        names: &[String],
        challenges: &Challenges,
        kind: ChallengeKind,
        cleanup: &mut Vec<Cleanup>,
    ) -> Result<Issued, AcmeError> {
        let account = self.account().await?;
        let ids: Vec<Identifier> = names.iter().map(|n| Identifier::Dns(n.clone())).collect();
        let mut order = account
            .new_order(&NewOrder::new(&ids))
            .await
            .map_err(api("new order"))?;
        let ChallengeKind::Http01 = kind;
        {
            let mut auths = order.authorizations();
            while let Some(next) = auths.next().await {
                let mut authz = next.map_err(api("authorizations"))?;
                match authz.status {
                    AuthorizationStatus::Pending => {}
                    AuthorizationStatus::Valid => continue,
                    other => {
                        return Err(AcmeError(format!(
                            "a name is in state {other:?} at the certificate authority. Wait a while and start again; if it repeats, check the name is spelled right and its DNS points at this machine."
                        )));
                    }
                }
                let mut chal = authz.challenge(ChallengeType::Http01).ok_or_else(|| {
                    AcmeError("the certificate authority did not offer HTTP-01 for this name. Check that the name is a plain host name (wildcards need DNS, which is not supported).".to_owned())
                })?;
                let ka = chal.key_authorization();
                let token = chal.token.clone();
                challenges.put_http(&token, ka.as_str());
                cleanup.push(Cleanup::Http(token));
                chal.set_ready().await.map_err(api("challenge ready"))?;
            }
        }
        let status = order
            .poll_ready(&RetryPolicy::default().timeout(Duration::from_secs(90)))
            .await
            .map_err(|e| self.validation_failed(e))?;
        if status != OrderStatus::Ready {
            return Err(self.validation_failed(format!("order is {status:?}")));
        }
        let key_pem = order.finalize().await.map_err(api("finalize"))?;
        let chain_pem = order
            .poll_certificate(&RetryPolicy::default().timeout(Duration::from_secs(60)))
            .await
            .map_err(api("download certificate"))?;
        Ok(Issued { chain_pem, key_pem })
    }

    fn validation_failed(&self, why: impl fmt::Display) -> AcmeError {
        AcmeError(format!(
            "the certificate authority could not validate the name: {why}. Check that the name's DNS points at this machine and that port 80 is reachable from the internet (HTTP-01 needs it). Try `--staging` first to avoid rate limits while you fix it."
        ))
    }
}

enum Cleanup {
    Http(String),
}

impl AcmeClient for InstantAcme {
    fn obtain<'a>(
        &'a self,
        names: &'a [String],
        challenges: &'a Challenges,
        kind: ChallengeKind,
    ) -> BoxFuture<'a, Result<Issued, AcmeError>> {
        Box::pin(async move {
            let mut cleanup = Vec::new();
            let result = self.run(names, challenges, kind, &mut cleanup).await;
            for c in cleanup {
                match c {
                    Cleanup::Http(t) => challenges.clear_http(&t),
                }
            }
            result
        })
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------------
// The manager: first issuance, renewal, status, events
// ---------------------------------------------------------------------------------------------------------------------------------------

/// What happened, for an audit trail. No key material, ever.
#[derive(Debug, Clone)]
pub enum AcmeEvent {
    /// A stored certificate was loaded at start.
    Loaded { names: Vec<String>, not_after: i64 },
    /// A new certificate was obtained and is being served.
    Issued {
        names: Vec<String>,
        not_after: i64,
        issuer: String,
    },
    /// A renewal failed; the current certificate stays in service and the next try is in `retry_in`.
    RenewalFailed { reason: String, retry_in: Duration },
}

/// Where [`AcmeEvent`]s go.
pub type EventSink = Arc<dyn Fn(&AcmeEvent) + Send + Sync>;
type Sink = EventSink;

/// A snapshot of the certificate in service.
#[derive(Debug, Clone)]
pub struct CertificateStatus {
    /// The names the certificate covers.
    pub names: Vec<String>,
    /// The certificate in service, if any yet.
    pub cert: Option<CertInfo>,
    /// How the last attempt ended (`None` before any attempt).
    pub last_result: Option<Result<(), String>>,
}

pub(crate) struct CoreParams {
    pub(crate) names: Vec<String>,
    pub(crate) kind: ChallengeKind,
    pub(crate) directory_url: String,
    pub(crate) client: Box<dyn AcmeClient>,
    pub(crate) store: Store,
    pub(crate) challenges: Arc<Challenges>,
    pub(crate) sink: Option<Sink>,
    pub(crate) check_every: Duration,
}

pub(crate) struct Core {
    pub(crate) names: Vec<String>,
    pub(crate) kind: ChallengeKind,
    pub(crate) directory_url: String,
    pub(crate) client: Box<dyn AcmeClient>,
    pub(crate) store: Store,
    pub(crate) challenges: Arc<Challenges>,
    pub(crate) certs: AcmeCerts,
    pub(crate) sink: Option<Sink>,
    pub(crate) check_every: Duration,
    state: Mutex<CertificateStatus>,
}

impl Core {
    pub(crate) fn new(p: CoreParams) -> Arc<Self> {
        let CoreParams {
            names,
            kind,
            directory_url,
            client,
            store,
            challenges,
            sink,
            check_every,
        } = p;
        let certs = AcmeCerts::new();
        let state = Mutex::new(CertificateStatus {
            names: names.clone(),
            cert: None,
            last_result: None,
        });
        Arc::new(Self {
            names,
            kind,
            directory_url,
            client,
            store,
            challenges,
            certs,
            sink,
            check_every,
            state,
        })
    }

    pub(crate) fn certs(&self) -> AcmeCerts {
        self.certs.clone()
    }

    fn emit(&self, e: AcmeEvent) {
        if let Some(s) = &self.sink {
            s(&e);
        }
    }

    pub(crate) fn status(&self) -> CertificateStatus {
        lock(&self.state).clone()
    }

    fn put_in_service(&self, issued: &Issued) -> Result<CertInfo, AcmeError> {
        let info = CertInfo::from_chain_pem(&issued.chain_pem)?;
        let cert = ServerCert::from_pem(issued.chain_pem.as_bytes(), issued.key_pem.as_bytes())
            .map_err(|e| AcmeError(format!("the certificate we were given is unusable: {e}")))?;
        self.certs.install(&self.names, cert);
        lock(&self.state).cert = Some(info.clone());
        Ok(info)
    }

    /// At start: use the stored certificate if it is still good, else obtain one. Returns when a certificate is in service.
    pub(crate) async fn first(&self) -> Result<(), AcmeError> {
        if let Some(stored) = self.store.load_cert(&self.directory_url, &self.names)
            && let Ok(info) = self.put_in_service(&stored)
        {
            self.emit(AcmeEvent::Loaded {
                names: self.names.clone(),
                not_after: info.not_after,
            });
            if !info.due(now_secs()) {
                return Ok(());
            }
            // Due or past due: keep serving it and try to renew; if that fails and it has not expired, carry on with it.
            return match self.renew().await {
                Ok(()) => Ok(()),
                Err(e) if info.valid_at(now_secs()) => {
                    self.emit(AcmeEvent::RenewalFailed {
                        reason: e.to_string(),
                        retry_in: self.check_every,
                    });
                    Ok(())
                }
                Err(e) => Err(e),
            };
        }
        self.renew().await
    }

    /// Obtain a certificate now. On failure the certificate in service (if any) stays in service.
    pub(crate) async fn renew(&self) -> Result<(), AcmeError> {
        let result: Result<CertInfo, AcmeError> = async {
            let issued = self
                .client
                .obtain(&self.names, &self.challenges, self.kind)
                .await?;
            let info = self.put_in_service(&issued)?;
            self.store
                .save_cert(&self.directory_url, &self.names, &issued)?;
            Ok(info)
        }
        .await;
        match result {
            Ok(info) => {
                lock(&self.state).last_result = Some(Ok(()));
                self.emit(AcmeEvent::Issued {
                    names: self.names.clone(),
                    not_after: info.not_after,
                    issuer: info.issuer,
                });
                Ok(())
            }
            Err(e) => {
                lock(&self.state).last_result = Some(Err(e.to_string()));
                Err(e)
            }
        }
    }

    /// The renewal loop: wake every `check_every`; renew when due; on failure back off (a minute, doubling to an hour) and never stop.
    pub(crate) async fn keep_renewed(self: Arc<Self>) {
        let mut wait = self.check_every;
        loop {
            tokio::time::sleep(wait).await;
            let due = lock(&self.state)
                .cert
                .as_ref()
                .is_none_or(|c| c.due(now_secs()));
            if !due {
                wait = self.check_every;
                continue;
            }
            match self.renew().await {
                Ok(()) => wait = self.check_every,
                Err(e) => {
                    let current = if wait == self.check_every {
                        Duration::from_secs(60).min(self.check_every)
                    } else {
                        (wait * 2)
                            .min(Duration::from_secs(3600))
                            .max(Duration::from_secs(1))
                    };
                    wait = current;
                    self.emit(AcmeEvent::RenewalFailed {
                        reason: e.to_string(),
                        retry_in: wait,
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod secret_tests {
    use super::*;
    use secretant::{FileStore, SecretValue, Store as _};

    fn pass() -> String {
        ["canary", "pass", "7f3a"].join("-")
    }
    fn key_body() -> String {
        ["CANARY", "KEY", "BODY0123"].concat()
    }

    fn backend() -> (tempfile::TempDir, SecretBackend) {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("s.secrets");
        FileStore::create_with_params(
            &path,
            &SecretValue::from_string(pass()),
            secretant::KdfParams {
                m_kib: 8,
                t: 1,
                p: 1,
            },
        )
        .unwrap();
        let b = SecretBackend {
            path,
            unlock: SecretUnlock::Passphrase(pass()),
        };
        (tmp, b)
    }

    fn other_writer(b: &SecretBackend) {
        let mut s = b.open().unwrap();
        s.put(
            "other",
            SecretValue::from_string("x".into()),
            Default::default(),
        )
        .unwrap();
    }

    #[test]
    fn put_reopens_and_retries_when_the_file_changed() {
        let (_t, b) = backend();
        let mut changed = 0;
        b.put_with("k", b"value", |n| {
            if n < 2 {
                other_writer(&b);
                changed += 1;
            }
        })
        .unwrap();
        assert_eq!(changed, 2, "two attempts were interrupted, the third wrote");
        assert_eq!(b.get("k").unwrap().unwrap(), b"value");
        assert!(
            b.get("other").unwrap().is_some(),
            "the other writer's entry survived the retries"
        );
    }

    #[test]
    fn put_gives_up_after_a_bounded_number_of_tries() {
        let (_t, b) = backend();
        let mut opens = 0;
        let err = b
            .put_with("k", b"value", |_| {
                other_writer(&b);
                opens += 1;
            })
            .unwrap_err();
        assert_eq!(opens, SECRET_TRIES);
        assert!(err.0.contains("changed"), "{}", err.0);
        assert_eq!(b.get("k").unwrap(), None, "nothing half-written");
    }

    #[test]
    fn a_wrong_passphrase_error_names_no_secret() {
        let (_t, mut b) = backend();
        let wrong = ["wrong", "pass", "91bd"].join("-");
        let wrong = wrong.as_str();
        b.unlock = SecretUnlock::Passphrase(wrong.into());
        let err = b.get("k").unwrap_err().0;
        // Control: the check below does find the canary when it is there.
        assert!(format!("x {wrong} y").contains(wrong));
        assert!(!err.contains(wrong) && !err.contains(&pass()), "{err}");
        assert!(
            !format!("{b:?}").contains(wrong),
            "Debug redacts the passphrase"
        );
    }

    #[test]
    fn a_stored_key_is_never_in_an_error_or_debug_text() {
        let (_t, b) = backend();
        let key = format!(
            "{} {}\n{}\n{} {}\n",
            "-----BEGIN",
            "PRIVATE KEY-----",
            key_body(),
            "-----END",
            "PRIVATE KEY-----"
        );
        let key = key.as_str();
        let store = Store::new(_t.path().join("dir")).with_secrets(b.clone());
        let issued = Issued {
            chain_pem: "chain".into(),
            key_pem: key.into(),
        };
        store
            .save_cert("https://ca.test/dir", &["a.test".into()], &issued)
            .unwrap();
        // Control: the key really is in the secret store and not in the files.
        assert_eq!(
            b.get(&Store::secret_name("cert-key", "https://ca.test/dir"))
                .unwrap()
                .unwrap(),
            key.as_bytes()
        );
        assert!(
            !_t.path()
                .join("dir")
                .join("certs")
                .read_dir()
                .unwrap()
                .any(|d| {
                    let d = d.unwrap().path();
                    d.join("key.pem").exists()
                })
        );
        let got = store
            .load_cert("https://ca.test/dir", &["a.test".into()])
            .unwrap();
        assert_eq!(got.key_pem, key);
        // An error from a store that cannot be opened.
        let mut bad = b.clone();
        bad.path = _t.path().join("missing.secrets");
        let err = Store::new(_t.path().join("d2"))
            .with_secrets(bad.clone())
            .save_cert("u", &["a.test".into()], &issued)
            .unwrap_err()
            .0;
        for text in [
            err,
            format!("{bad:?}"),
            format!("{store:?}"),
            format!("{issued:?}"),
        ] {
            assert!(!text.contains(&key_body()), "{text}");
        }
        // Control: the scan finds the canary in text that holds the key.
        assert!(key.contains(&key_body()));
    }

    /// An account as the CA library writes it; built at run time so no key-shaped literal is committed.
    fn account() -> AccountCredentials {
        let der = ["AQID", "BAUG", "Bw"].concat();
        serde_json::from_str(&format!(
            "{{\"id\":\"https://ca.test/acct/1\",\"{}\":\"{der}\",\"directory\":null}}",
            ["key", "pkcs8"].join("_")
        ))
        .unwrap()
    }

    #[test]
    fn the_unlock_debug_text_is_redacted() {
        assert_eq!(
            format!("{:?}", SecretUnlock::Passphrase(pass())),
            "Passphrase(<redacted>)"
        );
        assert_eq!(format!("{:?}", SecretUnlock::Os), "Os");
    }

    #[test]
    fn an_account_goes_into_the_secret_store_and_comes_back() {
        let (t, b) = backend();
        let dir = t.path().join("dir");
        let store = Store::new(&dir).with_secrets(b.clone());
        let url = "https://ca.test/dir";
        // Control: nothing stored yet reads as no account (a missing entry is not an error).
        assert!(store.load_account(url).unwrap().is_none());
        store.save_account(url, &account()).unwrap();
        let got = store
            .load_account(url)
            .unwrap()
            .expect("the account was stored");
        assert_eq!(
            serde_json::to_string(&got).unwrap(),
            serde_json::to_string(&account()).unwrap()
        );
        // It is in the secret store, under the account's name, and no account file was written.
        assert!(
            b.get(&Store::secret_name("account", url))
                .unwrap()
                .is_some()
        );
        assert!(!dir.exists(), "no store directory is needed for the keys");
        // A damaged entry is an error that quotes nothing of it.
        b.put(&Store::secret_name("account", url), b"{CANARYACCOUNTBODY")
            .unwrap();
        let err = store.load_account(url).err().expect("damaged").0;
        assert!(err.contains("damaged"), "{err}");
        assert!(!err.contains("CANARYACCOUNTBODY"), "{err}");
    }

    #[test]
    fn a_file_backed_account_is_none_when_missing_and_an_error_when_unreadable() {
        let t = tempfile::tempdir().unwrap();
        let store = Store::new(t.path().join("dir"));
        let url = "https://ca.test/dir";
        assert!(
            store.load_account(url).unwrap().is_none(),
            "missing is not an error"
        );
        // The account's path is a directory: reading it fails for a reason other than "not found".
        std::fs::create_dir_all(store.account_file(url)).unwrap();
        let err = store.load_account(url).err().expect("unreadable").0;
        assert!(err.contains("cannot read the stored account"), "{err}");
    }
}

#[cfg(test)]
mod small_tests {
    use super::*;
    use futures_util::FutureExt;

    #[test]
    fn debug_shows_the_fixed_text_and_never_the_key() {
        let issued = Issued {
            chain_pem: "CHAIN-CANARY".into(),
            key_pem: "KEY-CANARY".into(),
        };
        assert_eq!(
            format!("{issued:?}"),
            "Issued { chain_pem: <pem>, key_pem: <redacted> }"
        );
        let c = Challenges::default();
        c.put_http("tok", "TOKEN-CANARY");
        assert_eq!(format!("{c:?}"), "Challenges { .. }");
    }

    #[test]
    fn a_challenge_is_answered_until_it_is_cleared() {
        let c = Arc::new(Challenges::default());
        let r = HttpResponder(Arc::clone(&c));
        let ask = |t: &str| r.key_authorization(t).now_or_never().unwrap();
        assert_eq!(ask("tok"), None);
        c.put_http("tok", "tok.thumb");
        assert_eq!(ask("tok").as_deref(), Some("tok.thumb"));
        assert_eq!(ask("other"), None);
        c.clear_http("tok");
        assert_eq!(ask("tok"), None);
    }

    #[test]
    fn the_end_of_validity_is_read_as_a_time() {
        let at = |n: i64| {
            CertInfo {
                not_before: 0,
                not_after: n,
                issuer: String::new(),
            }
            .not_after_time()
        };
        assert_eq!(at(1_000), UNIX_EPOCH + Duration::from_secs(1_000));
        assert_eq!(at(0), UNIX_EPOCH);
        assert_eq!(at(-5), UNIX_EPOCH);
    }

    #[test]
    fn a_certificate_is_valid_until_its_end_second() {
        let c = CertInfo {
            not_before: 0,
            not_after: 1_000,
            issuer: String::new(),
        };
        assert!(c.valid_at(999));
        assert!(
            !c.valid_at(1_000),
            "at the end second it is no longer valid"
        );
        assert!(!c.valid_at(1_001));
    }

    #[cfg(windows)]
    #[test]
    fn only_a_sid_is_read_from_the_whoami_output() {
        assert_eq!(
            sid_from_whoami("\"PC\\me\",\"S-1-5-21-1-2-3-1001\"\r\n").as_deref(),
            Some("S-1-5-21-1-2-3-1001")
        );
        // Digits and dashes alone are not a SID; nor is a SID-looking prefix with other characters after it.
        assert_eq!(sid_from_whoami("\"PC\\me\",\"1234-5\""), None);
        assert_eq!(sid_from_whoami("\"PC\\me\",\"S-1-5-x\""), None);
        assert_eq!(sid_from_whoami(""), None);
    }
}

#[cfg(test)]
mod core_tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// A certificate authority that issues self-signed certificates of a chosen age and lifetime, and can be told to fail.
    struct Ca {
        calls: AtomicUsize,
        fail: AtomicBool,
        age_days: i64,
        lifetime_days: i64,
    }

    impl Ca {
        fn new(age_days: i64, lifetime_days: i64, fail: bool) -> Arc<Self> {
            Arc::new(Self {
                calls: AtomicUsize::new(0),
                fail: AtomicBool::new(fail),
                age_days,
                lifetime_days,
            })
        }
        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    fn issue(names: &[String], age_days: i64, lifetime_days: i64) -> Issued {
        let mut params = rcgen::CertificateParams::new(names.to_vec()).unwrap();
        let now = time::OffsetDateTime::now_utc();
        params.not_before = now - time::Duration::days(age_days);
        params.not_after = params.not_before + time::Duration::days(lifetime_days);
        let key = rcgen::KeyPair::generate().unwrap();
        let cert = params.self_signed(&key).unwrap();
        Issued {
            chain_pem: cert.pem(),
            key_pem: key.serialize_pem(),
        }
    }

    struct Handle(Arc<Ca>);

    impl AcmeClient for Handle {
        fn obtain<'a>(
            &'a self,
            names: &'a [String],
            _c: &'a Challenges,
            _k: ChallengeKind,
        ) -> BoxFuture<'a, Result<Issued, AcmeError>> {
            Box::pin(async move {
                self.0.calls.fetch_add(1, Ordering::SeqCst);
                if self.0.fail.load(Ordering::SeqCst) {
                    return Err(AcmeError("the test authority is down".into()));
                }
                Ok(issue(names, self.0.age_days, self.0.lifetime_days))
            })
        }
    }

    const URL: &str = "https://ca.test/directory";

    type Events = Arc<Mutex<Vec<AcmeEvent>>>;

    fn core(ca: &Arc<Ca>, dir: &std::path::Path, check_every: Duration) -> (Arc<Core>, Events) {
        let events: Events = Arc::default();
        let log = events.clone();
        let core = Core::new(CoreParams {
            names: vec!["example.test".to_owned()],
            kind: ChallengeKind::Http01,
            directory_url: URL.to_owned(),
            client: Box::new(Handle(ca.clone())),
            store: Store::new(dir),
            challenges: Arc::default(),
            sink: Some(Arc::new(move |e: &AcmeEvent| {
                log.lock().unwrap().push(e.clone())
            })),
            check_every,
        });
        (core, events)
    }

    fn store_a_certificate(dir: &std::path::Path, age_days: i64, lifetime_days: i64) {
        let names = vec!["example.test".to_owned()];
        Store::new(dir)
            .save_cert(URL, &names, &issue(&names, age_days, lifetime_days))
            .unwrap();
    }

    fn retry_times(events: &Events) -> Vec<Duration> {
        events
            .lock()
            .unwrap()
            .iter()
            .filter_map(|e| match e {
                AcmeEvent::RenewalFailed { retry_in, .. } => Some(*retry_in),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn a_stored_certificate_with_time_left_is_used_without_asking_the_authority() {
        let tmp = tempfile::tempdir().unwrap();
        store_a_certificate(tmp.path(), 1, 90);
        let ca = Ca::new(0, 90, false);
        let (core, events) = core(&ca, tmp.path(), Duration::from_secs(300));
        core.first().await.unwrap();
        assert_eq!(ca.calls(), 0);
        assert!(matches!(
            events.lock().unwrap().as_slice(),
            [AcmeEvent::Loaded { .. }]
        ));
        assert!(core.status().cert.is_some());
    }

    #[tokio::test]
    async fn a_stored_certificate_due_for_renewal_but_not_expired_survives_a_failed_renewal() {
        let tmp = tempfile::tempdir().unwrap();
        store_a_certificate(tmp.path(), 70, 90);
        let ca = Ca::new(0, 90, true);
        let (core, events) = core(&ca, tmp.path(), Duration::from_secs(300));
        core.first().await.unwrap();
        assert_eq!(ca.calls(), 1, "a renewal was tried");
        assert_eq!(retry_times(&events), vec![Duration::from_secs(300)]);
        assert!(
            core.status().cert.is_some(),
            "the old certificate stays in service"
        );
    }

    #[tokio::test]
    async fn a_stored_certificate_that_has_expired_is_an_error_when_renewal_fails() {
        let tmp = tempfile::tempdir().unwrap();
        store_a_certificate(tmp.path(), 100, 90);
        let ca = Ca::new(0, 90, true);
        let (core, _events) = core(&ca, tmp.path(), Duration::from_secs(300));
        let err = core.first().await.unwrap_err();
        assert!(
            err.to_string().contains("the test authority is down"),
            "{err}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn failed_renewals_are_retried_after_a_minute_then_double_each_time() {
        let tmp = tempfile::tempdir().unwrap();
        let ca = Ca::new(0, 90, true);
        let (core, events) = core(&ca, tmp.path(), Duration::from_secs(300));
        let task = tokio::spawn(core.clone().keep_renewed());
        // Tries at 300 s, then 60 s, 120 s, 240 s later; the next would be at 1200 s.
        tokio::time::sleep(Duration::from_secs(1000)).await;
        task.abort();
        assert_eq!(
            retry_times(&events),
            [60, 120, 240, 480].map(Duration::from_secs)
        );
        assert_eq!(ca.calls(), 4);
    }

    #[tokio::test(start_paused = true)]
    async fn the_retry_wait_stops_doubling_at_an_hour() {
        let tmp = tempfile::tempdir().unwrap();
        let ca = Ca::new(0, 90, true);
        let (core, events) = core(&ca, tmp.path(), Duration::from_secs(3000));
        let task = tokio::spawn(core.clone().keep_renewed());
        tokio::time::sleep(Duration::from_secs(
            3000 + 60 + 120 + 240 + 480 + 960 + 1920 + 10,
        ))
        .await;
        task.abort();
        let waits = retry_times(&events);
        assert_eq!(waits.last(), Some(&Duration::from_secs(3600)));
        assert!(waits.iter().all(|w| *w <= Duration::from_secs(3600)));
    }

    #[tokio::test(start_paused = true)]
    async fn the_loop_leaves_a_certificate_alone_until_it_is_due() {
        let tmp = tempfile::tempdir().unwrap();
        let ca = Ca::new(1, 90, false);
        let (core, _events) = core(&ca, tmp.path(), Duration::from_secs(300));
        core.first().await.unwrap();
        assert_eq!(ca.calls(), 1);
        let task = tokio::spawn(core.clone().keep_renewed());
        tokio::time::sleep(Duration::from_secs(1000)).await;
        task.abort();
        assert_eq!(ca.calls(), 1, "nothing was due, so nothing was asked for");
    }

    #[tokio::test(start_paused = true)]
    async fn the_loop_renews_a_certificate_that_is_due() {
        let tmp = tempfile::tempdir().unwrap();
        store_a_certificate(tmp.path(), 70, 90);
        let ca = Ca::new(0, 90, false);
        let (core, events) = core(&ca, tmp.path(), Duration::from_secs(300));
        // Put the due certificate in service without renewing it.
        let stored = core.store.load_cert(URL, &core.names).unwrap();
        core.put_in_service(&stored).unwrap();
        let task = tokio::spawn(core.clone().keep_renewed());
        tokio::time::sleep(Duration::from_secs(350)).await;
        task.abort();
        assert_eq!(ca.calls(), 1);
        assert!(
            events
                .lock()
                .unwrap()
                .iter()
                .any(|e| matches!(e, AcmeEvent::Issued { .. }))
        );
        assert!(
            !core.status().cert.unwrap().due(now_secs()),
            "the new certificate replaced it"
        );
    }
}

#[cfg(test)]
mod claims_tests {
    use super::*;

    /// README: only the HTTP-01 challenge is offered (no TLS-ALPN-01, DNS-01 or wildcard). Inside the crate a `match` on `ChallengeKind` must name
    /// every variant, so this stops compiling when one is added, and the claim is looked at again.
    #[test]
    fn http_01_is_the_only_challenge_kind() {
        let kind = ChallengeKind::Http01;
        let name = match kind {
            ChallengeKind::Http01 => "http-01",
        };
        assert_eq!(name, "http-01");
    }
}
