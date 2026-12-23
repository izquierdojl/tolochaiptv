//! TolochaIPTV network access: [`Fetcher`] over `ureq` (research.md R-05).
//!
//! Blocking, streaming downloads on worker threads; no async runtime. Errors never carry URLs.
#![forbid(unsafe_code)]

use std::io::{self, Read};
use std::time::Duration;

use tolocha_core::model::CertificateProblem;
use tolocha_core::ports::{CancelToken, FetchError, FetchRequest, Fetcher};
use ureq::Agent;

/// Timeouts of one kind of download (research.md R-05).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timeouts {
    pub connect: Duration,
    pub per_read: Duration,
    /// `None`: a download may take as long as it keeps arriving.
    pub total: Option<Duration>,
}

impl Timeouts {
    pub const PLAYLIST: Self = Self {
        connect: Duration::from_secs(10),
        per_read: Duration::from_secs(20),
        total: Some(Duration::from_secs(120)),
    };
    pub const LOGO: Self = Self {
        connect: Duration::from_secs(5),
        per_read: Duration::from_secs(5),
        total: Some(Duration::from_secs(10)),
    };
    /// The check for a new version (specification 005, SC-011).
    pub const CHECK: Self = Self {
        connect: Duration::from_secs(5),
        per_read: Duration::from_secs(10),
        total: Some(tolocha_core::release::CHECK_LIMIT),
    };
    /// The package of a new version, well over 100 MB (research.md R-54).
    pub const PACKAGE: Self = Self {
        connect: Duration::from_secs(10),
        per_read: Duration::from_secs(20),
        total: None,
    };
}

/// Sent when neither the channel nor the playlist sets a User-Agent.
pub const DEFAULT_USER_AGENT: &str = concat!("TolochaIPTV/", env!("CARGO_PKG_VERSION"));

#[derive(Debug, Clone)]
pub struct UreqFetcher {
    agent: Agent,
    retry_delays: Vec<Duration>,
}

impl UreqFetcher {
    /// Playlist downloads: 2 retries after 1 s and 3 s, on transient errors only.
    pub fn for_playlists() -> Self {
        Self::new(
            Timeouts::PLAYLIST,
            vec![Duration::from_secs(1), Duration::from_secs(3)],
        )
    }

    /// Logo downloads: no retries.
    pub fn for_logos() -> Self {
        Self::new(Timeouts::LOGO, Vec::new())
    }

    /// The check for a new version: one attempt.
    pub fn for_releases() -> Self {
        Self::new(Timeouts::CHECK, Vec::new())
    }

    /// The package of a new version: not resumed, a cut starts again.
    pub fn for_packages() -> Self {
        Self::new(Timeouts::PACKAGE, Vec::new())
    }

    pub fn new(timeouts: Timeouts, retry_delays: Vec<Duration>) -> Self {
        let agent: Agent = Agent::config_builder()
            .timeout_connect(Some(timeouts.connect))
            .timeout_per_read(Some(timeouts.per_read))
            .timeout_global(timeouts.total)
            .user_agent(DEFAULT_USER_AGENT)
            .http_status_as_error(true)
            .tls_config(tls_config())
            .build()
            .into();
        Self {
            agent,
            retry_delays,
        }
    }

    fn open_once(&self, req: &FetchRequest) -> Result<ureq::Body, FetchError> {
        let mut request = self.agent.get(req.url.expose());
        if let Some(ua) = &req.user_agent {
            request = request.header("User-Agent", ua);
        }
        if let Some(referrer) = &req.referrer {
            request = request.header("Referer", referrer);
        }
        request
            .call()
            .map(|response| response.into_body())
            .map_err(map_error)
    }
}

