//! The desktop client's state without the GUI: the replica kept by the server's events, the
//! person's changes shown at once until the server confirms them, the screens' queries, and the
//! live session. `ob-app` draws it; the server's end-to-end tests drive it without a window.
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
