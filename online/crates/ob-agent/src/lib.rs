//! What agents use, shared by `ob` (the command and its MCP server over stdio) and the server's
//! own MCP endpoint (`/mcp`, Streamable HTTP). [`agent`] has the tools for work items, [`pages`],
//! [`chat`] and [`comments`] add pages, channels and comments on work items, and [`mcp`] answers MCP messages with them.
//!
//! The tools always act through the server's API as the person whose API token they carry, so the
//! access rules (project access, read-only tokens, guests) are the API's own, checked in one
//! place. `ob` reaches the API over the network ([`ob_sdk::Client`]); the server's endpoint hands
//! each request to its own router without leaving the process ([`Api`]).
pub mod agent;
pub mod chat;
pub mod comments;
pub mod mcp;
pub mod pages;

use std::future::Future;

pub use agent::{Agent, AgentError, TOKEN_ENDED, TOOLS, Tool};
use ob_sdk::{Client, SdkError};
pub use reqwest::Method;
use serde_json::Value;

/// How the tools reach the server's API: a path under `/api/v1`, a JSON body, the JSON answer
/// (`Null` for none), or the server's refusal.
pub trait Api: Send + Sync {
    /// The server, as error messages name it.
    fn base(&self) -> &str;

    fn send(
        &self,
        method: Method,
        path: &str,
        body: Option<Vec<u8>>,
    ) -> impl Future<Output = Result<Value, SdkError>> + Send;
}

impl Api for Client {
    fn base(&self) -> &str {
        Client::base(self)
    }

    async fn send(&self, method: Method, path: &str, body: Option<Vec<u8>>) -> Result<Value, SdkError> {
        self.send_raw(method, path, body).await.map(|(_, value)| value)
    }
}
