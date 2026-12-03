//! Parser for Path of Exile 2 `Client.txt` lines.
//!
//! Governing: SPEC-0001 REQ "Eventos reconhecidos", REQ "Parser puro e testável".
//!
//! Line shape (observed in a real PoE2 log, 2026-12):
//! `2026/09/15 19:59:17 30541843 3ef23348 [INFO Client 7920] : Name (Druid) is now level 2`
//!
//! Game events written by the client itself use `] : ` right after the bracket. Chat lines use
//! `] #Name:`, `] @From Name:` or `] Name:`, so they never match the event patterns below even if
//! a player types the same words.

/// Wall-clock time printed at the start of a log line (local time of the player's machine).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LogTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// A recognised game event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogEvent {
    /// `Generating level 12 area "G1_4" with seed 123`: the player is entering an area.
    AreaGenerated {
        /// Normalised ID (see [`normalize_area_id`]).
        area_id: String,
        area_level: u32,
        seed: Option<u64>,
    },
    /// `: Name (Class) is now level 23`.
    LevelUp {
        character: String,
        class: String,
        level: u32,
    },
    /// `: Name has been slain.` or `: Name has committed suicide.`
    Death { character: String },
    /// `Connected to xxx.login.pathofexile2.com`: login / character selection.
    Login,
    /// `***** LOG FILE OPENING *****`: the game was started.
    LogOpened,
}

/// A parsed line: the event plus the time printed on the line, when present.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogLine {
    pub time: Option<LogTime>,
    pub event: LogEvent,
}

/// Area IDs the game writes with a known typo, mapped to the real ID (same fix as Exile-UI).
const BUGGED_AREA_IDS: &[(&str, &str)] = &[("c_g2_9_2_", "c_g2_9_2"), ("c_g3_16_", "c_g3_16")];

/// Lower-cases the ID, fixes known typos and drops the `c_` prefix the log sometimes adds before
/// campaign IDs (`c_g1_4` -> `g1_4`, `c_p2_1` -> `p2_1`).
pub fn normalize_area_id(raw: &str) -> String {
    let mut id = raw.trim().to_ascii_lowercase();
    if let Some((_, fixed)) = BUGGED_AREA_IDS.iter().find(|(bad, _)| *bad == id) {
        id = (*fixed).to_owned();
    }
    if let Some(rest) = id.strip_prefix("c_") {
        let mut chars = rest.chars();
        if matches!(chars.next(), Some('g' | 'p'))
            && chars.next().is_some_and(|c| c.is_ascii_digit())
        {
            return rest.to_owned();
        }
    }
    id
}

/// Parses one line of `Client.txt`. Returns `None` for anything that is not a known event.
/// Never panics, whatever the input (covered by property tests).
pub fn parse_line(line: &str) -> Option<LogLine> {
    let line = line.trim_end_matches(['\r', '\n']);
    let time = parse_time(line);

    if line.contains("***** LOG FILE OPENING *****") {
        return Some(LogLine {
            time,
            event: LogEvent::LogOpened,
        });
    }
    if let Some(event) = parse_area(line) {
        return Some(LogLine { time, event });
    }
    // Client-written events: everything after the first "] : ".
    if let Some(idx) = line.find("] : ") {
        let msg = &line[idx + 4..];
        if let Some(event) = parse_level_up(msg).or_else(|| parse_death(msg)) {
            return Some(LogLine { time, event });
        }
    }
    if is_login(line) {
        return Some(LogLine {
            time,
            event: LogEvent::Login,
        });
    }
    None
}

fn parse_time(line: &str) -> Option<LogTime> {
    // "YYYY/MM/DD HH:MM:SS" = 19 ASCII bytes.
    let b = line.as_bytes().get(..19)?;
    let num = |r: std::ops::Range<usize>| -> Option<u16> {
        let s = std::str::from_utf8(b.get(r)?).ok()?;
        if s.bytes().all(|c| c.is_ascii_digit()) {
            s.parse().ok()
        } else {
            None
        }
    };
    if b[4] != b'/' || b[7] != b'/' || b[10] != b' ' || b[13] != b':' || b[16] != b':' {
        return None;
    }
    let small = |r| num(r).and_then(|v| u8::try_from(v).ok());
    Some(LogTime {
        year: num(0..4)?,
        month: small(5..7)?,
        day: small(8..10)?,
        hour: small(11..13)?,
        minute: small(14..16)?,
        second: small(17..19)?,
    })
}

