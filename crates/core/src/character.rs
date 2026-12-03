//! Character state built from log events.
//!
//! Governing: SPEC-0001 REQ "Eventos reconhecidos", REQ "Múltiplos personagens",
//! REQ "Leitura incremental do Client.txt" (the `initial` flag for back-scanned lines),
//! ADR-0003 (state comes from the log, never from game memory).

use std::collections::BTreeMap;

use crate::log::{LogEvent, LogLine, LogTime};

/// The area the player is in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaInfo {
    pub id: String,
    pub level: u32,
    pub seed: Option<u64>,
    pub entered_at: Option<LogTime>,
}

/// What the log tells us about one character.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Character {
    pub name: String,
    pub class: String,
    pub level: u32,
    pub deaths: u32,
    /// Last area seen while this character was active.
    pub area: Option<AreaInfo>,
}

/// A change worth reacting to (HUD redraw, guide advance, alerts).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    AreaChanged {
        area: AreaInfo,
        initial: bool,
    },
    LevelChanged {
        character: String,
        level: u32,
        initial: bool,
    },
    ActiveCharacterChanged {
        character: String,
        initial: bool,
    },
    Died {
        character: String,
        initial: bool,
    },
    LoggedIn {
        initial: bool,
    },
}

/// All characters seen in the log, plus which one is active.
///
/// The active character is the last one named by a level-up or death line. Area lines carry no
/// character name, so they are attributed to the active character.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameState {
    characters: BTreeMap<String, Character>,
    active: Option<String>,
    area: Option<AreaInfo>,
}

