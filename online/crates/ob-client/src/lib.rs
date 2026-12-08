//! A client's state without a screen: the replica kept by the server's events, the person's
//! changes shown at once until the server confirms them, the screens' queries, and the live
//! session. `ob` reads through it, and the server's end-to-end tests drive it. It was the desktop
//! app's model (removed 2026-12-08); its tests are the spec for the web client's store.
pub mod calls;
pub mod chat;
pub mod docs;
pub mod ops;
pub mod place;
pub mod query;
pub mod session;
pub mod store;

#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
#[cfg(test)]
mod tests;
