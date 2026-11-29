//! Terminal UI for Skie, a Podman and Kubernetes manager.
//!
//! The crate is split so that everything except terminal setup is testable without a TTY:
//!
//! - [`app`] owns the state and reacts to key events.
//! - [`ui`] turns that state into widgets; it never mutates anything.
//! - [`page`] lists the top-level pages the tab bar switches between.

pub mod app;
pub mod page;
pub mod ui;
