#![cfg(feature = "server")]

use std::time::Duration;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, duplex},
    time::timeout,
};
use tokio_websockets::{Error, ServerBuilder, upgrade::Error as UpgradeError};

const TIMEOUT: Duration = Duration::from_secs(5);

/// Minimal HTTP/1.1 request with an arbitrary request-target, without any
/// WebSocket upgrade headers.
fn raw_request(target: &[u8]) -> Vec<u8> {
    let mut request = Vec::with_capacity(target.len() + 32);
    request.extend_from_slice(b"GET ");
    request.extend_from_slice(target);
    request.extend_from_slice(b" HTTP/1.1\r\nHost: localhost\r\n\r\n");
    request
}

/// Full WebSocket upgrade request with an arbitrary request-target.
fn ws_request(target: &[u8]) -> Vec<u8> {
    let mut request = Vec::with_capacity(target.len() + 160);
    request.extend_from_slice(b"GET ");
    request.extend_from_slice(target);
    request.extend_from_slice(
        b" HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n",
    );
    request
}

#[tokio::test]
async fn malformed_request_targets_are_rejected_without_panicking() {
    let long_path = {
        let mut path = vec![b'a'; 65_535];
        path[0] = b'/';
        path
    };

    let targets: [&[u8]; 10] = [
        b"/<",
        b"/hello>world",
        b"/`",
        b"/?q=\"",
        b"http://[::1",
        b"http://exa[mple.com/",
        b"@",
        b"#",
        b"?",
        long_path.as_slice(),
    ];

    for target in targets {
        let (mut client, server) = duplex(128 * 1024);
        client.write_all(&raw_request(target)).await.unwrap();

        let result = timeout(TIMEOUT, ServerBuilder::new().accept(server))
            .await
            .expect("handshake timed out");

        let error = result.expect_err("malformed request target must be rejected");
        assert!(
            matches!(error, Error::Upgrade(UpgradeError::Parsing(_))),
            "unexpected error for target {target:?}: {error:?}"
        );

        let mut response = Vec::new();
        client.read_to_end(&mut response).await.unwrap();
        assert_eq!(response, b"HTTP/1.1 400 Bad Request\r\n\r\n");
    }
}

#[tokio::test]
async fn valid_handshake_is_still_accepted() {
    let (mut client, server) = duplex(1024);
    client.write_all(&ws_request(b"/chat")).await.unwrap();

    let (request, _stream) = timeout(TIMEOUT, ServerBuilder::new().accept(server))
        .await
        .expect("handshake timed out")
        .expect("valid handshake must be accepted");

    assert_eq!(request.uri().path(), "/chat");

    let mut response = [0u8; 256];
    let len = client.read(&mut response).await.unwrap();
    assert!(
        response[..len].starts_with(b"HTTP/1.1 101 Switching Protocols\r\n"),
        "unexpected response: {:?}",
        String::from_utf8_lossy(&response[..len])
    );
}
