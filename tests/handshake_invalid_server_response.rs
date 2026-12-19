#![cfg(feature = "client")]

use std::time::Duration;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt, duplex},
    time::timeout,
};
use tokio_websockets::{ClientBuilder, Error, upgrade::Error as UpgradeError};

const TIMEOUT: Duration = Duration::from_secs(5);

#[tokio::test]
async fn oversized_websocket_accept_is_rejected_without_panicking() {
    let (client_stream, mut server_stream) = duplex(1024);
    let builder = ClientBuilder::new().uri("ws://localhost/").unwrap();

    let client = async move { timeout(TIMEOUT, builder.connect_on(client_stream)).await };
    let server = async move {
        let mut request = Vec::new();
        let mut buffer = [0u8; 512];
        while !request.windows(4).any(|window| window == b"\r\n\r\n") {
            let read = server_stream.read(&mut buffer).await.unwrap();
            assert_ne!(read, 0, "client closed before sending the upgrade request");
            request.extend_from_slice(&buffer[..read]);
        }

        // Valid base64 that decodes to more than 20 bytes.
        let ws_accept = "A".repeat(100);
        let response = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {ws_accept}\r\n\r\n"
        );
        server_stream.write_all(response.as_bytes()).await.unwrap();
    };

    let (result, ()) = tokio::join!(client, server);
    let error = result
        .expect("handshake timed out")
        .expect_err("oversized Sec-WebSocket-Accept must be rejected");
    assert!(
        matches!(error, Error::Upgrade(UpgradeError::WrongWebSocketAccept)),
        "unexpected error: {error:?}"
    );
}
