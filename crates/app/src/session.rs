//! Everything the HUD shows, computed from log lines, hotkeys and saved progress.
//! No window or OS code here, so it is fully testable.
//!
//! Governing: SPEC-0001 (state from the log, `initial` lines do not alert),
//! SPEC-0002 (guide engine, per-character progress, level warning, missed rewards).

use std::collections::BTreeSet;

use vibe_core::guide::{Element, GuideEngine, GuideSettings, RewardKind, Step};
use vibe_core::xp::{XpStatus, xp_band};
use vibe_core::{Change, GameState, parse_line};
use vibe_data::Areas;

use crate::progress::{CharacterProgress, ProgressStore};

/// What the HUD draws. Plain data: the HUD never touches the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct HudView {
    /// False in hideouts, maps and anywhere outside the guided campaign.
    pub in_campaign: bool,
    pub character: Option<String>,
    pub current: Option<StepView>,
    pub upcoming: Vec<StepView>,
    pub missed: Vec<String>,
    pub level_gap: Option<f32>,
    /// Experience band for the current area (none in towns, hideouts or before the log is read).
    pub xp: Option<XpView>,
}

/// How much experience the character gets in this area (ADR-0007): the level difference,
/// coloured by the multiplier.
#[derive(Debug, Clone, PartialEq)]
pub struct XpView {
    pub status: XpStatus,
    /// Level-difference multiplier of the character now, 0.01..=1.0.
    pub multiplier: f64,
    pub character_level: u32,
    pub area_level: u32,
}

