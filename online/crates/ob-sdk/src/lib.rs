//! REST and WebSocket client for an OpenBoard Online server. Used by the app, the `ob` command
//! and the server's scenario tests.
pub mod auth;
#[cfg(feature = "demo")]
pub mod demo;
pub mod rest;
pub mod sync;
mod tls;
pub mod ws;

pub use rest::{Client, SdkError};
