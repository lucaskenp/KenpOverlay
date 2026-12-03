//! Pure game logic for the VibeFinance overlay: no file, network, clock or OS access.
//!
//! Governing: ADR-0006 (pure, testable core), SPEC-0001 (character state from Client.txt).

pub mod character;
pub mod guide;
pub mod log;
pub mod xp;

pub use character::{AreaInfo, Change, Character, GameState};
pub use log::{LogEvent, LogLine, LogTime, normalize_area_id, parse_line};
