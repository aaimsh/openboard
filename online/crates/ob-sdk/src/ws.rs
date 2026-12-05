//! The WebSocket side: one live connection to a workspace. Reconnecting with backoff is the
//! caller's loop (see `ob-app`'s transport); this type is one connection.
use futures_util::{SinkExt, StreamExt};
use ob_shared::wire::{ClientFrame, ServerFrame};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::http::HeaderValue;
use tokio_tungstenite::{Connector, MaybeTlsStream, WebSocketStream};
use uuid::Uuid;

use crate::rest::{Client, SdkError};

/// How a connection ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// The server closed it with this code (4008: too slow, resume; 4401: signed out).
    Closed { code: u16, reason: String },
    /// The socket dropped without a close frame.
    Dropped,
}

pub struct Connection {
    stream: WebSocketStream<MaybeTlsStream<TcpStream>>,
}

impl Client {
    /// Opens the workspace's live connection. The first frame is `hello`.
    pub async fn connect(&self, ws: Uuid) -> Result<Connection, SdkError> {
        let base = self.base();
        let ws_base = if let Some(rest) = base.strip_prefix("https://") {
            format!("wss://{rest}")
        } else if let Some(rest) = base.strip_prefix("http://") {
            format!("ws://{rest}")
        } else {
            base.to_string()
        };
        let mut request = format!("{ws_base}/api/v1/workspaces/{ws}/ws")
            .into_client_request()
            .map_err(|e| SdkError::Network(e.to_string()))?;
        let headers = request.headers_mut();
        if let Some(token) = self.token() {
            let value =
                HeaderValue::from_str(&format!("Bearer {token}")).map_err(|e| SdkError::Network(e.to_string()))?;
            headers.insert("authorization", value);
        }
        headers.insert(
            "x-ob-client",
            HeaderValue::from_str(self.version()).map_err(|e| SdkError::Network(e.to_string()))?,
        );
        // The same trust as the REST calls (see `tls`).
        let connector = if ws_base.starts_with("wss://") {
            Connector::Rustls(crate::tls::config().map_err(SdkError::Tls)?)
        } else {
            Connector::Plain
        };
        match tokio_tungstenite::connect_async_tls_with_config(request, None, false, Some(connector)).await {
            Ok((stream, _)) => Ok(Connection { stream }),
            Err(tokio_tungstenite::tungstenite::Error::Http(response)) => {
                let status = response.status().as_u16();
                let body = response.body().as_deref().map(String::from_utf8_lossy).unwrap_or_default().into_owned();
                Err(SdkError::from_status(status, &body))
            }
            Err(e) => Err(crate::rest::network(&e)),
        }
    }
}

impl Connection {
    pub async fn send(&mut self, frame: &ClientFrame) -> Result<(), SdkError> {
        let text = serde_json::to_string(frame).expect("frames serialize");
        self.stream.send(Message::Text(text.into())).await.map_err(|e| SdkError::Network(e.to_string()))
    }

    pub async fn resume(&mut self, after_seq: i64) -> Result<(), SdkError> {
        self.send(&ClientFrame::Resume { after_seq }).await
    }

    /// The next frame from the server, or how the connection ended. Pings are answered by the
    /// socket itself and not returned.
    pub async fn next(&mut self) -> Result<ServerFrame, Ended> {
        loop {
            match self.stream.next().await {
                Some(Ok(Message::Text(text))) => match serde_json::from_str::<ServerFrame>(&text) {
                    Ok(frame) => return Ok(frame),
                    Err(_) => continue,
                },
                Some(Ok(Message::Close(frame))) => {
                    let (code, reason) =
                        frame.map(|f| (u16::from(f.code), f.reason.to_string())).unwrap_or((1005, String::new()));
                    return Err(Ended::Closed { code, reason });
                }
                Some(Ok(_)) => continue,
                Some(Err(_)) | None => return Err(Ended::Dropped),
            }
        }
    }

    pub async fn close(mut self) {
        let _ = self.stream.close(None).await;
    }
}
