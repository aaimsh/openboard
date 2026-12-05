//! A computer whose trusted certificates can't be loaded (a Linux system without its CA bundle,
//! here `SSL_CERT_FILE` naming a missing file): plain `http://` servers still work, and secure ones
//! are refused with the reason, rather than the program stopping (`reqwest::Client::new` panics
//! then). A binary of its own, since the trust is read once per process.
#![cfg(target_os = "linux")]

mod support;

use ob_sdk::{Client, SdkError};
use serde_json::Value;
use support::{Answer, acceptor, file, serve};
use uuid::Uuid;

#[tokio::test]
async fn without_trusted_certificates_http_still_works_and_https_says_why() {
    // SAFETY: the only test in this binary, on a single-threaded runtime, before anything reads
    // the environment.
    unsafe {
        std::env::set_var("SSL_CERT_FILE", file("missing.pem"));
        std::env::remove_var("SSL_CERT_DIR");
    }

    let api = serve(None, Answer::Json).await;
    let live = serve(None, Answer::WebSocket).await;
    let answer: Value = Client::new(format!("http://127.0.0.1:{api}")).get("/meta").await.expect("http");
    assert_eq!(answer["set_up"], true);
    Client::new(format!("http://127.0.0.1:{live}")).connect(Uuid::nil()).await.expect("ws");

    let trusted = acceptor("server.pem", "server-key.pem");
    let api = serve(Some(trusted.clone()), Answer::Json).await;
    let live = serve(Some(trusted), Answer::WebSocket).await;
    let refused = Client::new(format!("https://127.0.0.1:{api}")).get::<Value>("/meta").await.unwrap_err();
    assert!(matches!(&refused, SdkError::Tls(_)), "{refused:?}");
    assert!(refused.to_string().starts_with("this computer's trusted certificates couldn't be loaded"), "{refused}");
    let refused = Client::new(format!("https://127.0.0.1:{live}")).connect(Uuid::nil()).await.err().expect("refused");
    assert!(matches!(&refused, SdkError::Tls(_)), "{refused:?}");
}
