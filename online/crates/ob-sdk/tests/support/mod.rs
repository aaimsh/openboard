//! Test servers for the TLS tests: each answers every connection one way, over TLS or not.
use std::sync::Arc;

use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio_rustls::TlsAcceptor;

/// A file in `tests/tls` (made by `tests/tls/make.py`).
pub fn file(name: &str) -> String {
    format!("{}/tests/tls/{name}", env!("CARGO_MANIFEST_DIR"))
}

/// TLS that presents the certificate `cert` with its key `key`.
pub fn acceptor(cert: &str, key: &str) -> TlsAcceptor {
    let certs = CertificateDer::pem_file_iter(file(cert)).unwrap().collect::<Result<Vec<_>, _>>().unwrap();
    let key = PrivateKeyDer::from_pem_file(file(key)).unwrap();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .unwrap();
    TlsAcceptor::from(Arc::new(config))
}

#[derive(Clone, Copy)]
pub enum Answer {
    /// `{"set_up":true}` to any request.
    Json,
    /// A WebSocket handshake.
    WebSocket,
}

/// Serves on 127.0.0.1, over TLS when `tls` is given, until the test ends. Returns the port.
pub async fn serve(tls: Option<TlsAcceptor>, answer: Answer) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let tls = tls.clone();
            tokio::spawn(async move {
                match tls {
                    // A client that refuses the certificate ends the handshake: nothing to answer.
                    Some(tls) => {
                        if let Ok(stream) = tls.accept(tcp).await {
                            reply(stream, answer).await;
                        }
                    }
                    None => reply(tcp, answer).await,
                }
            });
        }
    });
    port
}

async fn reply<S: AsyncRead + AsyncWrite + Unpin>(mut stream: S, answer: Answer) {
    match answer {
        Answer::Json => {
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                match stream.read(&mut byte).await {
                    Ok(1) => head.push(byte[0]),
                    _ => return,
                }
            }
            let body = br#"{"set_up":true}"#;
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(body).await;
            let _ = stream.shutdown().await;
        }
        Answer::WebSocket => {
            let _ = tokio_tungstenite::accept_async(stream).await;
        }
    }
}
