// SPDX-License-Identifier: MIT OR Apache-2.0
//! The reverse proxy against a real upstream (an HTTPAnt server that reports what it received), over real sockets. Requests are written by
//! hand so that the exact bytes the proxy sees are known.

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use http::Method;
use httpant::{Request, Response, Server};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use webservant::{RunningSite, Site};

struct Reply {
    status: u16,
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn header(&self, name: &str) -> Option<String> {
        self.head.lines().skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.eq_ignore_ascii_case(name).then(|| v.trim().to_owned())
        })
    }
}

async fn raw(
    addr: std::net::SocketAddr,
    method: &str,
    target: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    let mut s = TcpStream::connect(addr).await.unwrap();
    let mut req =
        format!("{method} {target} HTTP/1.1\r\nHost: front.test\r\nConnection: close\r\n");
    for (k, v) in headers {
        req.push_str(&format!("{k}: {v}\r\n"));
    }
    if !body.is_empty() {
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    req.push_str("\r\n");
    s.write_all(req.as_bytes()).await.unwrap();
    s.write_all(body).await.unwrap();
    let mut buf = Vec::new();
    s.read_to_end(&mut buf).await.unwrap();
    let split = buf
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("a complete response head");
    let head = String::from_utf8_lossy(&buf[..split]).into_owned();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    let mut body = buf[split + 4..].to_vec();
    if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        body = dechunk(&body);
    }
    Reply { status, head, body }
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let eol = b.windows(2).position(|w| w == b"\r\n").unwrap();
        let n = usize::from_str_radix(std::str::from_utf8(&b[..eol]).unwrap().trim(), 16).unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&b[eol + 2..eol + 2 + n]);
        b = &b[eol + 2 + n + 2..];
    }
}

/// An upstream that answers every request with a report: `METHOD target`, then `name: value` lines, a blank line, the body it received.
/// A request to `/status/<n>` answers with status `n` and two custom headers. `calls` counts requests.
async fn upstream() -> (httpant::RunningServer, Arc<AtomicUsize>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let c = Arc::clone(&calls);
    let handler = move |req: Request| {
        let c = Arc::clone(&c);
        async move {
            c.fetch_add(1, Ordering::SeqCst);
            let (parts, body) = req.into_parts();
            let target = parts
                .uri
                .path_and_query()
                .map(|p| p.as_str().to_owned())
                .unwrap_or_default();
            if parts.uri.path() == "/slow" {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
            }
            if parts.uri.path() == "/stall" {
                // The head and the first part go out at once; the rest comes after two quiet seconds.
                let parts_of_body = futures_util::stream::unfold(0u8, |step| async move {
                    match step {
                        0 => Some((
                            Ok::<_, std::io::Error>(http_body::Frame::data(
                                bytes::Bytes::from_static(b"START"),
                            )),
                            1,
                        )),
                        1 => {
                            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                            Some((
                                Ok(http_body::Frame::data(bytes::Bytes::from_static(b"END"))),
                                2,
                            ))
                        }
                        _ => None,
                    }
                });
                return Response::new(httpant::Body::new(http_body_util::StreamBody::new(
                    parts_of_body,
                )));
            }
            if let Some(n) = parts.uri.path().strip_prefix("/status/") {
                let mut res = Response::new(httpant::Body::from_bytes("teapot body"));
                *res.status_mut() = http::StatusCode::from_u16(n.parse().unwrap()).unwrap();
                res.headers_mut()
                    .insert("x-upstream", "yes".parse().unwrap());
                res.headers_mut()
                    .insert("keep-alive", "timeout=5".parse().unwrap());
                return res;
            }
            let mut report = format!("{} {target}\n", parts.method);
            for (k, v) in &parts.headers {
                report.push_str(&format!("{}: {}\n", k.as_str(), v.to_str().unwrap_or("?")));
            }
            let body = body.bytes(4 << 20).await.unwrap();
            report.push('\n');
            let mut out = report.into_bytes();
            out.extend_from_slice(&body);
            Response::new(httpant::Body::from_bytes(out))
        }
    };
    let mut s = Server::new();
    for m in [
        Method::GET,
        Method::HEAD,
        Method::POST,
        Method::PUT,
        Method::PATCH,
        Method::DELETE,
        Method::OPTIONS,
        // Methods the site does not route: if one is forwarded after all, this upstream answers it, so the test can tell.
        Method::from_bytes(b"PROPFIND").unwrap(),
        Method::TRACE,
    ] {
        s = s
            .route(m.clone(), "/", handler.clone())
            .route(m, "/*rest", handler.clone());
    }
    (s.bind("127.0.0.1:0").await.unwrap(), calls)
}

