//! All network access of KenpOverlay: the release check and the verified self-update.
//!
//! Governing: ADR-0005 (one network module with a closed host list, no player data sent),
//! ADR-0008 (signed GitHub releases, update only on the player's click), SPEC-0006.

pub mod github;
pub mod http;
pub mod update;
pub mod version;

pub use github::{Check, Release};
pub use http::{Client, NetError};
pub use update::{Stage, UpdateError};
pub use version::Version;
