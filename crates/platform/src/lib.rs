//! OS integration for the VibeFinance overlay.
//!
//! Governing: ADR-0006 (`platform` crate), ADR-0002 (only the log file the game writes to disk),
//! ADR-0009 (Build Planner files the player downloaded).

pub mod builds;
pub mod locate;
#[cfg(windows)]
pub mod shell;
pub mod tail;
#[cfg(windows)]
pub mod win;

pub use locate::{client_log_candidates, find_client_log, parse_steam_libraries};
pub use tail::{LogTailer, TailBatch};