fn seen_header(report: &str, name: &str) -> Option<String> {
    report
        .split("\n\n")
        .next()?
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(": "))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_owned())
}

async fn front(up: &httpant::RunningServer, files: bool) -> (tempfile::TempDir, RunningSite) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("public");
    fs::create_dir_all(&root).unwrap();
    fs::write(root.join("a.txt"), "file a").unwrap();
    let mut site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .proxy("/api", format!("http://{}", up.addr()));
    if files {
        site = site.files(&root);
    }
    (tmp, site.start().await.unwrap())
}

#[tokio::test]
async fn forwards_path_with_prefix_removed_query_method_and_body() {
    let (up, _) = upstream().await;
    let (_t, site) = front(&up, true).await;
    let r = raw(site.addr(), "GET", "/api/users/7?x=1&y=%20z", &[], b"").await;
    assert_eq!(r.status, 200);
    assert!(
        r.text().starts_with("GET /users/7?x=1&y=%20z\n"),
        "{}",
        r.text()
    );
    // The prefix alone is the upstream's root.
    assert!(
        raw(site.addr(), "GET", "/api", &[], b"")
            .await
            .text()
            .starts_with("GET /\n")
    );
    assert!(
        raw(site.addr(), "GET", "/api/", &[], b"")
            .await
            .text()
            .starts_with("GET /\n")
    );
    // A body goes through whole, with its method.
    let payload: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    let r = raw(
        site.addr(),
        "POST",
        "/api/echo",
        &[("Content-Type", "application/octet-stream")],
        &payload,
    )
    .await;
    assert!(r.text().starts_with("POST /echo\n"));
    // A request that has a body keeps the header that says how long it is.
    assert_eq!(seen_header(&r.text(), "content-length").unwrap(), "100000");
    let at = r.body.windows(2).position(|w| w == b"\n\n").unwrap() + 2;
    assert_eq!(
        &r.body[at..],
        &payload[..],
        "the body was altered on the way"
    );
    assert_eq!(
        seen_header(&r.text(), "content-type").unwrap(),
        "application/octet-stream"
    );
    for m in ["PUT", "PATCH", "DELETE"] {
        assert!(
            raw(site.addr(), m, "/api/x", &[], b"")
                .await
                .text()
                .starts_with(&format!("{m} /x\n")),
            "{m}"
        );
    }
}

#[tokio::test]
async fn a_get_reaches_the_upstream_without_any_body_framing() {
    let (up, _) = upstream().await;
    let (_t, site) = front(&up, true).await;
    // A GET has no body to forward: the upstream must not be told one is coming (`Transfer-Encoding` or a `Content-Length`).
    let r = raw(site.addr(), "GET", "/api/plain", &[], b"").await;
    assert_eq!(r.status, 200);
    let text = r.text();
    assert!(text.starts_with("GET /plain\n"), "{text}");
    assert_eq!(seen_header(&text, "transfer-encoding"), None, "{text}");
    assert_eq!(seen_header(&text, "content-length"), None, "{text}");
}

