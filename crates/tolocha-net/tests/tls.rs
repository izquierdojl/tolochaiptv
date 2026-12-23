//! A real TLS handshake against a server whose certificate the system does not trust: the
//! fetcher reports the certificate, not "no connection" (FR-010, research.md R-23).
//!
//! The server is `openssl s_server` with a throw-away self-signed certificate; the test is
//! skipped where `openssl` is not installed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::net::TcpListener;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use tolocha_core::model::CertificateProblem;
use tolocha_core::ports::{CancelToken, FetchError, FetchRequest, Fetcher};
use tolocha_core::redact::SecretUrl;
use tolocha_net::{Timeouts, UreqFetcher};

/// Kills the server when the test ends, even if it fails.
struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn free_port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// Starts a TLS server with a self-signed certificate for `localhost`, or `None` without openssl.
fn self_signed_server() -> Option<(Server, u16)> {
    let dir = std::env::temp_dir().join(format!("tolocha-tls-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let (key, cert) = (dir.join("key.pem"), dir.join("cert.pem"));
    let made = Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
        ])
        .args([
            "-subj",
            "/CN=localhost",
            "-addext",
            "subjectAltName=DNS:localhost",
        ])
        .arg("-keyout")
        .arg(&key)
        .arg("-out")
        .arg(&cert)
        .stderr(Stdio::null())
        .status()
        .ok()?;
    if !made.success() {
        return None;
    }
    let port = free_port();
    let child = Command::new("openssl")
        .args(["s_server", "-quiet", "-www", "-accept", &port.to_string()])
        .arg("-key")
        .arg(&key)
        .arg("-cert")
        .arg(&cert)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    std::thread::sleep(Duration::from_millis(500));
    Some((Server(child), port))
}

#[test]
fn a_self_signed_certificate_is_reported_as_such() {
    let Some((_server, port)) = self_signed_server() else {
        eprintln!("openssl is not installed: skipped");
        return;
    };
    let fetcher = UreqFetcher::new(
        Timeouts {
            connect: Duration::from_secs(2),
            per_read: Duration::from_secs(2),
            total: Some(Duration::from_secs(5)),
        },
        vec![Duration::from_millis(10); 2],
    );
    let request = FetchRequest {
        url: SecretUrl::new(format!("https://localhost:{port}/list.m3u")),
        user_agent: None,
        referrer: None,
    };

    let result = fetcher.open(&request, &CancelToken::new());

    match result {
        Err(FetchError::Certificate(CertificateProblem::UnknownIssuer)) => {}
        Err(other) => panic!("expected an unknown issuer, got {other:?}"),
        Ok(_) => panic!("a self-signed certificate must be refused"),
    }
}