impl Fetcher for UreqFetcher {
    fn open(
        &self,
        req: &FetchRequest,
        cancel: &CancelToken,
    ) -> Result<Box<dyn Read + Send>, FetchError> {
        let mut delays = self.retry_delays.iter();
        loop {
            if cancel.is_cancelled() {
                return Err(FetchError::Cancelled);
            }
            match self.open_once(req) {
                Ok(body) => {
                    return Ok(Box::new(CancellableReader {
                        inner: body.into_reader(),
                        cancel: cancel.clone(),
                    }));
                }
                Err(err) if is_transient(&err) => match delays.next() {
                    Some(delay) => sleep_unless_cancelled(*delay, cancel),
                    None => return Err(err),
                },
                Err(err) => return Err(err),
            }
        }
    }
}

fn tls_config() -> ureq::tls::TlsConfig {
    let builder = ureq::tls::TlsConfig::builder();
    #[cfg(not(target_os = "android"))]
    let builder = builder.root_certs(ureq::tls::RootCerts::PlatformVerifier);
    builder.build()
}

/// Connection problems, timeouts and server-side errors may go away by themselves.
fn is_transient(err: &FetchError) -> bool {
    match err {
        FetchError::Unreachable | FetchError::Timeout => true,
        FetchError::HttpStatus(code) => matches!(code, 408 | 429 | 500..=599),
        // A refused certificate does not get better by asking again.
        FetchError::Io | FetchError::Cancelled | FetchError::Certificate(_) => false,
    }
}

/// Why `rustls` refused the certificate, if the error is about the certificate. Other TLS
/// failures (an old protocol version, a closed handshake) are not.
fn certificate_problem(err: &rustls::Error) -> Option<CertificateProblem> {
    use rustls::CertificateError as C;
    let rustls::Error::InvalidCertificate(why) = err else {
        return None;
    };
    Some(match why {
        C::Expired | C::ExpiredContext { .. } | C::NotValidYet | C::NotValidYetContext { .. } => {
            CertificateProblem::Expired
        }
        C::UnknownIssuer => CertificateProblem::UnknownIssuer,
        C::NotValidForName | C::NotValidForNameContext { .. } => CertificateProblem::NameMismatch,
        // A self-signed certificate (the default of `openssl req -x509` is a CA one) is a CA
        // presented as the server. The verifier only hands it over as an opaque error, so it is
        // recognised by its name.
        C::Other(_) if format!("{why:?}").contains("CaUsedAsEndEntity") => {
            CertificateProblem::UnknownIssuer
        }
        _ => CertificateProblem::Other,
    })
}

fn map_error(err: ureq::Error) -> FetchError {
    match err {
        ureq::Error::Rustls(tls) => {
            certificate_problem(&tls).map_or(FetchError::Unreachable, FetchError::Certificate)
        }
        // The handshake runs while reading or writing, so its failure may come inside an `Io`.
        ureq::Error::Io(io) if io.get_ref().is_some_and(|e| e.is::<rustls::Error>()) => io
            .get_ref()
            .and_then(|e| e.downcast_ref::<rustls::Error>())
            .and_then(certificate_problem)
            .map_or(FetchError::Unreachable, FetchError::Certificate),
        ureq::Error::StatusCode(code) => FetchError::HttpStatus(code),
        ureq::Error::Timeout(_) => FetchError::Timeout,
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => FetchError::Unreachable,
        ureq::Error::Io(io) => match io.kind() {
            io::ErrorKind::TimedOut => FetchError::Timeout,
            io::ErrorKind::ConnectionRefused
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::NotConnected
            | io::ErrorKind::HostUnreachable
            | io::ErrorKind::NetworkUnreachable => FetchError::Unreachable,
            _ => FetchError::Io,
        },
        _ => FetchError::Io,
    }
}

fn sleep_unless_cancelled(total: Duration, cancel: &CancelToken) {
    const STEP: Duration = Duration::from_millis(50);
    let mut left = total;
    while !left.is_zero() && !cancel.is_cancelled() {
        let step = left.min(STEP);
        std::thread::sleep(step);
        left -= step;
    }
}