#[tokio::test]
async fn a_body_sent_with_a_get_is_not_forwarded() {
    let (up, _) = upstream().await;
    let (_t, site) = front(&up, true).await;
    for m in ["GET", "HEAD"] {
        let r = raw(site.addr(), m, "/api/plain", &[], b"CANARY-BODY").await;
        assert_eq!(r.status, 200, "{m}");
        if m == "GET" {
            let text = r.text();
            assert!(text.starts_with("GET /plain\n"), "{text}");
            assert!(!text.contains("CANARY-BODY"), "{text}");
        }
    }
}

#[tokio::test]
async fn upstream_status_and_headers_come_back_and_hop_by_hop_ones_do_not() {
    let (up, _) = upstream().await;
    let (_t, site) = front(&up, false).await;
    let r = raw(site.addr(), "GET", "/api/status/418", &[], b"").await;
    assert_eq!((r.status, r.text()), (418, "teapot body".into()));
    assert_eq!(r.header("x-upstream").unwrap(), "yes");
    assert!(
        r.header("keep-alive").is_none(),
        "a hop-by-hop response header was forwarded"
    );
}

#[tokio::test]
async fn hop_by_hop_and_claimed_forwarding_headers_do_not_reach_the_upstream() {
    let (up, _) = upstream().await;
    let (_t, site) = front(&up, false).await;
    let r = raw(
        site.addr(),
        "GET",
        "/api/who",
        &[
            ("Connection", "x-secret, keep-alive"),
            ("X-Secret", "named-by-connection"),
            ("Keep-Alive", "timeout=99"),
            ("Proxy-Authorization", "Basic abc"),
            ("X-Forwarded-For", "6.6.6.6"),
            ("X-Forwarded-Proto", "https"),
            ("X-Forwarded-Host", "evil.example"),
            ("Forwarded", "for=6.6.6.6"),
            ("X-Custom", "kept"),
        ],
        b"",
    )
    .await;
    let t = r.text();
    for gone in ["x-secret", "keep-alive", "proxy-authorization", "forwarded"] {
        assert!(
            seen_header(&t, gone).is_none(),
            "{gone} reached the upstream:\n{t}"
        );
    }
    assert_eq!(
        seen_header(&t, "x-custom").unwrap(),
        "kept",
        "the control: ordinary headers pass"
    );
    // What the upstream is told is what this server established, not what the client claimed.
    assert_eq!(seen_header(&t, "x-forwarded-for").unwrap(), "127.0.0.1");
    assert_eq!(seen_header(&t, "x-forwarded-proto").unwrap(), "http");
    assert_eq!(seen_header(&t, "x-forwarded-host").unwrap(), "front.test");
    assert!(
        t.matches("x-forwarded-for").count() == 1,
        "the header must appear once:\n{t}"
    );
}

