//! Trust for secure servers (`https://`, `wss://`). The REST client and the live connection share
//! one rustls setup, so they trust the same servers: the operating system's own check (the
//! Keychain on macOS, the certificate store on Windows, the CA bundle on Linux, which
//! `SSL_CERT_FILE` can point elsewhere).
use std::sync::{Arc, OnceLock};

use rustls::ClientConfig;
use rustls_platform_verifier::BuilderVerifierExt;

/// The setup, made once per process. `Err` says why this computer's trusted certificates couldn't
/// be loaded (a Linux system without its CA bundle): plain `http://` servers still work then, and
/// secure ones are refused with [`crate::SdkError::Tls`].
pub(crate) fn config() -> Result<Arc<ClientConfig>, String> {
    static CONFIG: OnceLock<Result<Arc<ClientConfig>, String>> = OnceLock::new();
    CONFIG.get_or_init(build).clone()
}

fn build() -> Result<Arc<ClientConfig>, String> {
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .and_then(|builder| builder.with_platform_verifier())
        .map_err(|e| e.to_string())?
        .with_no_client_auth();
    // Both speak HTTP/1.1: the REST calls, and the WebSocket upgrade.
    config.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(Arc::new(config))
}

/// Refuses a secure address when there is no trust to check it with.
pub(crate) fn check(url: &str) -> Result<(), crate::SdkError> {
    if url.starts_with("https://") || url.starts_with("wss://") {
        config().map_err(crate::SdkError::Tls)?;
    }
    Ok(())
}
