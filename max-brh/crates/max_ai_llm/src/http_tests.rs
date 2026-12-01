//! Unit tests of the transport seam: URL parsing, HTTP/1.1 framing, timeouts, the mock.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;

use crate::http::{
    HttpRequest, HttpTransport, MockResponse, MockTransport, TcpHttpTransport, TransportError,
};

fn request(url: &str, timeout_ms: u64) -> HttpRequest {
    HttpRequest {
        url: url.to_string(),
        headers: vec![("Authorization".to_string(), "Bearer test".to_string())],
        body: r#"{"model":"m"}"#.to_string(),
        timeout: std::time::Duration::from_millis(timeout_ms),
    }
}

/// A one-shot server: reads the request, writes `response` after `delay`.
fn serve_once(response: &'static str, delay_ms: u64) -> (u16, thread::JoinHandle<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
    let port = listener.local_addr().expect("an address").port();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("one client");
        let mut buffer = [0u8; 4096];
        let read = stream.read(&mut buffer).unwrap_or(0);

        if delay_ms > 0 {
            thread::sleep(std::time::Duration::from_millis(delay_ms));
        }

        let _ = stream.write_all(response.as_bytes());
        let _ = stream.flush();

        String::from_utf8_lossy(&buffer[..read]).into_owned()
    });

    (port, handle)
}

#[test]
fn a_plain_response_is_read_with_its_status_and_body() {
    let (port, server) = serve_once(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 13\r\n\r\n{\"ok\":true}\r\n",
        0,
    );
    let transport = TcpHttpTransport::new();
    let response = transport
        .post_json(&request(
            &format!("http://127.0.0.1:{port}/v1/chat/completions"),
            2_000,
        ))
        .expect("the server answers");

    assert_eq!(response.status, 200);
    assert_eq!(response.body, "{\"ok\":true}\r\n");

    let seen = server.join().expect("the server thread");

    assert!(seen.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"));
    assert!(seen.contains("Host: 127.0.0.1:"));
    assert!(seen.contains("Authorization: Bearer test"));
    assert!(seen.contains("Content-Length: 13"));
    assert!(seen.contains("Connection: close"));
}

#[test]
fn a_chunked_response_is_decoded() {
    let (port, server) = serve_once(
        "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{\"a\":\r\n2\r\n1}\r\n0\r\n\r\n",
        0,
    );
    let transport = TcpHttpTransport::new();
    let response = transport
        .post_json(&request(&format!("http://127.0.0.1:{port}/"), 2_000))
        .expect("chunked answer");

    assert_eq!(response.body, "{\"a\":1}");

    let _ = server.join();
}

#[test]
fn a_slow_server_is_a_timeout() {
    let (port, server) = serve_once("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}", 500);
    let transport = TcpHttpTransport::new();
    let error = transport
        .post_json(&request(&format!("http://127.0.0.1:{port}/"), 80))
        .expect_err("80 ms budget, 500 ms answer");

    assert_eq!(error, TransportError::Timeout);

    let _ = server.join();
}

#[test]
fn a_closed_port_does_not_produce_a_response() {
    // Bind and drop the listener: the port is (almost certainly) closed. Depending on
    // the platform and on the scheduler the connect is refused (`Io`) or blocks until
    // the budget expires (`Timeout`) — both mean "no HTTP response", which is what the
    // client must turn into a fallback trigger.
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        listener.local_addr().expect("address").port()
    };
    let transport = TcpHttpTransport::new();
    let error = transport
        .post_json(&request(&format!("http://127.0.0.1:{port}/"), 200))
        .expect_err("nothing listens");

    assert!(
        matches!(error, TransportError::Io(_) | TransportError::Timeout),
        "got {error}"
    );
}

#[test]
fn an_unknown_scheme_is_refused_before_the_socket() {
    let transport = TcpHttpTransport::new();
    let error = transport
        .post_json(&request("ftp://example.invalid/v1", 100))
        .expect_err("ftp is not HTTP");

    assert!(matches!(error, TransportError::UnsupportedScheme(_)));
}

#[cfg(not(feature = "tls"))]
#[test]
fn https_needs_the_feature_or_an_injected_transport() {
    let transport = TcpHttpTransport::new();
    let error = transport
        .post_json(&request(
            "https://api.deepseek.com/v1/chat/completions",
            100,
        ))
        .expect_err("the default build has no TLS");

    match error {
        TransportError::UnsupportedScheme(message) => {
            assert!(message.contains("tls"), "{message}");
        }
        other => panic!("expected a configuration hint, got {other}"),
    }

    assert!(!transport.supports_https());
}

#[test]
fn the_mock_answers_in_order_and_logs_the_requests() {
    let transport = MockTransport::new(vec![
        MockResponse::json("first"),
        MockResponse::status(429, "slow down"),
    ]);
    let first = transport
        .post_json(&request("http://mock/v1", 100))
        .expect("first response");
    let second = transport
        .post_json(&request("http://mock/v1", 100))
        .expect("second response");

    assert_eq!((first.status, first.body.as_str()), (200, "first"));
    assert_eq!((second.status, second.body.as_str()), (429, "slow down"));
    assert_eq!(transport.request_count(), 2);
    assert_eq!(transport.requests()[0].body, "{\"model\":\"m\"}");

    let third = transport.post_json(&request("http://mock/v1", 100));

    assert!(third.is_err(), "the mock is drained");
}

#[test]
fn a_mock_error_is_reported_as_given() {
    let transport = MockTransport::failing(TransportError::Timeout);
    let error = transport
        .post_json(&request("http://mock/v1", 100))
        .expect_err("scripted failure");

    assert_eq!(error, TransportError::Timeout);
}

#[test]
fn the_mock_stands_in_for_any_scheme() {
    assert!(MockTransport::default().supports_https());
}
