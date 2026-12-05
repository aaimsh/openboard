//! The REST side: JSON in and out, errors as `{"error":{"code","message","field?"}}`.
use reqwest::{Method, StatusCode};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The client version sent in `X-OB-Client`.
pub const CLIENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// The response header naming the last event a change wrote.
pub const SEQ_HEADER: &str = "x-ob-seq";

/// A refusal from the server, as its error body described it.
#[derive(Debug, Clone, PartialEq)]
pub struct ApiFailure {
    pub status: u16,
    pub code: String,
    pub message: String,
    pub field: Option<String>,
    pub details: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum SdkError {
    #[error("{}", .0.message)]
    Api(Box<ApiFailure>),
    #[error("the server could not be reached: {0}")]
    Network(String),
    #[error("unexpected answer from the server: {0}")]
    Decode(String),
    /// A secure (`https://`) server, when this computer's trusted certificates couldn't be
    /// loaded: its certificate can't be checked, so nothing is sent.
    #[error("this computer's trusted certificates couldn't be loaded, so secure servers can't be checked: {0}")]
    Tls(String),
}

/// A failed request in words, with its causes: reqwest's own message names only the address
/// ("error sending request for url (…)"); the cause says why (refused, a bad certificate).
pub(crate) fn network(e: &dyn std::error::Error) -> SdkError {
    let mut text = e.to_string();
    let mut source = e.source();
    while let Some(cause) = source {
        let cause_text = cause.to_string();
        if !text.contains(&cause_text) {
            text.push_str(": ");
            text.push_str(&cause_text);
        }
        source = cause.source();
    }
    SdkError::Network(text)
}

/// The HTTP client: it trusts what [`crate::tls`] trusts. Without that trust (the computer's
/// certificates couldn't be loaded), one that trusts nothing, for plain `http://` servers; secure
/// ones are refused before anything is sent. (`reqwest::Client::new` would panic instead.)
fn http_client() -> reqwest::Client {
    let builder = reqwest::Client::builder();
    let builder = match crate::tls::config() {
        Ok(config) => builder.tls_backend_preconfigured(rustls::ClientConfig::clone(&config)),
        Err(_) => builder.tls_certs_only(std::iter::empty()),
    };
    // Its TLS is made already and nothing else here reads the system, so this doesn't fail.
    builder.build().expect("the HTTP client builds")
}

impl SdkError {
    /// The error a refused request carries, from its status and body.
    pub fn from_status(status: u16, body: &str) -> Self {
        let value = serde_json::from_str(body).unwrap_or_else(|_| Value::String(body.to_string()));
        Self::from_body(status, &value)
    }

    fn from_body(status: u16, value: &Value) -> Self {
        let error = &value["error"];
        SdkError::Api(Box::new(ApiFailure {
            status,
            code: error["code"].as_str().unwrap_or("unknown").to_string(),
            message: error["message"].as_str().map(str::to_string).unwrap_or_else(|| value.to_string()),
            field: error["field"].as_str().map(str::to_string),
            details: error.get("details").cloned(),
        }))
    }

    pub fn status(&self) -> Option<u16> {
        match self {
            SdkError::Api(failure) => Some(failure.status),
            _ => None,
        }
    }

    /// The server's details for the refusal, such as the latest notes on a conflict.
    pub fn details(&self) -> Option<&Value> {
        match self {
            SdkError::Api(failure) => failure.details.as_ref(),
            _ => None,
        }
    }

    pub fn code(&self) -> Option<&str> {
        match self {
            SdkError::Api(failure) => Some(&failure.code),
            _ => None,
        }
    }

    /// The input a refusal is about, when the server names one.
    pub fn field(&self) -> Option<&str> {
        match self {
            SdkError::Api(failure) => failure.field.as_deref(),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Client {
    http: reqwest::Client,
    base: String,
    token: Option<String>,
    version: String,
    /// Names the sessions this client starts ("Mac · OpenBoard Online 0.1.0").
    device: String,
}

impl Client {
    /// `base` is the server's address, such as `http://127.0.0.1:8787`.
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            http: http_client(),
            base: base.into().trim_end_matches('/').to_string(),
            token: None,
            version: CLIENT_VERSION.to_string(),
            device: String::new(),
        }
    }

    /// Names the sessions this client starts by signing in, setting up, joining or using a
    /// reset link, as the person's Account screen lists them.
    pub fn with_device(&self, device: impl Into<String>) -> Self {
        Self { device: device.into(), ..self.clone() }
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    pub fn with_token(&self, token: impl Into<String>) -> Self {
        Self { token: Some(token.into()), ..self.clone() }
    }

    /// Pretend to be another client version (tests of the upgrade check).
    pub fn with_version(&self, version: impl Into<String>) -> Self {
        Self { version: version.into(), ..self.clone() }
    }

    pub fn base(&self) -> &str {
        &self.base
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub fn version(&self) -> &str {
        &self.version
    }

    pub async fn send_raw(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(StatusCode, Value), SdkError> {
        self.send_change(method, path, body).await.map(|(status, value, _)| (status, value))
    }

    /// Like [`Client::send_raw`], with the seq of the event the change wrote (the `x-ob-seq`
    /// header), if it wrote one.
    pub async fn send_change(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> Result<(StatusCode, Value, Option<i64>), SdkError> {
        let url = format!("{}/api/v1{}", self.base, path);
        crate::tls::check(&url)?;
        let mut req = self.http.request(method, url).header("x-ob-client", &self.version);
        if let Some(token) = &self.token {
            req = req.bearer_auth(token);
        }
        if let Some(body) = body {
            req = req.header("content-type", "application/json").body(body);
        }
        let res = req.send().await.map_err(|e| network(&e))?;
        let status = res.status();
        let seq = res.headers().get(SEQ_HEADER).and_then(|v| v.to_str().ok()).and_then(|v| v.parse().ok());
        let bytes = res.bytes().await.map_err(|e| network(&e))?;
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes)
                .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&bytes).into_owned()))
        };
        if status.is_success() {
            return Ok((status, value, seq));
        }
        Err(SdkError::from_body(status.as_u16(), &value))
    }

    pub async fn send<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T, SdkError> {
        let body = body.map(|b| serde_json::to_vec(b).expect("request body serializes"));
        let (_, value) = self.send_raw(method, path, body).await?;
        serde_json::from_value(value).map_err(|e| SdkError::Decode(e.to_string()))
    }

    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T, SdkError> {
        self.send::<(), T>(Method::GET, path, None).await
    }

    pub async fn post<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, SdkError> {
        self.send(Method::POST, path, Some(body)).await
    }

    pub async fn put<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, SdkError> {
        self.send(Method::PUT, path, Some(body)).await
    }

    pub async fn patch<B: Serialize, T: DeserializeOwned>(&self, path: &str, body: &B) -> Result<T, SdkError> {
        self.send(Method::PATCH, path, Some(body)).await
    }

    pub async fn delete(&self, path: &str) -> Result<(), SdkError> {
        self.send_raw(Method::DELETE, path, None).await.map(|_| ())
    }
}
