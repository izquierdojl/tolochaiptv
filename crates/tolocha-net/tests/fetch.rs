//! T052 — `UreqFetcher` against a local HTTP server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tolocha_core::ports::{CancelToken, FetchError, FetchRequest, Fetcher};
use tolocha_core::redact::SecretUrl;
use tolocha_net::{DEFAULT_USER_AGENT, Timeouts, UreqFetcher};

/// Serves one scripted response per connection and records the request headers.
struct Server {
    url: String,
    requests: Arc<Mutex<Vec<String>>>,
}

fn serve(responses: Vec<Vec<u8>>) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/list.m3u", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let log = requests.clone();
    std::thread::spawn(move || {
        for response in responses {
            let Ok((mut stream, _)) = listener.accept() else {
                return;
            };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut head = String::new();
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                head.push_str(&line);
            }
            log.lock().unwrap().push(head);
            let _ = stream.write_all(&response);
        }
    });
    Server { url, requests }
}

fn ok(body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

fn status(code: u16) -> Vec<u8> {
    format!("HTTP/1.1 {code} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes()
}

fn fetcher(retries: usize) -> UreqFetcher {
    let timeouts = Timeouts {
        connect: Duration::from_secs(2),
        per_read: Duration::from_millis(500),
        total: Some(Duration::from_secs(5)),
    };
    UreqFetcher::new(timeouts, vec![Duration::from_millis(10); retries])
}

fn req(url: &str) -> FetchRequest {
    FetchRequest {
        url: SecretUrl::new(url),
        user_agent: None,
        referrer: None,
    }
}

fn read_all(f: &UreqFetcher, r: &FetchRequest) -> Result<String, FetchError> {
    let mut body = String::new();
    f.open(r, &CancelToken::new())?
        .read_to_string(&mut body)
        .unwrap();
    Ok(body)
}

#[test]
fn streams_the_body_with_default_user_agent() {
    let server = serve(vec![ok("#EXTM3U\n")]);
    assert_eq!(
        read_all(&fetcher(0), &req(&server.url)).unwrap(),
        "#EXTM3U\n"
    );
    let head = server.requests.lock().unwrap()[0].to_lowercase();
    assert!(head.contains(&format!(
        "user-agent: {}",
        DEFAULT_USER_AGENT.to_lowercase()
    )));
}

#[test]
fn sends_user_agent_and_referer() {
    let server = serve(vec![ok("x")]);
    let mut r = req(&server.url);
    r.user_agent = Some("Box/1".into());
    r.referrer = Some("http://ref.example/".into());
    read_all(&fetcher(0), &r).unwrap();
    let head = server.requests.lock().unwrap()[0].to_lowercase();
    assert!(head.contains("user-agent: box/1"));
    assert!(head.contains("referer: http://ref.example/"));
}

#[test]
fn client_errors_are_not_retried() {
    let server = serve(vec![status(404), ok("never")]);
    assert_eq!(
        read_all(&fetcher(2), &req(&server.url)),
        Err(FetchError::HttpStatus(404))
    );
    assert_eq!(server.requests.lock().unwrap().len(), 1);
}

#[test]
fn transient_errors_are_retried() {
    let server = serve(vec![status(503), status(502), ok("third time")]);
    assert_eq!(
        read_all(&fetcher(2), &req(&server.url)).unwrap(),
        "third time"
    );
    assert_eq!(server.requests.lock().unwrap().len(), 3);
}

#[test]
fn retries_are_bounded() {
    let server = serve(vec![status(500), status(500), status(500)]);
    assert_eq!(
        read_all(&fetcher(1), &req(&server.url)),
        Err(FetchError::HttpStatus(500))
    );
}

#[test]
fn unreachable_host() {
    let port = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let err = read_all(&fetcher(0), &req(&format!("http://127.0.0.1:{port}/x"))).unwrap_err();
    if cfg!(windows) {
        // Windows retries the SYN to a closed port for about 2 s, so the short connect
        // timeout of the test may fire first. Both mean "not reachable" to the user.
        assert!(
            matches!(err, FetchError::Unreachable | FetchError::Timeout),
            "{err:?}"
        );
    } else {
        assert_eq!(err, FetchError::Unreachable);
    }
}

#[test]
fn stalled_server_times_out() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/slow", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let conn = listener.accept();
        std::thread::sleep(Duration::from_secs(3));
        drop(conn);
    });
    let start = Instant::now();
    assert_eq!(read_all(&fetcher(0), &req(&url)), Err(FetchError::Timeout));
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn cancelled_before_open() {
    let cancel = CancelToken::new();
    cancel.cancel();
    assert!(matches!(
        fetcher(0).open(&req("http://127.0.0.1:1/x"), &cancel),
        Err(FetchError::Cancelled)
    ));
}

#[test]
fn errors_never_contain_the_url() {
    let server = serve(vec![status(401)]);
    let secret = format!("{}?username=juan&password=s3cr3t", server.url);
    let err = read_all(&fetcher(0), &req(&secret)).unwrap_err();
    assert!(!format!("{err} {err:?}").contains("s3cr3t"));
}

/// Specification 005, SC-011 and research.md R-54: a check gives up after 10 s and is not
/// repeated; a large package has no overall limit, only 20 s for each read.
#[test]
fn checks_and_packages_have_their_own_limits() {
    assert_eq!(
        Timeouts::CHECK.total,
        Some(tolocha_core::release::CHECK_LIMIT)
    );
    assert_eq!(Timeouts::PACKAGE.total, None);
    assert_eq!(Timeouts::PACKAGE.per_read, Duration::from_secs(20));
    assert_eq!(Timeouts::PLAYLIST.total, Some(Duration::from_secs(120)));
    let server = serve(vec![status(503), ok("late")]);
    let check = UreqFetcher::for_releases();
    assert_eq!(
        read_all(&check, &req(&server.url)),
        Err(FetchError::HttpStatus(503))
    );
}

/// A package that arrives slowly, for longer than a read may wait, still arrives whole.
#[test]
fn a_slow_download_without_overall_limit_completes() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/a.apk", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        let (mut client, _) = listener.accept().unwrap();
        let mut request = [0; 1024];
        let _ = client.read(&mut request);
        client
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\n")
            .unwrap();
        for _ in 0..6 {
            std::thread::sleep(Duration::from_millis(100));
            client.write_all(b"x").unwrap();
        }
    });
    let fetcher = UreqFetcher::new(
        Timeouts {
            connect: Duration::from_secs(2),
            per_read: Duration::from_millis(300),
            total: None,
        },
        Vec::new(),
    );
    assert_eq!(read_all(&fetcher, &req(&url)).unwrap(), "xxxxxx");
}
