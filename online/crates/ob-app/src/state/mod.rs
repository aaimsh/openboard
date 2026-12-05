//! Client state. `replica` is the copy of what the user may see, changed only by server events;
//! `overlay` holds the one thing open over the window.
pub mod overlay;
pub mod replica;
