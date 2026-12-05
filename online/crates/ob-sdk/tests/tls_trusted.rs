//! Secure servers: the REST client and the live connection both speak TLS (`https://`, `wss://`)
//! and both check the server's certificate against the ones this computer trusts. On Linux those
//! come from `SSL_CERT_FILE` when it is set, so here only the test CA (`tests/tls/ca.pem`) is
//! trusted. A binary of its own, since the trust is read once per process.
#![cfg(target_os = "linux")]

mod support;

use ob_sdk::{Client, SdkError};
use serde_json::Value;
use support::{Answer, acceptor, file, serve};
use uuid::Uuid;

#[tokio::test]
async fn secure_servers_are_reached_and_their_certificates_checked() {
    // SAFETY: the only test in this binary, on a single-threaded runtime, before anything reads
    // the environment.
    unsafe {
        std::env::set_var("SSL_CERT_FILE", file("ca.pem"));
        std::env::remove_var("SSL_CERT_DIR");
    }

    // A certificate the trusted CA signed: both connect.
    let trusted = acceptor("server.pem", "server-key.pem");
    let api = serve(Some(trusted.clone()), Answer::Json).await;
    let live = serve(Some(trusted), Answer::WebSocket).await;
    let answer: Value = Client::new(format!("https://127.0.0.1:{api}")).get("/meta").await.expect("https");
    assert_eq!(answer["set_up"], true);
    Client::new(format!("https://127.0.0.1:{live}/")).connect(Uuid::nil()).await.expect("wss");

    // A certificate that signed itself: both refuse, and say it's the certificate.
    let stranger = acceptor("stranger.pem", "stranger-key.pem");
    let api = serve(Some(stranger.clone()), Answer::Json).await;
    let live = serve(Some(stranger), Answer::WebSocket).await;
    let refused = Client::new(format!("https://127.0.0.1:{api}")).get::<Value>("/meta").await.unwrap_err();
    assert!(matches!(&refused, SdkError::Network(why) if why.contains("certificate")), "{refused:?}");
    let refused = Client::new(format!("https://127.0.0.1:{live}")).connect(Uuid::nil()).await.err().expect("refused");
    assert!(matches!(&refused, SdkError::Network(why) if why.contains("certificate")), "{refused:?}");
}
