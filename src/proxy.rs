// SPDX-License-Identifier: MIT OR Apache-2.0
//! The reverse proxy: requests under a path prefix are forwarded to one upstream and its answer is streamed back.
//!
//! What is deliberately decided here: the client's `X-Forwarded-*` and `Forwarded` headers are never believed (we write our own from what
//! HTTPAnt established), hop-by-hop headers stop at the proxy, a path that could climb out of the prefix with dot segments is refused, an
//! upgrade (WebSocket) is refused out loud, and an upstream failure is a `502`/`504` that says nothing about the upstream.

use std::sync::Arc;
use std::time::Duration;

use http::header::{self, HeaderMap, HeaderName, HeaderValue};
use http::{Method, StatusCode};
use httpant::server::{Origin, Scheme};
use httpant::{Client, IntoResponse, Request, Response};

use crate::{Error, Result};

/// Hop-by-hop headers (RFC 9110 section 7.6.1): meaningful for one connection only, never forwarded. Names listed in `Connection` are too.
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// What the client said about itself and the proxy must not believe.
const FORWARDING: [&str; 4] = [
    "forwarded",
    "x-forwarded-for",
    "x-forwarded-proto",
    "x-forwarded-host",
];

/// How long a proxy waits. Every value is finite; zero is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProxyOptions {
    /// The wait to open a connection, up to the operating system's own connect limit; a larger value is ended by the OS first (measured: about 21 s on Windows; Linux not run). Default 5 s.
    pub connect_timeout: Duration,
    /// For the upstream's response head after the request was sent (default 60 s); past it the answer is `504`.
    pub response_timeout: Duration,
    /// For the upstream to send the next part of a response body (default 60 s); past it the response is cut off.
    pub idle_timeout: Duration,
}

impl Default for ProxyOptions {
    fn default() -> Self {
        Self {
            connect_timeout: Duration::from_secs(5),
            response_timeout: Duration::from_secs(60),
            idle_timeout: Duration::from_secs(60),
        }
    }
}

#[derive(Clone)]
pub(crate) struct Proxy {
    inner: Arc<Inner>,
}

struct Inner {
    prefix: String,
    /// `scheme://authority` plus the base path with no trailing slash.
    base: String,
    client: Client,
}

impl Proxy {
    pub(crate) fn new(prefix: &str, upstream: &str, options: ProxyOptions) -> Result<Self> {
        let bad = |reason: &str| Error::Proxy {
            what: format!("{prefix} -> {}", redact(upstream)),
            reason: reason.to_owned(),
        };
        // `/` alone is the root: everything not claimed by another route or served from the files.
        let root = prefix == "/";
        if !root
            && (!prefix.starts_with('/')
                || prefix.len() < 2
                || prefix.ends_with('/')
                || prefix.contains(['?', '#', '*', ':']))
        {
            return Err(bad(
                "the prefix must start with `/`, name a path such as `/api` (or be `/` alone for everything), and not end with `/`",
            ));
        }
        let uri: http::Uri = upstream
            .parse()
            .map_err(|_| bad("the upstream is not a URL"))?;
        let scheme = uri.scheme_str().unwrap_or("");
        if scheme != "http" && scheme != "https" {
            return Err(bad("the upstream must start with `http://` or `https://`"));
        }
        let authority = uri
            .authority()
            .ok_or_else(|| bad("the upstream has no host"))?;
        if authority.as_str().contains('@') {
            return Err(bad("the upstream must not contain a user name or password"));
        }
        if uri.query().is_some() || upstream.contains('#') {
            return Err(bad("the upstream must not contain a query or fragment"));
        }
        let base = format!("{scheme}://{authority}{}", uri.path().trim_end_matches('/'));
        if options.connect_timeout.is_zero()
            || options.response_timeout.is_zero()
            || options.idle_timeout.is_zero()
        {
            return Err(bad(
                "a timeout of 0 would fail every request: use 1 second or more",
            ));
        }
        let client = Client::builder()
            .connect_timeout(options.connect_timeout)
            .timeout(options.response_timeout)
            .read_timeout(options.idle_timeout)
            .build()
            .map_err(Error::from)?;
        Ok(Self {
            inner: Arc::new(Inner {
                prefix: if root {
                    String::new()
                } else {
                    prefix.to_owned()
                },
                base,
                client,
            }),
        })
    }

    /// The prefix, empty for the root proxy.
    pub(crate) fn prefix(&self) -> &str {
        &self.inner.prefix
    }

    pub(crate) fn is_root(&self) -> bool {
        self.inner.prefix.is_empty()
    }