fn parse_area(line: &str) -> Option<LogEvent> {
    const KEY: &str = "Generating level ";
    let rest = &line[line.find(KEY)? + KEY.len()..];
    let (level, rest) = rest.split_once(' ')?;
    let area_level: u32 = level.parse().ok()?;
    let rest = rest.strip_prefix("area \"")?;
    let (raw_id, rest) = rest.split_once('"')?;
    if raw_id.is_empty() {
        return None;
    }
    let seed = rest
        .trim_start()
        .strip_prefix("with seed ")
        .and_then(|s| s.split_whitespace().next())
        .and_then(|s| s.parse().ok());
    Some(LogEvent::AreaGenerated {
        area_id: normalize_area_id(raw_id),
        area_level,
        seed,
    })
}

fn parse_level_up(msg: &str) -> Option<LogEvent> {
    // "Name (Class) is now level 23"
    let (head, level) = msg.rsplit_once(" is now level ")?;
    let level: u32 = level.trim_end_matches('.').trim().parse().ok()?;
    let (name, class) = head.strip_suffix(')')?.split_once(" (")?;
    if !is_character_name(name) || class.is_empty() {
        return None;
    }
    Some(LogEvent::LevelUp {
        character: name.to_owned(),
        class: class.to_owned(),
        level,
    })
}

fn parse_death(msg: &str) -> Option<LogEvent> {
    let msg = msg.trim_end_matches('.');
    let name = msg
        .strip_suffix(" has been slain")
        .or_else(|| msg.strip_suffix(" has committed suicide"))?;
    is_character_name(name).then(|| LogEvent::Death {
        character: name.to_owned(),
    })
}

fn is_login(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.find("connected to ").is_some_and(|i| {
        lower[i + 13..]
            .split_whitespace()
            .next()
            .is_some_and(|host| host.contains(".login."))
    })
}