impl XpView {
    /// Character level minus area level: `+2` above the area, `-3` below, `0` on it.
    pub fn label(&self) -> String {
        let diff = i64::from(self.character_level) - i64::from(self.area_level);
        if diff > 0 {
            format!("+{diff}")
        } else {
            diff.to_string()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StepView {
    pub title: String,
    pub tasks: Vec<TaskView>,
    pub important: bool,
}

/// One instruction line, with the reward it gives (if any).
#[derive(Debug, Clone, PartialEq)]
pub struct TaskView {
    pub text: String,
    pub reward: Option<RewardView>,
    pub optional: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RewardView {
    pub label: String,
    pub icon: RewardIcon,
}

/// Colour family of the reward icon drawn by the HUD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RewardIcon {
    Passive,
    Fire,
    Cold,
    Lightning,
    Chaos,
    Spirit,
    Life,
    Mana,
    Unlock,
    Item,
}

#[derive(Debug)]
pub struct Session {
    state: GameState,
    steps: Vec<Step>,
    guide_acts: BTreeSet<u32>,
    areas: Areas,
    engine: GuideEngine,
    settings: GuideSettings,
    store: ProgressStore,
    /// Character the engine currently belongs to.
    engine_owner: Option<String>,
    /// The engine reflects real progress for the owner (restored, synced to a campaign area, or
    /// moved by the log or a hotkey). Until then nothing is saved: a character met in a hideout
    /// or a map must not get a fake "Riverbank" saved under its name.
    positioned: bool,
}

impl Session {
    pub fn new(
        steps: Vec<Step>,
        areas: Areas,
        store: ProgressStore,
        settings: GuideSettings,
    ) -> Self {
        let guide_acts = steps.iter().map(|s| s.act).collect();
        Self {
            state: GameState::new(),
            engine: GuideEngine::new(steps.clone(), settings),
            steps,
            guide_acts,
            areas,
            settings,
            store,
            engine_owner: None,
            positioned: false,
        }
    }

    /// Feeds lines from the log tailer. `initial` = start-up back-scan.
    pub fn on_lines(&mut self, lines: &[String], initial: bool, now_ms: u64) {
        for line in lines {
            let Some(parsed) = parse_line(line) else {
                continue;
            };
            for change in self.state.apply(&parsed, initial) {
                if initial {
                    continue; // state only; the guide is placed once the back-scan is done
                }
                match change {
                    Change::ActiveCharacterChanged { .. } => self.attach_engine_to_active(),
                    Change::AreaChanged { area, .. } => {
                        if self.engine.on_area(&area.id, now_ms).is_some() {
                            self.positioned = true;
                            self.save();
                        } else if !self.positioned && self.engine.sync_to_area(&area.id) {
                            // A character first seen outside the campaign just entered it.
                            self.positioned = true;
                            self.save();
                        }
                    }
                    Change::Died { .. } => self.engine.on_death(),
                    Change::LevelChanged { .. } | Change::LoggedIn { .. } => {}
                }
            }
        }
        if initial {
            self.attach_engine_to_active();
        }
    }

    /// Optional / league-start visibility, from the settings menu.
    pub fn set_guide_settings(&mut self, settings: GuideSettings) {
        self.settings = settings;
        self.engine.set_settings(settings);
    }

    pub fn next(&mut self, now_ms: u64) {
        if self.engine.next(now_ms) {
            self.positioned = true;
            self.save();
        }
    }

    pub fn prev(&mut self, now_ms: u64) {
        if self.engine.prev(now_ms) {
            self.positioned = true;
            self.save();
        }
    }

    /// Switches the engine to the active character: saved progress, or the current area.
    fn attach_engine_to_active(&mut self) {
        let Some(name) = self.state.active().map(|c| c.name.clone()) else {
            return;
        };
        if self.engine_owner.as_deref() == Some(name.as_str()) {
            return;
        }
        self.save();
        self.engine = GuideEngine::new(self.steps.clone(), self.settings);
        let restored = self
            .store
            .get(&name)
            .cloned()
            .is_some_and(|p| self.engine.restore(&p.step_id, &p.missed));
        let synced = !restored
            && self
                .state
                .area()
                .map(|a| a.id.clone())
                .is_some_and(|area| self.engine.sync_to_area(&area));
        self.engine_owner = Some(name);
        self.positioned = restored || synced;
        self.save();
    }

    fn save(&mut self) {
        if !self.positioned {
            return;
        }
        let (Some(owner), Some(step)) = (self.engine_owner.clone(), self.engine.current()) else {
            return;
        };
        let progress = CharacterProgress {
            step_id: step.id.clone(),
            missed: self.engine.missed_ids(),
        };
        self.store.set(&owner, progress);
    }

    pub fn view(&self) -> HudView {
        let in_campaign = self.state.area().is_none_or(|a| {
            self.areas
                .get(&a.id)
                .is_some_and(|area| self.guide_acts.contains(&area.act) || area.town)
        });
        let character = self.state.active().map(|c| {
            if c.level > 0 {
                format!("{} lvl {}", c.class, c.level)
            } else {
                c.class.clone()
            }
        });
        let level_gap = self.state.active().filter(|c| c.level > 0).and_then(|c| {
            self.engine
                .level_gap(c.level, |id| self.areas.min_level(id))
        });
        HudView {
            in_campaign,
            character,
            current: self.engine.current().map(|s| self.step_view(s)),
            upcoming: self
                .engine
                .upcoming(2)
                .into_iter()
                .map(|s| self.step_view(s))
                .collect(),
            missed: self.engine.missed().map(|s| self.short_title(s)).collect(),
            level_gap,
            xp: self.xp_view(),
        }
    }

    fn xp_view(&self) -> Option<XpView> {
        let level = self.state.active().map(|c| c.level).filter(|l| *l > 0)?;
        let area = self.state.area()?;
        // No monsters in towns and hideouts: nothing to say there.
        let town = self.areas.get(&area.id).is_some_and(|a| a.town);
        if town || area.id.starts_with("hideout") || area.level == 0 {
            return None;
        }
        let b = xp_band(level, area.level);
        Some(XpView {
            status: b.status,
            multiplier: b.multiplier,
            character_level: level,
            area_level: area.level,
        })
    }

    fn area_name(&self, step: &Step) -> String {
        step.areas
            .iter()
            .find_map(|id| self.areas.get(id))
            .map_or_else(
                || step.areas.first().cloned().unwrap_or_default(),
                |a| a.name.clone(),
            )
    }

    fn step_view(&self, s: &Step) -> StepView {
        let level = s
            .areas
            .iter()
            .find_map(|id| self.areas.get(id))
            .and_then(|a| a.level_min.zip(a.level_max))
            .map_or_else(String::new, |(lo, hi)| {
                if (hi - lo).abs() < f32::EPSILON {
                    format!(" · lvl {lo}")
                } else {
                    format!(" · lvl {lo}–{hi}")
                }
            });
        StepView {
            title: format!("{} · {}{level}", act_label(s.act), self.area_name(s)),
            tasks: s
                .tasks
                .iter()
                .filter(|t| !t.optional || self.settings.show_optionals)
                .map(|t| TaskView {
                    text: t.text.pt.clone(),
                    reward: t.reward.as_ref().map(|r| RewardView {
                        label: reward_label(&r.kind),
                        icon: reward_icon(&r.kind),
                    }),
                    optional: t.optional,
                })
                .collect(),
            important: s.is_important(),
        }
    }

    fn short_title(&self, s: &Step) -> String {
        let rewards: Vec<String> = s
            .rewards()
            .filter(|r| r.kind.is_permanent())
            .map(|r| reward_label(&r.kind))
            .collect();
        if rewards.is_empty() {
            self.area_name(s)
        } else {
            format!("{}: {}", self.area_name(s), rewards.join(", "))
        }
    }
}

/// Acts 5–7 are the 0.5 interludes. Labels come from data-driven act numbers only.
fn act_label(act: u32) -> String {
    match act {
        5 => "Interlúdio Ogham".into(),
        6 => "Interlúdio Vastiri".into(),
        7 => "Interlúdio Kriar".into(),
        n => format!("Ato {n}"),
    }
}

pub fn reward_label(kind: &RewardKind) -> String {
    match kind {
        RewardKind::PassivePoints(n) => format!("+{n} pontos de passiva"),
        RewardKind::Resistance { element, percent } => {
            let e = match element {
                Element::Fire => "fogo",
                Element::Cold => "frio",
                Element::Lightning => "raio",
                Element::Chaos => "caos",
            };
            format!("+{percent}% res. {e}")
        }
        RewardKind::Spirit(n) => format!("+{n} Spirit"),
        RewardKind::MaxLife(n) => format!("+{n} vida máxima"),
        RewardKind::MaxLifePercent(n) => format!("+{n}% vida máxima"),
        RewardKind::MaxManaPercent(n) => format!("+{n}% mana máxima"),
        RewardKind::Unlock(name) | RewardKind::Item(name) => name.clone(),
        RewardKind::Choice(name) => format!("Escolha: {name}"),
    }
}

pub fn reward_icon(kind: &RewardKind) -> RewardIcon {
    match kind {
        RewardKind::PassivePoints(_) => RewardIcon::Passive,
        RewardKind::Resistance { element, .. } => match element {
            Element::Fire => RewardIcon::Fire,
            Element::Cold => RewardIcon::Cold,
            Element::Lightning => RewardIcon::Lightning,
            Element::Chaos => RewardIcon::Chaos,
        },
        RewardKind::Spirit(_) => RewardIcon::Spirit,
        RewardKind::MaxLife(_) | RewardKind::MaxLifePercent(_) => RewardIcon::Life,
        RewardKind::MaxManaPercent(_) => RewardIcon::Mana,
        RewardKind::Unlock(_) | RewardKind::Choice(_) => RewardIcon::Unlock,
        RewardKind::Item(_) => RewardIcon::Item,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vibe_core::guide::{Reward, Tag, Task, Text};
    use vibe_data::Area;

    const P: &str = "2026/09/15 19:59:17 1 2 [INFO Client 3]";

    fn area(id: &str, act: u32, town: bool) -> Area {
        Area {
            id: id.into(),
            act,
            name: id.to_uppercase(),
            level_min: Some(5.0),
            level_max: Some(6.0),
            town,
        }
    }

    fn step(id: &str, area: &str, reward: bool) -> Step {
        Step {
            id: id.into(),
            act: 1,
            areas: vec![area.into()],
            tasks: vec![Task {
                text: Text {
                    pt: format!("texto {id}"),
                    en: String::new(),
                },
                reward: reward.then(|| Reward {
                    kind: RewardKind::PassivePoints(2),
                    source: "Boss".into(),
                }),
                optional: false,
            }],
            tags: BTreeSet::<Tag>::new(),
            town: area.ends_with("town"),
        }
    }

    fn session(store_path: Option<std::path::PathBuf>) -> Session {
        let areas = Areas::from_list(
            "0.5",
            vec![
                area("g1_1", 1, false),
                area("g1_town", 1, true),
                area("g1_2", 1, false),
                area("g1_4", 1, false),
            ],
        );
        let steps = vec![
            step("s0", "g1_1", false),
            step("s1", "g1_town", false),
            step("s2", "g1_2", true),
            step("s3", "g1_4", false),
        ];
        Session::new(
            steps,
            areas,
            ProgressStore::open(store_path),
            GuideSettings::default(),
        )
    }

    fn lines(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn new_character_mid_campaign_syncs_to_current_area() {
        let mut s = session(None);
        s.on_lines(
            &lines(&[
                &format!("{P} : Ana (Druid) is now level 6"),
                &format!("{P} Generating level 5 area \"G1_2\""),
            ]),
            true,
            0,
        );
        let v = s.view();
        assert_eq!(v.current.unwrap().tasks[0].text, "texto s2");
        assert_eq!(v.character.as_deref(), Some("Druid lvl 6"));
        assert!(v.in_campaign);
    }

    #[test]
    fn live_area_advances_and_progress_survives_restart() {
        let path = std::env::temp_dir().join(format!("vibe-session-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        {
            let mut s = session(Some(path.clone()));
            s.on_lines(
                &lines(&[&format!("{P} : Ana (Druid) is now level 2")]),
                true,
                0,
            );
            s.on_lines(
                &lines(&[&format!("{P} Generating level 5 area \"G1_town\"")]),
                false,
                10_000,
            );
            assert_eq!(s.view().current.unwrap().tasks[0].text, "texto s1");
        }
        let mut s = session(Some(path.clone()));
        s.on_lines(
            &lines(&[&format!("{P} : Ana (Druid) is now level 2")]),
            true,
            0,
        );
        assert_eq!(
            s.view().current.unwrap().tasks[0].text,
            "texto s1",
            "restored from disk"
        );
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn maps_and_hideouts_hide_the_hud() {
        let mut s = session(None);
        s.on_lines(
            &lines(&[
                &format!("{P} : Ana (Druid) is now level 80"),
                &format!("{P} Generating level 80 area \"MapOasis\""),
            ]),
            true,
            0,
        );
        assert!(!s.view().in_campaign);
    }

    #[test]
    fn endgame_character_gets_no_fake_progress() {
        let path = std::env::temp_dir().join(format!("vibe-endgame-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut s = session(Some(path.clone()));
        s.on_lines(
            &lines(&[
                &format!("{P} : Ora (Druid) is now level 88"),
                &format!("{P} Generating level 65 area \"HideoutFelled\""),
            ]),
            true,
            0,
        );
        assert!(!path.exists(), "nothing saved for a character in a hideout");
        // The same character later walks into a campaign area: now it is tracked.
        s.on_lines(
            &lines(&[&format!("{P} Generating level 5 area \"G1_2\"")]),
            false,
            10_000,
        );
        assert_eq!(s.view().current.unwrap().tasks[0].text, "texto s2");
        assert!(path.exists());
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn xp_line_follows_area_and_level() {
        let mut s = session(None);
        s.on_lines(
            &lines(&[
                &format!("{P} : Ana (Druid) is now level 7"),
                &format!("{P} Generating level 2 area \"G1_2\""),
            ]),
            true,
            0,
        );
        let xp = s.view().xp.unwrap();
        assert_eq!(xp.status, XpStatus::Above);
        assert_eq!((xp.multiplier * 100.0).round(), 11.0);
        assert_eq!(xp.label(), "+5");
        // Towns and hideouts: no line.
        s.on_lines(
            &lines(&[&format!("{P} Generating level 2 area \"G1_town\"")]),
            false,
            1,
        );
        assert!(s.view().xp.is_none());
        s.on_lines(
            &lines(&[&format!("{P} Generating level 65 area \"HideoutFelled\"")]),
            false,
            2,
        );
        assert!(s.view().xp.is_none());
        // Endgame map, slightly under-levelled: full XP even outside the campaign.
        s.on_lines(
            &lines(&[
                &format!("{P} : Ana (Druid) is now level 78"),
                &format!("{P} Generating level 80 area \"MapOasis\""),
            ]),
            false,
            3,
        );
        let v = s.view();
        assert!(!v.in_campaign);
        assert_eq!(v.xp.unwrap().status, XpStatus::Ideal);
    }

    #[test]
    fn xp_label_is_the_signed_level_difference() {
        let at = |character_level, area_level| XpView {
            status: XpStatus::Ideal,
            multiplier: 1.0,
            character_level,
            area_level,
        };
        assert_eq!(at(39, 45).label(), "-6");
        assert_eq!(at(4, 4).label(), "0");
        assert_eq!(at(7, 2).label(), "+5");
    }

    #[test]
    fn reward_labels_in_portuguese() {
        assert_eq!(
            reward_label(&RewardKind::Resistance {
                element: Element::Cold,
                percent: 10
            }),
            "+10% res. frio"
        );
        let mut s = session(None);
        s.on_lines(
            &lines(&[&format!("{P} : Ana (Druid) is now level 2")]),
            true,
            0,
        );
        s.next(0);
        s.next(0);
        let task = &s.view().current.unwrap().tasks[0];
        let reward = task.reward.as_ref().unwrap();
        assert_eq!(reward.label, "+2 pontos de passiva");
        assert_eq!(reward.icon, RewardIcon::Passive);
    }
}