    pub(crate) async fn handle(&self, req: Request) -> Response {
        let (parts, body) = req.into_parts();
        let path = parts.uri.path();
        let rest = path.strip_prefix(&self.inner.prefix).unwrap_or("");
        // `/apix` is not under `/api`; the router sends only `/api` and `/api/...`, but this is the check that matters.
        if !(rest.is_empty() || rest.starts_with('/')) {
            return StatusCode::NOT_FOUND.into_response();
        }
        if has_dot_segment(rest) {
            return (StatusCode::BAD_REQUEST, "bad request path").into_response();
        }
        if wants_upgrade(&parts.headers) {
            return (
                StatusCode::NOT_IMPLEMENTED,
                "this server does not forward upgrades (WebSocket) yet",
            )
                .into_response();
        }
        let mut url = format!(
            "{}{}",
            self.inner.base,
            if rest.is_empty() { "/" } else { rest }
        );
        if let Some(q) = parts.uri.query() {
            url.push('?');
            url.push_str(q);
        }

        let mut up = self.inner.client.request(parts.method.clone(), &url);
        // GET and HEAD go without a body, so the headers that announce one must not go either: the upstream would wait for bytes that never come.
        let has_body = parts.method != Method::GET && parts.method != Method::HEAD;
        for (name, value) in forwardable(&parts.headers) {
            if !has_body && matches!(name.as_str(), "content-length" | "transfer-encoding") {
                continue;
            }
            up = up.header(name.as_str(), value.as_bytes());
        }
        if let Some(host) = parts.headers.get(header::HOST) {
            up = up.header("x-forwarded-host", host.as_bytes());
        }
        if let Some(o) = parts.extensions.get::<Origin>() {
            up = up.header("x-forwarded-for", o.client.to_string());
            let proto = if o.scheme == Scheme::Https {
                "https"
            } else {
                "http"
            };
            up = up.header("x-forwarded-proto", proto);
        }
        if has_body {
            up = up.body_stream(body);
        }
        match up.send().await {
            Ok(answer) => {
                let status = answer.status();
                let headers = answer.headers().clone();
                let mut res = Response::new(answer.into_body());
                *res.status_mut() = status;
                for (name, value) in forwardable(&headers) {
                    res.headers_mut().append(name.clone(), value.clone());
                }
                res
            }
            Err(e) => {
                use httpant::Error as E;
                match e {
                    E::Timeout(_) | E::ConnectTimeout(_) | E::ReadTimeout(_) => {
                        (StatusCode::GATEWAY_TIMEOUT, "gateway timeout").into_response()
                    }
                    _ => (StatusCode::BAD_GATEWAY, "bad gateway").into_response(),
                }
            }
        }
    }
}

fn redact(upstream: &str) -> String {
    // No user name, query or fragment in anything we print.
    let end = upstream.find(['?', '#']).unwrap_or(upstream.len());
    let s = &upstream[..end];
    match s.split_once("://") {
        Some((scheme, rest)) => format!(
            "{scheme}://{}",
            rest.rsplit_once('@').map_or(rest, |(_, h)| h)
        ),
        None => s.to_owned(),
    }
}

/// The headers worth forwarding: not hop-by-hop, not named by `Connection`, not `Host`, and not what the client claimed about forwarding.
fn forwardable(headers: &HeaderMap) -> impl Iterator<Item = (&HeaderName, &HeaderValue)> {
    let named_by_connection: Vec<String> = headers
        .get_all(header::CONNECTION)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .map(|t| t.trim().to_ascii_lowercase())
        .filter(|t| !t.is_empty())
        .collect();
    headers.iter().filter(move |(n, _)| {
        let n = n.as_str();
        n != "host"
            && n != "expect"
            && !HOP_BY_HOP.contains(&n)
            && !FORWARDING.contains(&n)
            && !named_by_connection.iter().any(|c| c == n)
    })
}

fn wants_upgrade(headers: &HeaderMap) -> bool {
    headers.contains_key(header::UPGRADE)
        || headers
            .get_all(header::CONNECTION)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(','))
            .any(|t| t.trim().eq_ignore_ascii_case("upgrade"))
}

/// A `.` or `..` segment, raw or percent-encoded: forwarded, it would let a request climb out of the prefix at an upstream that normalises.
fn has_dot_segment(path: &str) -> bool {
    path.split('/').any(|seg| {
        let decoded = decode(seg);
        decoded == "."
            || decoded == ".."
            || decoded.contains('\\') && decoded.split('\\').any(|s| s == ".." || s == ".")
    })
}