/// Character names have no spaces; anything else is a system message, not a player event.
fn is_character_name(s: &str) -> bool {
    !s.is_empty() && !s.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFIX: &str = "2026/09/15 19:59:17 30541843 3ef23348 [INFO Client 7920]";

    fn ev(line: &str) -> Option<LogEvent> {
        parse_line(line).map(|l| l.event)
    }

    #[test]
    fn area_with_seed() {
        let line = "2026/09/12 20:10:03 38780562 2caa229f [DEBUG Client 13764] Generating level 12 area \"G1_4\" with seed 1234567";
        let parsed = parse_line(line).unwrap();
        assert_eq!(
            parsed.event,
            LogEvent::AreaGenerated {
                area_id: "g1_4".into(),
                area_level: 12,
                seed: Some(1_234_567)
            }
        );
        assert_eq!(
            parsed.time,
            Some(LogTime {
                year: 2026,
                month: 9,
                day: 12,
                hour: 20,
                minute: 10,
                second: 3
            })
        );
    }

    #[test]
    fn area_without_seed_and_map_ids() {
        assert_eq!(
            ev("Generating level 81 area \"MapOasis\""),
            Some(LogEvent::AreaGenerated {
                area_id: "mapoasis".into(),
                area_level: 81,
                seed: None
            })
        );
        assert!(matches!(
            ev("x Generating level 65 area \"HideoutFelled\" with seed 9"),
            Some(LogEvent::AreaGenerated { ref area_id, area_level: 65, .. }) if area_id == "hideoutfelled"
        ));
    }

    #[test]
    fn area_id_normalisation() {
        assert_eq!(normalize_area_id("G1_4"), "g1_4");
        assert_eq!(normalize_area_id("C_G1_4"), "g1_4");
        assert_eq!(normalize_area_id("c_p2_1"), "p2_1");
        assert_eq!(normalize_area_id("c_g2_9_2_"), "g2_9_2");
        assert_eq!(normalize_area_id("c_g3_16_"), "g3_16");
        // Not a campaign ID: the prefix stays.
        assert_eq!(normalize_area_id("c_hideout"), "c_hideout");
        assert_eq!(normalize_area_id("G4_town"), "g4_town");
    }

    #[test]
    fn level_up() {
        assert_eq!(
            ev(&format!("{PREFIX} : Fulano_Ex (Druid) is now level 23")),
            Some(LogEvent::LevelUp {
                character: "Fulano_Ex".into(),
                class: "Druid".into(),
                level: 23
            })
        );
    }

    #[test]
    fn death_variants() {
        assert_eq!(
            ev(&format!("{PREFIX} : Fulano has been slain.")),
            Some(LogEvent::Death {
                character: "Fulano".into()
            })
        );
        assert_eq!(
            ev(&format!("{PREFIX} : Fulano has committed suicide.")),
            Some(LogEvent::Death {
                character: "Fulano".into()
            })
        );
    }

    #[test]
    fn login_and_log_opened() {
        assert_eq!(
            ev(
                "2026/09/12 20:00:00 1 2 [INFO Client 1] Connected to sao.login.pathofexile2.com in 40ms."
            ),
            Some(LogEvent::Login)
        );
        assert_eq!(
            ev("2026/09/12 20:00:00 ***** LOG FILE OPENING *****"),
            Some(LogEvent::LogOpened)
        );
        assert_eq!(ev("Connected to instance 1.2.3.4:6112"), None);
    }

    #[test]
    fn chat_never_matches() {
        assert_eq!(
            ev(&format!("{PREFIX} #Troll: Fulano (Monk) is now level 99")),
            None
        );
        assert_eq!(
            ev(&format!("{PREFIX} @From Troll: Fulano has been slain.")),
            None
        );
        assert_eq!(ev(&format!("{PREFIX} Troll: Generating level")), None);
    }

    #[test]
    fn system_message_with_spaces_is_not_a_death() {
        assert_eq!(
            ev(&format!("{PREFIX} : The Boss Of Act One has been slain.")),
            None
        );
    }

    #[test]
    fn crlf_and_garbage() {
        assert!(ev(&format!("{PREFIX} : Fulano (Monk) is now level 2\r\n")).is_some());
        assert_eq!(ev(""), None);
        assert_eq!(ev("2026/99/99"), None);
        assert_eq!(ev("Generating level abc area \"G1_1\""), None);
        assert_eq!(ev("Generating level 5 area \"\""), None);
        assert_eq!(
            parse_line("ção ] : 東京 (X) is now level 1").map(|l| l.time),
            Some(None)
        );
    }

    #[test]
    fn time_rejects_non_digits() {
        assert_eq!(parse_time("2026/0a/15 19:59:17"), None);
        assert_eq!(parse_time("+026/09/15 19:59:17"), None);
    }
}

#[cfg(test)]
mod proptests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn never_panics_on_any_string(s in ".*") {
            let _ = parse_line(&s);
        }

        #[test]
        fn never_panics_on_log_shaped_noise(
            prefix in "[0-9/: ]{0,25}",
            body in "(\\] : )?[A-Za-z_ ()\\.\"]{0,40}(is now level|has been slain|Generating level|area \")?[0-9 \"a-z]{0,10}",
        ) {
            let _ = parse_line(&format!("{prefix}{body}"));
        }

        #[test]
        fn level_up_roundtrip(name in "[A-Za-z_]{1,23}", class in "[A-Z][a-z]{2,12}", level in 1u32..=100) {
            let line = format!("2026/01/01 00:00:00 1 2 [INFO Client 3] : {name} ({class}) is now level {level}");
            prop_assert_eq!(
                parse_line(&line).map(|l| l.event),
                Some(LogEvent::LevelUp { character: name, class, level })
            );
        }
    }
}
