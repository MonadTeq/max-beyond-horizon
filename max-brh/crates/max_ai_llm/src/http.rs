//! The HTTP transport seam: one POST, one response, no async runtime.
//!
//! The adapter deliberately does not depend on an HTTP client crate:
//!
//! * the project's dependency policy keeps the TLS/C stack out of a default build
//!   (`max_net/Cargo.toml`, the `tls` feature comment), and every general-purpose Rust
//!   HTTP client either drags in TLS by default or brings an async runtime this crate
//!   does not need — the adapter already owns a worker thread, which *is* the
//!   non-blocking boundary of §4.1/N6;
//! * the wire is small and fixed: `POST <base>/chat/completions` with a JSON body,
//!   `Connection: close`, and a JSON body back. [`TcpHttpTransport`] implements exactly
//!   that (HTTP/1.1, `Content-Length` or chunked, read-to-close).
//!
//! Two implementations ship:
//!
//! | transport | speaks | use |
//! |---|---|---|
//! | [`TcpHttpTransport`] | `http://` always; `https://` with the `tls` cargo feature | real providers and the mock server of the gates |
//! | [`MockTransport`] | injected canned responses | unit/integration tests: timeouts, 429, malformed bodies, request capture |
//!
//! An `https://` endpoint without the feature is a configuration the host must solve by
//! enabling `tls` or by injecting its own [`HttpTransport`] — the error says exactly
//! that instead of failing at the socket.

use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// One HTTP request the client sends.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpRequest {
    /// Absolute URL (`http://host:port/path`).
    pub url: String,
    /// Extra headers (`Authorization`, `Content-Type` is added by the transport).
    pub headers: Vec<(String, String)>,
    /// JSON body.
    pub body: String,
    /// Total budget of the round trip.
    pub timeout: Duration,
}

/// One HTTP response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    /// Status code (`200`, `429`, `500`, …).
    pub status: u16,
    /// Response body (JSON for a chat completion).
    pub body: String,
}

/// Why a round trip did not produce a response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransportError {
    /// The request did not complete inside its budget.
    Timeout,
    /// Socket/DNS/TLS failure.
    Io(String),
    /// The peer answered something that is not HTTP/1.1.
    Protocol(String),
    /// The URL scheme the built-in transport cannot speak (`https://` without `tls`).
    UnsupportedScheme(String),
}

impl std::fmt::Display for TransportError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Timeout => formatter.write_str("the HTTP request timed out"),
            Self::Io(message) => write!(formatter, "the HTTP connection failed: {message}"),
            Self::Protocol(message) => {
                write!(formatter, "the HTTP response is malformed: {message}")
            }
            Self::UnsupportedScheme(message) => formatter.write_str(message),
        }
    }
}

impl std::error::Error for TransportError {}

/// One synchronous HTTP POST — the only I/O surface of the adapter.
///
/// Implementations must be thread-safe (`Send + Sync`): the adapter calls them from its
/// worker thread while the host may inspect the same value.
pub trait HttpTransport: Send + Sync {
    /// Sends `request` and returns the response, or why there is none.
    fn post_json(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError>;

    /// Whether this transport can speak `https://`.
    ///
    /// The built-in one can only with the `tls` cargo feature (the default build stays
    /// free of the C/asm crypto stack, the policy `max_net` follows); an injected
    /// transport reports its own capability, and an `https://` provider on a transport
    /// that cannot is refused at `configure` instead of at the first call.
    fn supports_https(&self) -> bool {
        false
    }
}

/// Largest response body the transport accepts (a runaway reply must not eat memory).
pub const MAX_RESPONSE_BYTES: usize = 1 << 20;

/// The built-in transport: HTTP/1.1 over a plain socket.
#[derive(Debug, Clone, Copy, Default)]
pub struct TcpHttpTransport;

impl TcpHttpTransport {
    /// A transport with the defaults.
    pub const fn new() -> Self {
        Self
    }
}

impl HttpTransport for TcpHttpTransport {
    fn post_json(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        let url = parse_url(&request.url)?;
        let deadline = Instant::now() + request.timeout;
        let payload = build_request(&url, request);

        match url.scheme.as_str() {
            "http" => {
                let mut stream = connect(&url, request.timeout)?;
                let _ = stream.write_all(payload.as_bytes());
                let _ = stream.flush();

                read_response(&mut stream, deadline)
            }
            "https" => exchange_tls(&url, &payload, deadline, request.timeout),
            other => Err(TransportError::UnsupportedScheme(format!(
                "unsupported URL scheme {other}: use http:// or https://"
            ))),
        }
    }