#[tokio::test]
async fn dot_segments_are_refused_and_never_reach_the_upstream() {
    let (up, calls) = upstream().await;
    let (_t, site) = front(&up, false).await;
    for target in [
        "/api/../admin",
        "/api/%2e%2e/admin",
        "/api/a/%2E%2E/%2e%2e/x",
        "/api/./x",
        "/api/..%5cadmin",
    ] {
        let r = raw(site.addr(), "GET", target, &[], b"").await;
        assert_eq!(r.status, 400, "{target}");
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "a refused path was forwarded"
    );
    // The control: a plain path is forwarded.
    assert_eq!(
        raw(site.addr(), "GET", "/api/ok", &[], b"").await.status,
        200
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_path_that_only_starts_like_the_prefix_is_not_proxied() {
    let (up, calls) = upstream().await;
    let (_t, site) = front(&up, true).await;
    assert_eq!(raw(site.addr(), "GET", "/apix", &[], b"").await.status, 404);
    assert_eq!(
        raw(site.addr(), "GET", "/api2/x", &[], b"").await.status,
        404
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
    // Files and the proxy live side by side.
    assert_eq!(
        raw(site.addr(), "GET", "/a.txt", &[], b"").await.text(),
        "file a"
    );
    assert_eq!(
        raw(site.addr(), "GET", "/api/z", &[], b"").await.status,
        200
    );
}

#[tokio::test]
async fn an_upgrade_is_refused_out_loud_and_not_forwarded() {
    let (up, calls) = upstream().await;
    let (_t, site) = front(&up, false).await;
    let r = raw(
        site.addr(),
        "GET",
        "/api/ws",
        &[("Connection", "Upgrade"), ("Upgrade", "websocket")],
        b"",
    )
    .await;
    assert_eq!(r.status, 501);
    assert!(r.text().contains("upgrade"), "{}", r.text());
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_dead_upstream_is_a_502_that_does_not_say_where_it_is() {
    let (up, _) = upstream().await;
    let port = up.addr().port().to_string();
    let (_t, site) = front(&up, false).await;
    up.shutdown().await.unwrap();
    let r = raw(site.addr(), "GET", "/api/x", &[], b"").await;
    assert_eq!(r.status, 502);
    assert_eq!(r.text(), "bad gateway");
    assert!(!r.head.contains(&port) && !r.text().contains(&port));
}

#[tokio::test]
async fn an_upstream_with_a_base_path_gets_it_prepended() {
    let (up, _) = upstream().await;
    let site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .proxy("/api", format!("http://{}/base/", up.addr()))
        .start()
        .await
        .unwrap();
    assert!(
        raw(site.addr(), "GET", "/api/u?q=1", &[], b"")
            .await
            .text()
            .starts_with("GET /base/u?q=1\n")
    );
}

#[tokio::test]
async fn bad_proxy_settings_are_named_at_start() {
    let e = Site::new("t")
        .bind("127.0.0.1:0")
        .proxy("api", "http://127.0.0.1:1")
        .start()
        .await
        .unwrap_err();
    assert!(
        e.to_string().contains("`/`") && e.to_string().contains(".proxy("),
        "{e}"
    );
    let e = Site::new("t")
        .bind("127.0.0.1:0")
        .proxy("/api", "http://u:pw@h")
        .start()
        .await
        .unwrap_err();
    assert!(!e.to_string().contains("pw@"), "{e}");
    // The control: nothing to serve at all is still its own error.
    assert!(
        Site::new("t")
            .bind("127.0.0.1:0")
            .start()
            .await
            .unwrap_err()
            .to_string()
            .contains("nothing to serve")
    );
}

// ---- timeouts and the body limit as settings ----

use std::time::{Duration, Instant};
use webservant::ProxyOptions;

#[tokio::test]
async fn a_response_timeout_makes_a_504_and_the_default_waits() {
    let (up, _) = upstream().await;
    let quick = Site::new("front.test")
        .bind("127.0.0.1:0")
        .proxy_with(
            "/api",
            format!("http://{}", up.addr()),
            ProxyOptions {
                response_timeout: Duration::from_secs(1),
                ..Default::default()
            },
        )
        .start()
        .await
        .unwrap();
    let t = Instant::now();
    let r = raw(quick.addr(), "GET", "/api/slow", &[], b"").await;
    assert_eq!((r.status, r.text()), (504, "gateway timeout".into()));
    assert!(
        t.elapsed() < Duration::from_millis(2800),
        "the 504 came only after {:?}",
        t.elapsed()
    );

    // The control: with the default (60 s) the same request is answered, after the upstream's 3 s.
    let (_t, patient) = front(&up, false).await;
    assert_eq!(
        raw(patient.addr(), "GET", "/api/slow", &[], b"")
            .await
            .status,
        200
    );
}

#[tokio::test]
async fn an_idle_timeout_cuts_off_a_response_that_goes_quiet() {
    let (up, _) = upstream().await;
    let impatient = Site::new("front.test")
        .bind("127.0.0.1:0")
        .proxy_with(
            "/api",
            format!("http://{}", up.addr()),
            ProxyOptions {
                idle_timeout: Duration::from_secs(1),
                ..Default::default()
            },
        )
        .start()
        .await
        .unwrap();
    // The head and "START" arrive, then two quiet seconds: past one second of quiet the body is cut off, so "END" never arrives.
    let cut = raw_lenient(impatient.addr(), "/api/stall").await;
    assert!(cut.contains("START") && !cut.contains("END"), "{cut:?}");
    // The control: the default waits the two seconds and delivers everything.
    let (_t, patient) = front(&up, false).await;
    let whole = raw_lenient(patient.addr(), "/api/stall").await;
    assert!(
        whole.contains("START") && whole.contains("END"),
        "{whole:?}"
    );
}

/// Everything the peer sends for a GET, however the connection ends (a cut-off body is an error mid-stream).
async fn raw_lenient(addr: std::net::SocketAddr, target: &str) -> String {
    let mut s = TcpStream::connect(addr).await.unwrap();
    s.write_all(
        format!(
            "GET {target} HTTP/1.1
Host: front.test
Connection: close

"
        )
        .as_bytes(),
    )
    .await
    .unwrap();
    let mut buf = Vec::new();
    let _ = s.read_to_end(&mut buf).await;
    String::from_utf8_lossy(&buf).into_owned()
}

#[tokio::test]
async fn the_default_body_limit_is_two_mib_as_the_readme_says() {
    let (up, _) = upstream().await;
    let (_t, site) = front(&up, false).await;
    let two_mib = 2 * 1024 * 1024;
    let ok = raw(site.addr(), "POST", "/api/echo", &[], &vec![b'x'; two_mib]).await;
    assert_eq!(ok.status, 200, "exactly 2 MiB is accepted");
    let big = raw(
        site.addr(),
        "POST",
        "/api/echo",
        &[],
        &vec![b'x'; two_mib + 1],
    )
    .await;
    assert_eq!(big.status, 413, "one byte more is refused");
}

#[tokio::test]
async fn the_body_limit_is_a_setting_and_a_bigger_body_never_reaches_the_upstream() {
    let (up, calls) = upstream().await;
    let site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .max_body_bytes(1000)
        .proxy("/api", format!("http://{}", up.addr()))
        .start()
        .await
        .unwrap();
    assert_eq!(
        raw(site.addr(), "POST", "/api/up", &[], &[b'a'; 500])
            .await
            .status,
        200
    );
    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        raw(site.addr(), "POST", "/api/up", &[], &[b'a'; 2000])
            .await
            .status,
        413
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        1,
        "the oversize body reached the upstream"
    );
}

#[tokio::test]
async fn timeouts_and_the_limit_reach_the_site_from_settings_and_zero_is_refused() {
    let (up, _) = upstream().await;
    let json = format!(
        r#"{{"name":"front.test","bind":"127.0.0.1:0","max_body_bytes":1000,
            "proxy":[{{"prefix":"/api","upstream":"http://{}","response_timeout_secs":1}}]}}"#,
        up.addr()
    );
    let s: webservant::Settings = serde_json::from_str(&json).unwrap();
    let site = Site::from_settings(&s).unwrap().start().await.unwrap();
    assert_eq!(
        raw(site.addr(), "GET", "/api/slow", &[], b"").await.status,
        504
    );
    assert_eq!(
        raw(site.addr(), "POST", "/api/up", &[], &[b'a'; 2000])
            .await
            .status,
        413
    );

    let zero: webservant::Settings = serde_json::from_str(
        r#"{"name":"a","proxy":[{"prefix":"/api","upstream":"http://127.0.0.1:1","idle_timeout_secs":0}]}"#,
    )
    .unwrap();
    assert!(
        Site::from_settings(&zero)
            .unwrap_err()
            .to_string()
            .contains("idle_timeout_secs")
    );
    // And the builder refuses a zero Duration at start.
    let e = Site::new("a")
        .bind("127.0.0.1:0")
        .proxy_with(
            "/api",
            "http://127.0.0.1:1",
            ProxyOptions {
                connect_timeout: Duration::ZERO,
                ..Default::default()
            },
        )
        .start()
        .await
        .unwrap_err();
    assert!(e.to_string().contains("timeout of 0"), "{e}");
}

// ---- a proxy at `/` with the files in front of it ----

#[tokio::test]
async fn a_root_proxy_serves_existing_files_first_and_sends_the_rest_to_the_app() {
    let (up, calls) = upstream().await;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("public");
    fs::create_dir_all(root.join("docs")).unwrap();
    fs::create_dir_all(root.join("weird").join("index.html")).unwrap(); // an index.html that is a DIRECTORY
    fs::write(root.join("a.txt"), "file a").unwrap();
    fs::write(root.join(".hidden"), "dot").unwrap();
    let site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .files(&root)
        .proxy("/", format!("http://{}", up.addr()))
        .start()
        .await
        .unwrap();

    // A file that exists is served from disk and the app is not asked.
    assert_eq!(
        raw(site.addr(), "GET", "/a.txt", &[], b"").await.text(),
        "file a"
    );
    assert_eq!(
        raw(site.addr(), "HEAD", "/a.txt", &[], b"").await.status,
        200
    );
    assert_eq!(
        calls.load(Ordering::SeqCst),
        0,
        "the app was asked for a file that exists"
    );

    // Everything else goes to the app, with the path unchanged (there is no prefix to strip).
    assert!(
        raw(site.addr(), "GET", "/nothing/here?x=1", &[], b"")
            .await
            .text()
            .starts_with(
                "GET /nothing/here?x=1
"
            )
    );
    assert!(
        raw(site.addr(), "GET", "/", &[], b"")
            .await
            .text()
            .starts_with(
                "GET /
"
            ),
        "no index.html: the app answers /"
    );
    assert!(
        raw(site.addr(), "GET", "/docs/", &[], b"")
            .await
            .text()
            .starts_with(
                "GET /docs/
"
            ),
        "a directory without an index goes to the app"
    );
    // Only GET and HEAD look at the files: a POST to a path that is a file goes to the app.
    assert!(
        raw(site.addr(), "POST", "/a.txt", &[], b"x")
            .await
            .text()
            .starts_with(
                "POST /a.txt
"
            )
    );
    // A dotfile is not served, so it is the app's to answer (not a 404 from the files).
    assert!(
        raw(site.addr(), "GET", "/.hidden", &[], b"")
            .await
            .text()
            .starts_with(
                "GET /.hidden
"
            )
    );
    assert!(
        raw(site.addr(), "GET", "/weird/", &[], b"")
            .await
            .text()
            .starts_with(
                "GET /weird/
"
            ),
        "an index.html that is a directory is not an index"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 6);
}

#[tokio::test]
async fn an_index_html_is_served_at_the_root_before_the_app() {
    let (up, calls) = upstream().await;
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("index.html"), "home from disk").unwrap();
    let site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .files(tmp.path())
        .proxy("/", format!("http://{}", up.addr()))
        .start()
        .await
        .unwrap();
    assert_eq!(
        raw(site.addr(), "GET", "/", &[], b"").await.text(),
        "home from disk"
    );
    assert_eq!(calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_prefix_proxy_beats_the_root_proxy_and_a_root_only_site_forwards_everything() {
    let (api, api_calls) = upstream().await;
    let (app, app_calls) = upstream().await;
    let site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .proxy("/", format!("http://{}", app.addr()))
        .proxy("/api", format!("http://{}", api.addr()))
        .start()
        .await
        .unwrap();
    // Registered root-first on purpose: the prefix route must still win.
    assert!(
        raw(site.addr(), "GET", "/api/x", &[], b"")
            .await
            .text()
            .starts_with(
                "GET /x
"
            )
    );
    assert!(
        raw(site.addr(), "GET", "/y", &[], b"")
            .await
            .text()
            .starts_with(
                "GET /y
"
            )
    );
    assert_eq!(
        (
            api_calls.load(Ordering::SeqCst),
            app_calls.load(Ordering::SeqCst)
        ),
        (1, 1)
    );
    // No files at all: even `/` is the app's.
    assert!(
        raw(site.addr(), "GET", "/", &[], b"")
            .await
            .text()
            .starts_with(
                "GET /
"
            )
    );
}

#[tokio::test]
async fn two_proxies_at_the_root_are_refused() {
    let e = Site::new("a")
        .bind("127.0.0.1:0")
        .proxy("/", "http://127.0.0.1:1")
        .proxy("/", "http://127.0.0.1:2")
        .start()
        .await
        .unwrap_err();
    assert!(e.to_string().contains("only one proxy at `/`"), "{e}");
}

#[tokio::test]
async fn a_prefix_proxy_answers_before_a_file_of_the_same_path() {
    let (up, _) = upstream().await;
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("public");
    fs::create_dir_all(root.join("api")).unwrap();
    fs::write(root.join("api").join("secret.txt"), "FILE ON DISK").unwrap();

    // The control: with no proxy, the same request is answered from the file, so the folder really holds it.
    let plain = Site::new("front.test")
        .bind("127.0.0.1:0")
        .files(&root)
        .start()
        .await
        .unwrap();
    assert_eq!(
        raw(plain.addr(), "GET", "/api/secret.txt", &[], b"")
            .await
            .text(),
        "FILE ON DISK"
    );

    let site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .files(&root)
        .proxy("/api", format!("http://{}", up.addr()))
        .start()
        .await
        .unwrap();
    let r = raw(site.addr(), "GET", "/api/secret.txt", &[], b"").await;
    assert_eq!(r.status, 200);
    assert!(
        r.text().starts_with("GET /secret.txt\n"),
        "the upstream answers, not the file: {}",
        r.text()
    );
}

/// "Bodies stream both ways": the upstream sees the first part of a request body while the client has not yet sent the rest.
#[tokio::test]
async fn a_request_body_reaches_the_upstream_before_it_has_all_arrived() {
    use std::time::Duration;
    use tokio::net::TcpListener;

    let up = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let up_addr = up.local_addr().unwrap();
    let (first_tx, first_rx) = tokio::sync::oneshot::channel::<usize>();
    let total = 100_000usize;
    let upstream_task = tokio::spawn(async move {
        let (mut s, _) = up.accept().await.unwrap();
        let mut got = Vec::new();
        let mut buf = [0u8; 8192];
        let mut first_tx = Some(first_tx);
        loop {
            let n = s.read(&mut buf).await.unwrap_or(0);
            if n == 0 {
                break;
            }
            got.extend_from_slice(&buf[..n]);
            if let Some(h) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                let body = got.len() - (h + 4);
                if body >= 1000
                    && let Some(tx) = first_tx.take()
                {
                    let _ = tx.send(body);
                }
                if body >= total {
                    let _ = s
                        .write_all(
                            b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                        )
                        .await;
                    break;
                }
            }
        }
    });
    let site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .proxy("/api", format!("http://{up_addr}"))
        .start()
        .await
        .unwrap();

    let mut c = TcpStream::connect(site.addr()).await.unwrap();
    let head = format!(
        "POST /api/up HTTP/1.1\r\nHost: front.test\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
    );
    c.write_all(head.as_bytes()).await.unwrap();
    c.write_all(&vec![b'a'; 2000]).await.unwrap();
    // The rest of the body is still unsent here. A proxy that buffers the whole body would show the upstream nothing.
    let seen = tokio::time::timeout(Duration::from_secs(5), first_rx)
        .await
        .expect("the upstream saw none of the body while the client was still sending")
        .unwrap();
    assert!(seen >= 1000, "{seen}");
    c.write_all(&vec![b'a'; total - 2000]).await.unwrap();
    let mut out = Vec::new();
    c.read_to_end(&mut out).await.unwrap();
    assert!(
        String::from_utf8_lossy(&out).contains("200"),
        "{:?}",
        String::from_utf8_lossy(&out)
    );
    upstream_task.await.unwrap();
}

#[tokio::test]
async fn options_and_head_are_forwarded_with_their_own_method() {
    let (up, calls) = upstream().await;
    let (_t, site) = front(&up, false).await;
    let r = raw(site.addr(), "OPTIONS", "/api/x", &[], b"").await;
    assert_eq!(r.status, 200);
    assert!(r.text().starts_with("OPTIONS /x\n"), "{}", r.text());
    // A HEAD has no body to read the method from: the upstream's own count shows it arrived.
    let before = calls.load(Ordering::SeqCst);
    let r = raw(site.addr(), "HEAD", "/api/x", &[], b"").await;
    assert_eq!(r.status, 200);
    assert_eq!(calls.load(Ordering::SeqCst), before + 1);
}

/// An address that no host answers (TEST-NET-1, RFC 5737): a connection to it hangs until a timeout. On a machine with no route at all the
/// connection fails at once instead, which is a 502 and says nothing about the timeout; the test then names that and stops.
#[tokio::test]
async fn a_connect_timeout_makes_a_504_and_not_a_hang() {
    let dead: std::net::SocketAddr = "192.0.2.1:81".parse().unwrap();
    let probe = tokio::time::timeout(Duration::from_millis(1500), TcpStream::connect(dead)).await;
    if probe.is_ok() {
        eprintln!(
            "a_connect_timeout_makes_a_504_and_not_a_hang: this machine refuses {dead} at once ({probe:?}), so a connect timeout cannot be observed here"
        );
        return;
    }
    let site = Site::new("front.test")
        .bind("127.0.0.1:0")
        .proxy_with(
            "/api",
            format!("http://{dead}"),
            ProxyOptions {
                connect_timeout: Duration::from_secs(1),
                ..Default::default()
            },
        )
        .start()
        .await
        .unwrap();
    let t = Instant::now();
    let r = raw(site.addr(), "GET", "/api/x", &[], b"").await;
    assert_eq!((r.status, r.text()), (504, "gateway timeout".into()));
    assert!(
        t.elapsed() < Duration::from_secs(4),
        "the 504 came only after {:?}",
        t.elapsed()
    );
}

#[tokio::test]
async fn a_method_outside_the_common_seven_is_refused_and_never_reaches_the_upstream() {
    let (up, calls) = upstream().await;
    let (_t, site) = front(&up, false).await;
    let before = calls.load(Ordering::SeqCst);
    for m in ["PROPFIND", "TRACE"] {
        let r = raw(site.addr(), m, "/api/x", &[], b"").await;
        eprintln!("{m} /api/x answered {}", r.status);
        assert!(
            matches!(r.status, 404 | 405 | 501),
            "{m} was answered {}: {}",
            r.status,
            r.text()
        );
    }
    assert_eq!(
        calls.load(Ordering::SeqCst),
        before,
        "an unusual method reached the upstream"
    );
}

#[test]
fn a_site_names_each_route_whose_connect_timeout_is_above_the_measured_limit() {
    use std::time::Duration;
    use webservant::ProxyOptions;
    let long = ProxyOptions {
        connect_timeout: Duration::from_secs(70),
        ..ProxyOptions::default()
    };
    let site = Site::new("localhost")
        .proxy_with("/slow", "http://127.0.0.1:1", long)
        .proxy("/plain", "http://127.0.0.1:1");
    let w = site.proxy_warnings();
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(w[0].contains("/slow") && w[0].contains("70s"), "{w:?}");
    assert!(!w[0].contains("/plain"), "{w:?}");
    assert!(Site::new("localhost").proxy_warnings().is_empty());
}