/// Stops a download as soon as the user cancels.
struct CancellableReader<R> {
    inner: R,
    cancel: CancelToken,
}

impl<R: Read> Read for CancellableReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.cancel.is_cancelled() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelled"));
        }
        self.inner.read(buf)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use rustls::CertificateError;

    use super::*;

    fn certificate(error: CertificateError) -> rustls::Error {
        rustls::Error::InvalidCertificate(error)
    }

    /// How the failure of the handshake reaches us when it happens while reading or writing.
    fn wrapped(error: rustls::Error) -> ureq::Error {
        ureq::Error::Io(io::Error::new(io::ErrorKind::InvalidData, error))
    }

    #[test]
    fn a_refused_certificate_says_why() {
        let cases = [
            (CertificateError::Expired, CertificateProblem::Expired),
            (CertificateError::NotValidYet, CertificateProblem::Expired),
            (
                CertificateError::UnknownIssuer,
                CertificateProblem::UnknownIssuer,
            ),
            (
                CertificateError::NotValidForName,
                CertificateProblem::NameMismatch,
            ),
            (CertificateError::BadSignature, CertificateProblem::Other),
            (CertificateError::Revoked, CertificateProblem::Other),
        ];
        for (error, problem) in cases {
            let direct = map_error(ureq::Error::Rustls(certificate(error.clone())));
            assert_eq!(direct, FetchError::Certificate(problem), "{error:?}");
            let inside_io = map_error(wrapped(certificate(error.clone())));
            assert_eq!(
                inside_io,
                FetchError::Certificate(problem),
                "{error:?} in io"
            );
        }
    }

    #[test]
    fn a_certificate_authority_presented_as_the_server_is_a_self_signed_one() {
        #[derive(Debug)]
        struct CaUsedAsEndEntity;
        impl std::fmt::Display for CaUsedAsEndEntity {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("a CA certificate was used as an end entity")
            }
        }
        impl std::error::Error for CaUsedAsEndEntity {}
        let other = |e: Box<dyn std::error::Error + Send + Sync>| {
            certificate(CertificateError::Other(rustls::OtherError(e.into())))
        };
        assert_eq!(
            map_error(ureq::Error::Rustls(other(Box::new(CaUsedAsEndEntity)))),
            FetchError::Certificate(CertificateProblem::UnknownIssuer)
        );
        let unrelated = io::Error::other("something else");
        assert_eq!(
            map_error(ureq::Error::Rustls(other(Box::new(unrelated)))),
            FetchError::Certificate(CertificateProblem::Other)
        );
    }

    #[test]
    fn other_tls_failures_are_not_certificate_problems() {
        let alert = rustls::Error::AlertReceived(rustls::AlertDescription::ProtocolVersion);
        assert_eq!(
            map_error(ureq::Error::Rustls(alert.clone())),
            FetchError::Unreachable
        );
        assert_eq!(map_error(wrapped(alert)), FetchError::Unreachable);
        assert_eq!(
            map_error(ureq::Error::Rustls(rustls::Error::HandshakeNotComplete)),
            FetchError::Unreachable
        );
    }

    #[test]
    fn network_errors_keep_their_mapping() {
        assert_eq!(
            map_error(ureq::Error::HostNotFound),
            FetchError::Unreachable
        );
        assert_eq!(
            map_error(ureq::Error::StatusCode(404)),
            FetchError::HttpStatus(404)
        );
        let reset = io::Error::from(io::ErrorKind::ConnectionReset);
        assert_eq!(map_error(ureq::Error::Io(reset)), FetchError::Unreachable);
        let other = io::Error::from(io::ErrorKind::InvalidData);
        assert_eq!(map_error(ureq::Error::Io(other)), FetchError::Io);
    }

    #[test]
    fn a_refused_certificate_is_never_retried() {
        let certificate = FetchError::Certificate(CertificateProblem::UnknownIssuer);
        assert!(!is_transient(&certificate));
    }
}