    fn supports_https(&self) -> bool {
        cfg!(feature = "tls")
    }
}

/// A parsed absolute URL (`http`/`https`, no userinfo, no query).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Url {
    scheme: String,
    host: String,
    port: u16,
    path: String,
}

impl Url {
    fn host_header(&self) -> String {
        if (self.scheme == "http" && self.port == 80)
            || (self.scheme == "https" && self.port == 443)
        {
            return self.host.clone();
        }

        format!("{}:{}", self.host, self.port)
    }
}

fn parse_url(url: &str) -> Result<Url, TransportError> {
    let (scheme, rest) = url
        .split_once("://")
        .ok_or_else(|| TransportError::UnsupportedScheme(format!("not an absolute URL: {url}")))?;

    let scheme = scheme.to_ascii_lowercase();

    if scheme != "http" && scheme != "https" {
        return Err(TransportError::UnsupportedScheme(format!(
            "unsupported URL scheme {scheme}: use http:// or https://"
        )));
    }

    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };

    if authority.is_empty() {
        return Err(TransportError::UnsupportedScheme(format!(
            "the URL has no host: {url}"
        )));
    }

    if authority.contains('@') {
        return Err(TransportError::UnsupportedScheme(
            "userinfo in the URL is not supported".to_string(),
        ));
    }

    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) if !host.ends_with(']') => {
            let port = port
                .parse::<u16>()
                .map_err(|_| TransportError::UnsupportedScheme(format!("invalid port in {url}")))?;

            (host.to_string(), port)
        }
        _ => (
            authority.to_string(),
            if scheme == "https" { 443 } else { 80 },
        ),
    };

    if host.is_empty() {
        return Err(TransportError::UnsupportedScheme(format!(
            "the URL has no host: {url}"
        )));
    }

    Ok(Url {
        scheme,
        host,
        port,
        path: path.to_string(),
    })
}

fn build_request(url: &Url, request: &HttpRequest) -> String {
    let mut head = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nAccept: application/json\r\nUser-Agent: max-brh-ai/{}\r\nConnection: close\r\n",
        url.path,
        url.host_header(),
        request.body.len(),
        env!("CARGO_PKG_VERSION"),
    );

    for (name, value) in &request.headers {
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    }

    head.push_str("\r\n");
    head.push_str(&request.body);

    head
}

fn connect(url: &Url, timeout: Duration) -> Result<TcpStream, TransportError> {
    let address = format!("{}:{}", url.host, url.port);
    let mut addresses = address
        .to_socket_addrs()
        .map_err(|error| TransportError::Io(format!("{address}: {error}")))?;
    let socket = addresses
        .next()
        .ok_or_else(|| TransportError::Io(format!("{address}: no address")))?;

    let stream = TcpStream::connect_timeout(&socket, timeout).map_err(|error| {
        if error.kind() == std::io::ErrorKind::TimedOut {
            TransportError::Timeout
        } else {
            TransportError::Io(format!("{address}: {error}"))
        }
    })?;

    stream
        .set_read_timeout(Some(timeout))
        .map_err(|error| TransportError::Io(error.to_string()))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|error| TransportError::Io(error.to_string()))?;
    let _ = stream.set_nodelay(true);

    Ok(stream)
}

/// Exchanges the request over TLS (cargo feature `tls`; rustls, no async runtime).
#[cfg(feature = "tls")]
fn exchange_tls(
    url: &Url,
    payload: &str,
    deadline: Instant,
    timeout: Duration,
) -> Result<HttpResponse, TransportError> {
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());

    let config = rustls::ClientConfig::builder()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let server_name = rustls::pki_types::ServerName::try_from(url.host.clone())
        .map_err(|error| TransportError::Io(format!("invalid TLS server name: {error}")))?;
    let connection = rustls::ClientConnection::new(std::sync::Arc::new(config), server_name)
        .map_err(|error| TransportError::Io(format!("TLS setup: {error}")))?;

    let socket = connect(url, timeout)?;
    let mut stream = rustls::StreamOwned::new(connection, socket);

    stream
        .write_all(payload.as_bytes())
        .map_err(|error| TransportError::Io(format!("TLS write: {error}")))?;
    stream
        .flush()
        .map_err(|error| TransportError::Io(format!("TLS flush: {error}")))?;
    // `deadline` is the total budget; the socket read timeout bounds each read.
    let _ = deadline;

    read_response(&mut stream, deadline)
}