fn decode(seg: &str) -> String {
    let b = seg.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let (Some(h), Some(l)) = (
                (b[i + 1] as char).to_digit(16),
                (b[i + 2] as char).to_digit(16),
            )
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The shortest connect limit measured so far: about 21 s on Windows (one WSL2 Linux sample gave 67 s; webservant itself was not run on Linux).
pub(crate) const MEASURED_CONNECT_LIMIT_SECS: u64 = 21;

/// A line for the operator when a route's connect timeout is longer than the operating system may wait for a connect, or `None`.
pub(crate) fn connect_timeout_warning(prefix: &str, options: &ProxyOptions) -> Option<String> {
    let limit = Duration::from_secs(MEASURED_CONNECT_LIMIT_SECS);
    (options.connect_timeout > limit).then(|| {
        format!(
            "proxy {prefix}: the connect timeout {:?} is above {limit:?}; the operating system may end a connect sooner (measured on Windows only: about {limit:?})",
            options.connect_timeout
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_connect(secs: u64) -> ProxyOptions {
        ProxyOptions {
            connect_timeout: Duration::from_secs(secs),
            ..ProxyOptions::default()
        }
    }

    #[test]
    fn a_connect_timeout_above_the_measured_limit_is_warned_about_and_one_at_it_is_not() {
        assert_eq!(
            connect_timeout_warning("/api", &ProxyOptions::default()),
            None
        );
        assert_eq!(connect_timeout_warning("/api", &with_connect(21)), None);
        let w = connect_timeout_warning("/api", &with_connect(22)).expect("22 s is above 21 s");
        assert!(w.contains("/api"), "{w}");
        assert!(w.contains("22s"), "{w}");
        assert!(w.contains("21s"), "{w}");
        assert!(w.contains("Windows"), "{w}");
    }

    #[test]
    fn only_the_connect_timeout_is_warned_about() {
        let o = ProxyOptions {
            response_timeout: Duration::from_secs(300),
            idle_timeout: Duration::from_secs(300),
            ..ProxyOptions::default()
        };
        assert_eq!(connect_timeout_warning("/api", &o), None);
    }

    /// The README states these three numbers (connect 5 s, response head 60 s, quiet body 60 s).
    #[test]
    fn the_default_waits_are_the_ones_the_readme_states() {
        let d = ProxyOptions::default();
        assert_eq!(d.connect_timeout, Duration::from_secs(5));
        assert_eq!(d.response_timeout, Duration::from_secs(60));
        assert_eq!(d.idle_timeout, Duration::from_secs(60));
    }

    #[test]
    fn dot_segments_are_found_raw_and_encoded() {
        for bad in [
            "/..",
            "/a/../b",
            "/%2e%2e/x",
            "/%2E/x",
            "/a/%2e%2E",
            "/.",
            "/..%5c",
            "/a%5c..%5cb",
        ] {
            assert!(has_dot_segment(bad), "{bad}");
        }
        for ok in [
            "",
            "/",
            "/a/b.c",
            "/.well-known/x",
            "/a..b",
            "/...",
            "/%2e%2ex",
            "/a%2fb",
        ] {
            assert!(!has_dot_segment(ok), "{ok}");
        }
    }

    #[test]
    fn upstream_and_prefix_are_validated() {
        for (p, u) in [
            ("api", "http://127.0.0.1:1"),
            ("/api/", "http://127.0.0.1:1"),
            ("/api", "ftp://x"),
            ("/api", "http://u:p@host"),
            ("/api", "http://host/?q=1"),
            ("/api", "not a url"),
            ("/a*", "http://host"),
        ] {
            assert!(
                Proxy::new(p, u, ProxyOptions::default()).is_err(),
                "{p} {u}"
            );
        }
        assert!(Proxy::new("/api", "http://127.0.0.1:3000", ProxyOptions::default()).is_ok());
        assert!(
            Proxy::new(
                "/api/v1",
                "https://example.org/base/",
                ProxyOptions::default()
            )
            .is_ok()
        );
    }

    #[test]
    fn the_error_text_never_holds_a_password_or_query() {
        let e = Proxy::new(
            "/api",
            "ftp://user:secretpw@host/?token=abc",
            ProxyOptions::default(),
        )
        .err()
        .unwrap()
        .to_string();
        assert!(!e.contains("secretpw") && !e.contains("token=abc"), "{e}");
    }

    #[test]
    fn an_upstream_is_printed_without_user_query_or_fragment() {
        assert_eq!(redact("http://user:pw@host:80/p?q=1#f"), "http://host:80/p");
        assert_eq!(redact("https://host/a#frag"), "https://host/a");
        assert_eq!(redact("host/x?y"), "host/x");
    }

    #[test]
    fn either_an_upgrade_header_or_a_connection_upgrade_wants_an_upgrade() {
        let mut only_upgrade = HeaderMap::new();
        only_upgrade.insert(header::UPGRADE, HeaderValue::from_static("websocket"));
        assert!(wants_upgrade(&only_upgrade));
        let mut only_connection = HeaderMap::new();
        only_connection.insert(
            header::CONNECTION,
            HeaderValue::from_static("keep-alive, Upgrade"),
        );
        assert!(wants_upgrade(&only_connection));
        let mut neither = HeaderMap::new();
        neither.insert(header::CONNECTION, HeaderValue::from_static("keep-alive"));
        assert!(!wants_upgrade(&neither));
    }

    #[test]
    fn a_backslash_segment_is_a_dot_segment_only_with_a_dot_part() {
        assert!(has_dot_segment("/a\\..\\b"));
        assert!(has_dot_segment("/a\\.\\b"));
        assert!(!has_dot_segment("/a\\b"));
    }

    #[test]
    fn a_truncated_percent_escape_is_kept_as_it_is() {
        assert_eq!(decode("a%2"), "a%2");
        assert_eq!(decode("%2"), "%2");
        assert_eq!(decode("%2e"), ".");
    }
}