impl GameState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active(&self) -> Option<&Character> {
        self.active.as_ref().and_then(|n| self.characters.get(n))
    }

    pub fn character(&self, name: &str) -> Option<&Character> {
        self.characters.get(name)
    }

    pub fn characters(&self) -> impl Iterator<Item = &Character> {
        self.characters.values()
    }

    /// Current area, even before any character is known (e.g. right after login).
    pub fn area(&self) -> Option<&AreaInfo> {
        self.area.as_ref()
    }

    /// Applies one parsed line. `initial` marks lines recovered by the start-up back-scan:
    /// they update the state but consumers MUST NOT alert on them (SPEC-0001).
    pub fn apply(&mut self, line: &LogLine, initial: bool) -> Vec<Change> {
        let mut out = Vec::new();
        match &line.event {
            LogEvent::AreaGenerated {
                area_id,
                area_level,
                seed,
            } => {
                let area = AreaInfo {
                    id: area_id.clone(),
                    level: *area_level,
                    seed: *seed,
                    entered_at: line.time,
                };
                if let Some(c) = self
                    .active
                    .as_ref()
                    .and_then(|n| self.characters.get_mut(n))
                {
                    c.area = Some(area.clone());
                }
                self.area = Some(area.clone());
                out.push(Change::AreaChanged { area, initial });
            }
            LogEvent::LevelUp {
                character,
                class,
                level,
            } => {
                self.activate(character, Some(class), &mut out, initial);
                if let Some(c) = self.characters.get_mut(character)
                    && c.level != *level
                {
                    c.level = *level;
                    out.push(Change::LevelChanged {
                        character: character.clone(),
                        level: *level,
                        initial,
                    });
                }
            }
            LogEvent::Death { character } => {
                self.activate(character, None, &mut out, initial);
                if let Some(c) = self.characters.get_mut(character) {
                    c.deaths += 1;
                }
                out.push(Change::Died {
                    character: character.clone(),
                    initial,
                });
            }
            LogEvent::Login | LogEvent::LogOpened => out.push(Change::LoggedIn { initial }),
        }
        out
    }

    fn activate(&mut self, name: &str, class: Option<&str>, out: &mut Vec<Change>, initial: bool) {
        let entry = self
            .characters
            .entry(name.to_owned())
            .or_insert_with(|| Character {
                name: name.to_owned(),
                class: String::new(),
                level: 0,
                deaths: 0,
                area: None,
            });
        if let Some(class) = class {
            class.clone_into(&mut entry.class);
        }
        if entry.area.is_none() {
            entry.area.clone_from(&self.area);
        }
        if self.active.as_deref() != Some(name) {
            self.active = Some(name.to_owned());
            out.push(Change::ActiveCharacterChanged {
                character: name.to_owned(),
                initial,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::log::parse_line;

    fn feed(state: &mut GameState, lines: &[&str], initial: bool) -> Vec<Change> {
        lines
            .iter()
            .filter_map(|l| parse_line(l))
            .flat_map(|l| state.apply(&l, initial))
            .collect()
    }

    const P: &str = "2026/09/15 19:59:17 1 2 [INFO Client 3]";

    #[test]
    fn area_then_level_up_sets_active_character() {
        let mut s = GameState::new();
        let changes = feed(
            &mut s,
            &[
                &format!("{P} Generating level 1 area \"G1_1\" with seed 5"),
                &format!("{P} : Ana (Druid) is now level 2"),
            ],
            false,
        );
        let c = s.active().unwrap();
        assert_eq!(
            (c.name.as_str(), c.class.as_str(), c.level),
            ("Ana", "Druid", 2)
        );
        assert_eq!(c.area.as_ref().unwrap().id, "g1_1");
        assert!(matches!(
            changes[0],
            Change::AreaChanged { initial: false, .. }
        ));
        assert!(matches!(changes[1], Change::ActiveCharacterChanged { .. }));
        assert!(matches!(changes[2], Change::LevelChanged { level: 2, .. }));
    }

    #[test]
    fn switching_characters_keeps_separate_state() {
        let mut s = GameState::new();
        feed(
            &mut s,
            &[&format!("{P} : Ana (Druid) is now level 10")],
            false,
        );
        feed(
            &mut s,
            &[&format!("{P} Generating level 9 area \"G1_9\"")],
            false,
        );
        feed(
            &mut s,
            &[&format!("{P} : Bia (Monk) is now level 3")],
            false,
        );
        feed(
            &mut s,
            &[&format!("{P} Generating level 2 area \"G1_2\"")],
            false,
        );

        assert_eq!(s.active().unwrap().name, "Bia");
        assert_eq!(
            s.character("Ana").unwrap().area.as_ref().unwrap().id,
            "g1_9"
        );
        assert_eq!(
            s.character("Bia").unwrap().area.as_ref().unwrap().id,
            "g1_2"
        );
        assert_eq!(s.character("Ana").unwrap().level, 10);
    }

    #[test]
    fn deaths_are_counted_and_flagged_initial() {
        let mut s = GameState::new();
        let changes = feed(
            &mut s,
            &[
                &format!("{P} : Ana (Druid) is now level 5"),
                &format!("{P} : Ana has been slain."),
            ],
            true,
        );
        assert_eq!(s.active().unwrap().deaths, 1);
        assert!(changes.iter().all(|c| match c {
            Change::Died { initial, .. }
            | Change::LevelChanged { initial, .. }
            | Change::ActiveCharacterChanged { initial, .. }
            | Change::AreaChanged { initial, .. }
            | Change::LoggedIn { initial } => *initial,
        }));
    }

    #[test]
    fn area_before_any_character_is_kept_globally() {
        let mut s = GameState::new();
        feed(
            &mut s,
            &[&format!("{P} Generating level 65 area \"HideoutFelled\"")],
            false,
        );
        assert!(s.active().is_none());
        assert_eq!(s.area().unwrap().id, "hideoutfelled");
        // The first character seen inherits the current area.
        feed(
            &mut s,
            &[&format!("{P} : Ana (Druid) is now level 40")],
            false,
        );
        assert_eq!(
            s.active().unwrap().area.as_ref().unwrap().id,
            "hideoutfelled"
        );
    }
}