/// Without the feature the built-in transport refuses `https://` with a configuration
/// hint — the host either enables `tls` or injects its own transport.
#[cfg(not(feature = "tls"))]
fn exchange_tls(
    _url: &Url,
    _payload: &str,
    _deadline: Instant,
    _timeout: Duration,
) -> Result<HttpResponse, TransportError> {
    Err(TransportError::UnsupportedScheme(
        "https:// needs the `tls` cargo feature of max_ai_llm or an injected HttpTransport"
            .to_string(),
    ))
}

/// Reads one HTTP/1.1 response: status line, headers, body (length or chunked).
fn read_response<S: Read>(
    stream: &mut S,
    deadline: Instant,
) -> Result<HttpResponse, TransportError> {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];
    let mut header_end: Option<usize> = None;

    loop {
        if Instant::now() > deadline {
            return Err(TransportError::Timeout);
        }

        let read = match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Err(TransportError::Timeout);
            }
            Err(error) => return Err(TransportError::Io(error.to_string())),
        };

        buffer.extend_from_slice(&chunk[..read]);

        if header_end.is_none() {
            header_end = find_subslice(&buffer, b"\r\n\r\n").map(|index| index + 4);
        }

        if let Some(end) = header_end {
            if let Some(length) = content_length(&buffer[..end])? {
                if buffer.len() >= end + length {
                    break;
                }
            }

            if is_chunked(&buffer[..end]) && chunked_complete(&buffer[end..]) {
                break;
            }
        }

        if buffer.len() > MAX_RESPONSE_BYTES {
            return Err(TransportError::Protocol(format!(
                "the response body exceeds {MAX_RESPONSE_BYTES} bytes"
            )));
        }
    }

    let Some(end) = header_end.or_else(|| find_subslice(&buffer, b"\r\n\r\n").map(|i| i + 4))
    else {
        return Err(TransportError::Protocol(
            "no HTTP header terminator in the response".to_string(),
        ));
    };

    let head = std::str::from_utf8(&buffer[..end])
        .map_err(|_| TransportError::Protocol("the HTTP headers are not UTF-8".to_string()))?;

    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| TransportError::Protocol("no status line".to_string()))?;

    let body_bytes = &buffer[end..];
    let body = if is_chunked(head.as_bytes()) {
        decode_chunked(body_bytes)?
    } else if let Some(length) = content_length(head.as_bytes())? {
        body_bytes[..body_bytes.len().min(length)].to_vec()
    } else {
        body_bytes.to_vec()
    };

    let body = String::from_utf8_lossy(&body).into_owned();

    Ok(HttpResponse { status, body })
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn header_value<'a>(head: &'a [u8], name: &str) -> Option<&'a str> {
    let head = std::str::from_utf8(head).ok()?;

    head.lines().skip(1).find_map(|line| {
        let (key, value) = line.split_once(':')?;

        if key.trim().eq_ignore_ascii_case(name) {
            Some(value.trim())
        } else {
            None
        }
    })
}

fn content_length(head: &[u8]) -> Result<Option<usize>, TransportError> {
    match header_value(head, "content-length") {
        None => Ok(None),
        Some(value) => value
            .parse::<usize>()
            .map(Some)
            .map_err(|_| TransportError::Protocol(format!("invalid Content-Length {value}"))),
    }
}

fn is_chunked(head: &[u8]) -> bool {
    header_value(head, "transfer-encoding")
        .map(|value| value.to_ascii_lowercase().contains("chunked"))
        .unwrap_or(false)
}

fn chunked_complete(body: &[u8]) -> bool {
    // The terminating zero-length chunk is the last `0\r\n\r\n` sequence.
    find_subslice(body, b"0\r\n\r\n").is_some()
}

fn decode_chunked(body: &[u8]) -> Result<Vec<u8>, TransportError> {
    let mut out = Vec::new();
    let mut position = 0usize;

    loop {
        let Some(line_end) = find_subslice(&body[position..], b"\r\n") else {
            break;
        };
        let line = &body[position..position + line_end];
        let size_text = std::str::from_utf8(line)
            .map_err(|_| TransportError::Protocol("chunk size is not UTF-8".to_string()))?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_text, 16)
            .map_err(|_| TransportError::Protocol(format!("invalid chunk size {size_text}")))?;

        position += line_end + 2;

        if size == 0 {
            break;
        }

        let end = position + size;

        if end > body.len() {
            return Err(TransportError::Protocol(
                "the chunked body is truncated".to_string(),
            ));
        }

        out.extend_from_slice(&body[position..end]);
        position = end + 2; // the chunk's trailing CRLF
    }

    Ok(out)
}

/// One canned answer of [`MockTransport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockResponse {
    /// Status code.
    pub status: u16,
    /// Body text.
    pub body: String,
    /// Simulated latency (the client's own timeout is not applied to a mock's sleep:
    /// the transport returns after it; a timeout test uses [`TransportError::Timeout`] or
    /// the real TCP mock server).
    pub delay: Duration,
}

impl MockResponse {
    /// A `200` with a JSON body.
    pub fn json(body: impl Into<String>) -> Self {
        Self {
            status: 200,
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    /// A response with an explicit status.
    pub fn status(status: u16, body: impl Into<String>) -> Self {
        Self {
            status,
            body: body.into(),
            delay: Duration::ZERO,
        }
    }

    /// The same response after `delay`.
    pub fn with_delay(mut self, delay: Duration) -> Self {
        self.delay = delay;

        self
    }
}

/// An injectable transport: canned responses (or transport errors) and a request log.
///
/// The mock lives in the crate (not behind `#[cfg(test)]`) on purpose: it is the seam
/// the design names for tests without a real API, and an adapter-level integration test
/// (a separate binary) must be able to use it.
#[derive(Debug, Default)]
pub struct MockTransport {
    responses: Mutex<VecDeque<Result<MockResponse, TransportError>>>,
    requests: Mutex<Vec<HttpRequest>>,
}

impl MockTransport {
    /// A transport that answers the queued responses in order.
    pub fn new(responses: Vec<MockResponse>) -> Self {
        let transport = Self::default();

        for response in responses {
            transport.push_response(response);
        }

        transport
    }

    /// A transport whose every request fails with `error`.
    pub fn failing(error: TransportError) -> Self {
        let transport = Self::default();
        transport.push_error(error);

        transport
    }

    /// Appends one canned response.
    pub fn push_response(&self, response: MockResponse) {
        self.responses
            .lock()
            .expect("the mock response queue is never poisoned")
            .push_back(Ok(response));
    }

    /// Appends one transport error.
    pub fn push_error(&self, error: TransportError) {
        self.responses
            .lock()
            .expect("the mock response queue is never poisoned")
            .push_back(Err(error));
    }

    /// The requests the client sent, in order.
    pub fn requests(&self) -> Vec<HttpRequest> {
        self.requests
            .lock()
            .expect("the mock request log is never poisoned")
            .clone()
    }

    /// How many requests the client sent.
    pub fn request_count(&self) -> usize {
        self.requests
            .lock()
            .expect("the mock request log is never poisoned")
            .len()
    }
}

impl HttpTransport for MockTransport {
    fn post_json(&self, request: &HttpRequest) -> Result<HttpResponse, TransportError> {
        self.requests
            .lock()
            .expect("the mock request log is never poisoned")
            .push(request.clone());

        let next = self
            .responses
            .lock()
            .expect("the mock response queue is never poisoned")
            .pop_front();

        match next {
            Some(Ok(response)) => {
                if !response.delay.is_zero() {
                    std::thread::sleep(response.delay);
                }

                Ok(HttpResponse {
                    status: response.status,
                    body: response.body,
                })
            }
            Some(Err(error)) => Err(error),
            // No scripted answer left: the mock refuses like a dead endpoint would.
            None => Err(TransportError::Io(
                "the mock transport has no scripted response left".to_string(),
            )),
        }
    }

    // The mock is a fake: it stands in for whatever transport the host would inject,
    // including an HTTPS one.
    fn supports_https(&self) -> bool {
        true
    }
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
