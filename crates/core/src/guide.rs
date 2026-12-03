//! Campaign guide model and engine.
//!
//! Governing: SPEC-0002 (campaign progression), ADR-0004 (the guide is data, not code).
//!
//! The engine knows nothing about acts, towns or patches: steps come from `guide/act-*.json` and
//! areas from `data/areas.json`. A new patch (e.g. PoE2 1.0) only changes those files.

use std::collections::BTreeSet;

/// Text in both interface languages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Text {
    pub pt: String,
    pub en: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Element {
    Fire,
    Cold,
    Lightning,
    Chaos,
}

/// A permanent character reward. Labels are produced by the UI from the kind, so translations
/// live in one place and data files stay language-neutral.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewardKind {
    PassivePoints(u32),
    Resistance {
        element: Element,
        percent: u32,
    },
    Spirit(u32),
    MaxLife(u32),
    MaxLifePercent(u32),
    MaxManaPercent(u32),
    /// Crafting bench or other unlock, by its in-game name.
    Unlock(String),
    /// "Choose one" reward (charm slot, potion, tattoos...), described by the guide text.
    Choice(String),
    /// A one-off item (gem, ring, currency). Shown, but not a permanent character stat.
    Item(String),
}

impl RewardKind {
    /// Permanent rewards make a step important and are reported when skipped.
    pub fn is_permanent(&self) -> bool {
        !matches!(self, Self::Item(_))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reward {
    pub kind: RewardKind,
    /// Boss, item or NPC that grants it (in-game English name).
    pub source: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Tag {
    /// Can be skipped; hidden unless "show optionals" is on or it has a permanent reward.
    Optional,
    /// Only for a fresh league start.
    LeagueStart,
    /// Always shown and highlighted ("não pule").
    Important,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// Stable ID: players' progress is stored by it, so it MUST NOT change once published.
    pub id: String,
    pub act: u32,
    /// Area IDs (normalised, as in the log) where this step happens. Usually one; several when
    /// the game uses more than one ID for the same place, or a patch renamed it.
    pub areas: Vec<String>,
    /// Short to-do lines, in order. Each may carry the reward it gives.
    pub tasks: Vec<Task>,
    pub tags: BTreeSet<Tag>,
    /// The step's area is a town. Towns are visited all the time (shopping, portals), so they
    /// only advance the guide when they are the very next step, never by skipping others.
    pub town: bool,
}

/// One line of a step: a short instruction and, optionally, what it gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Task {
    pub text: Text,
    pub reward: Option<Reward>,
    /// Shown only with "show optionals" on.
    pub optional: bool,
}

impl Step {
    pub fn rewards(&self) -> impl Iterator<Item = &Reward> {
        self.tasks.iter().filter_map(|t| t.reward.as_ref())
    }

    pub fn is_at(&self, area_id: &str) -> bool {
        self.areas.iter().any(|a| a == area_id)
    }

    /// Steps with a permanent reward are never hidden (SPEC-0002 REQ "Recompensas importantes").
    pub fn is_important(&self) -> bool {
        self.tags.contains(&Tag::Important) || self.rewards().any(|r| r.kind.is_permanent())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GuideSettings {
    pub show_optionals: bool,
    pub league_start: bool,
}

impl Default for GuideSettings {
    fn default() -> Self {
        Self {
            show_optionals: false,
            league_start: true,
        }
    }
}

/// How far ahead an area change may jump (SPEC-0002 REQ "Avanço automático pela área").
pub const LOOKAHEAD: usize = 8;
/// A manual move wins over automatic advance for this long.
pub const MANUAL_GRACE_MS: u64 = 2_000;
/// Warn when the next area is this many levels above the character.
pub const LEVEL_WARNING_GAP: f32 = 3.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Advance {
    pub from: usize,
    pub to: usize,
    /// Important steps jumped over on the way (shown as "perdido" in the HUD).
    pub skipped_important: Vec<usize>,
}

#[derive(Debug, Clone)]
pub struct GuideEngine {
    steps: Vec<Step>,
    settings: GuideSettings,
    current: usize,
    last_manual_ms: Option<u64>,
    respawn_pending: bool,
    missed: BTreeSet<usize>,
}

impl GuideEngine {
    /// Starts at the first visible step.
    pub fn new(steps: Vec<Step>, settings: GuideSettings) -> Self {
        let mut e = Self {
            steps,
            settings,
            current: 0,
            last_manual_ms: None,
            respawn_pending: false,
            missed: BTreeSet::new(),
        };
        if !e.is_visible(0) {
            e.current = e.next_visible(0).unwrap_or(0);
        }
        e
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    pub fn current_index(&self) -> usize {
        self.current
    }

    pub fn current(&self) -> Option<&Step> {
        self.steps.get(self.current)
    }

    /// The next `n` visible steps after the current one (HUD preview).
    pub fn upcoming(&self, n: usize) -> Vec<&Step> {
        (self.current + 1..self.steps.len())
            .filter(|&i| self.is_visible(i))
            .take(n)
            .map(|i| &self.steps[i])
            .collect()
    }

    /// Important steps the player skipped (permanent rewards possibly missed).
    pub fn missed(&self) -> impl Iterator<Item = &Step> {
        self.missed.iter().map(|&i| &self.steps[i])
    }

    pub fn settings(&self) -> GuideSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: GuideSettings) {
        self.settings = settings;
        if !self.is_visible(self.current)
            && let Some(i) = self.next_visible(self.current)
        {
            self.current = i;
        }
    }

    pub fn is_visible(&self, i: usize) -> bool {
        let Some(s) = self.steps.get(i) else {
            return false;
        };
        if s.tags.contains(&Tag::LeagueStart) && !self.settings.league_start {
            return false;
        }
        !(s.tags.contains(&Tag::Optional) && !self.settings.show_optionals && !s.is_important())
    }

    /// Call on every `AreaChanged` that is not `initial`. Moves forward to the area's step (up to
    /// [`LOOKAHEAD`] steps), or back to it when the player returned to an area the guide already
    /// passed (towns excepted).
    pub fn on_area(&mut self, area_id: &str, now_ms: u64) -> Option<Advance> {
        if std::mem::take(&mut self.respawn_pending) {
            return None;
        }
        if self
            .last_manual_ms
            .is_some_and(|t| now_ms.saturating_sub(t) < MANUAL_GRACE_MS)
        {
            return None;
        }
        // The player went to a skipped step's area after all (different route order): not missed.
        let steps = &self.steps;
        self.missed.retain(|&i| !steps[i].is_at(area_id));
        if self.current().is_some_and(|s| s.is_at(area_id)) {
            return None;
        }
        let candidates: Vec<usize> = (self.current + 1..self.steps.len())
            .filter(|&i| self.is_visible(i))
            .take(LOOKAHEAD)
            .collect();
        let Some(pos) = candidates
            .iter()
            .position(|&i| self.steps[i].is_at(area_id))
        else {
            return self.back_to(area_id);
        };
        let to = candidates[pos];
        // Towns and hubs (areas the route passes through more than once) only advance when they
        // are the very next step. Measured on a real campaign: an early trip to town jumped over
        // two areas, and walking back through Jungle Ruins (Act 3 hub) jumped over five.
        let revisit = self.steps[..=self.current].iter().any(|s| s.is_at(area_id));
        if pos > 0 && (self.steps[to].town || revisit) {
            return None;
        }
        let skipped_important: Vec<usize> = candidates[..pos]
            .iter()
            .copied()
            .filter(|&i| self.steps[i].is_important())
            .collect();
        self.missed.extend(skipped_important.iter().copied());
        // Reaching an important step again (e.g. the player went back) clears it from "missed".
        self.missed.remove(&to);
        let from = std::mem::replace(&mut self.current, to);
        Some(Advance {
            from,
            to,
            skipped_important,
        })
    }

    /// The player is in an area the guide already passed (e.g. went back to Grelwood from the
    /// Grim Tangle): show that area's step again. Only the last [`LOOKAHEAD`] visible steps are
    /// searched, so walking on reaches the step the player left. Towns and hubs (areas of more
    /// than one step) never pull the guide back: the player passes through them all the time.
    fn back_to(&mut self, area_id: &str) -> Option<Advance> {
        let to = (0..self.current)
            .rev()
            .filter(|&i| self.is_visible(i))
            .take(LOOKAHEAD)
            .find(|&i| self.steps[i].is_at(area_id))?;
        let hub = self.steps.iter().filter(|s| s.is_at(area_id)).count() > 1;
        if self.steps[to].town || hub {
            return None;
        }
        let from = std::mem::replace(&mut self.current, to);
        Some(Advance {
            from,
            to,
            skipped_important: Vec::new(),
        })
    }

    /// Places the guide at the first visible step for `area_id`, anywhere in the guide. Used once
    /// for a character with no saved progress (the app was installed mid-campaign). Returns false
    /// when no step uses that area (e.g. endgame maps): the guide stays where it is.
    pub fn sync_to_area(&mut self, area_id: &str) -> bool {
        match (0..self.steps.len()).find(|&i| self.is_visible(i) && self.steps[i].is_at(area_id)) {
            Some(i) => {
                self.current = i;
                self.missed.clear();
                true
            }
            None => false,
        }
    }

    /// IDs of the steps reported as missed, for saving progress.
    pub fn missed_ids(&self) -> Vec<String> {
        self.missed
            .iter()
            .map(|&i| self.steps[i].id.clone())
            .collect()
    }

    /// Call on the active character's death: the next area event is only the respawn.
    pub fn on_death(&mut self) {
        self.respawn_pending = true;
    }

    /// Manual "next step". Returns false at the end of the guide.
    pub fn next(&mut self, now_ms: u64) -> bool {
        self.last_manual_ms = Some(now_ms);
        match self.next_visible(self.current) {
            Some(i) => {
                self.current = i;
                true
            }
            None => false,
        }
    }

    /// Manual "previous step". Returns false at the start.
    pub fn prev(&mut self, now_ms: u64) -> bool {
        self.last_manual_ms = Some(now_ms);
        match (0..self.current).rev().find(|&i| self.is_visible(i)) {
            Some(i) => {
                self.current = i;
                true
            }
            None => false,
        }
    }

    /// Restores saved progress by step ID. Unknown IDs (guide changed) keep the current step.
    pub fn restore(&mut self, step_id: &str, missed_ids: &[String]) -> bool {
        self.missed = self
            .steps
            .iter()
            .enumerate()
            .filter(|(_, s)| missed_ids.contains(&s.id))
            .map(|(i, _)| i)
            .collect();
        match self.steps.iter().position(|s| s.id == step_id) {
            Some(i) => {
                self.current = i;
                true
            }
            None => false,
        }
    }

    /// Levels the character is below the next step's area minimum, when above the warning gap.
    /// `area_min_level` looks up `data/areas.json`.
    pub fn level_gap(
        &self,
        character_level: u32,
        area_min_level: impl Fn(&str) -> Option<f32>,
    ) -> Option<f32> {
        let next = self
            .upcoming(1)
            .into_iter()
            .next()
            .or_else(|| self.current())?;
        let min = next.areas.iter().find_map(|a| area_min_level(a))?;
        #[allow(clippy::cast_precision_loss)] // levels are <= 100
        let gap = min - character_level as f32;
        (gap > LEVEL_WARNING_GAP).then_some(gap)
    }

    fn next_visible(&self, from: usize) -> Option<usize> {
        (from + 1..self.steps.len()).find(|&i| self.is_visible(i))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(id: &str, area: &str, tags: &[Tag], reward: bool) -> Step {
        Step {
            id: id.into(),
            act: 1,
            areas: vec![area.into()],
            tasks: vec![Task {
                text: Text::default(),
                reward: reward.then(|| Reward {
                    kind: RewardKind::PassivePoints(2),
                    source: "Boss".into(),
                }),
                optional: false,
            }],
            tags: tags.iter().copied().collect(),
            town: area.ends_with("_town"),
        }
    }

    #[test]
    fn item_rewards_do_not_make_a_step_important() {
        let mut s = step("s", "a", &[Tag::Optional], false);
        s.tasks[0].reward = Some(Reward {
            kind: RewardKind::Item("Uncut Support Gem".into()),
            source: "Renly".into(),
        });
        assert!(!s.is_important());
    }

    #[test]
    fn town_never_skips_steps() {
        let mut e = engine();
        e.on_area("g1_town", 0); // s1 (town, immediate next): ok
        e.on_area("g1_2", 0); // s2
        // Back to town early: the next town step (s5) is 2 visible steps ahead -> no jump.
        assert!(e.on_area("g1_town", 0).is_none());
        assert_eq!(e.current().unwrap().id, "s2");
        e.on_area("g1_4", 0); // s4
        assert_eq!(
            e.on_area("g1_town", 0).unwrap().to,
            5,
            "now it is the next step"
        );
    }

    #[test]
    fn sync_to_area_for_a_new_character() {
        let mut e = engine();
        assert!(e.sync_to_area("g1_4"));
        assert_eq!(e.current().unwrap().id, "s4");
        assert!(!e.sync_to_area("map_oasis"), "endgame area: no move");
        assert_eq!(e.current().unwrap().id, "s4");
    }

    #[test]
    fn hub_area_revisit_never_skips_steps() {
        let mut e = GuideEngine::new(
            vec![
                step("hub", "hub", &[], false),
                step("a", "a", &[], false),
                step("b", "b", &[], false),
                step("hub-2", "hub", &[], false),
            ],
            GuideSettings::default(),
        );
        e.on_area("a", 0);
        assert!(
            e.on_area("hub", 0).is_none(),
            "walking back through the hub"
        );
        assert_eq!(e.current().unwrap().id, "a");
        e.on_area("b", 0);
        assert_eq!(e.on_area("hub", 0).unwrap().to, 3, "hub is next now");
    }

    #[test]
    fn visiting_a_missed_area_later_clears_it() {
        let mut e = engine();
        e.on_area("g1_town", 0);
        e.on_area("g1_4", 0); // skips s2 (important)
        assert_eq!(e.missed().count(), 1);
        assert_eq!(
            e.on_area("g1_2", 0).unwrap().to,
            2,
            "behind: back to its step"
        );
        assert_eq!(e.missed().count(), 0, "but it was done after all");
    }

    fn engine() -> GuideEngine {
        GuideEngine::new(
            vec![
                step("s0", "g1_1", &[], false),
                step("s1", "g1_town", &[], false),
                step("s2", "g1_2", &[], true),
                step("s3", "g1_3", &[Tag::Optional], false),
                step("s4", "g1_4", &[], false),
                step("s5", "g1_town", &[], false),
                step("s6", "g1_5", &[], false),
            ],
            GuideSettings::default(),
        )
    }

    #[test]
    fn advances_to_matching_area() {
        let mut e = engine();
        let a = e.on_area("g1_town", 10_000).unwrap();
        assert_eq!((a.from, a.to), (0, 1));
        assert_eq!(e.current().unwrap().id, "s1");
        assert!(
            e.on_area("g1_town", 11_000).is_none(),
            "same area again does nothing"
        );
    }

    #[test]
    fn goes_back_to_a_passed_area_but_not_to_town() {
        let mut e = engine();
        e.on_area("g1_town", 0);
        e.on_area("g1_2", 0);
        e.on_area("g1_4", 0);
        e.on_area("g1_town", 0); // s5
        assert_eq!(e.current().unwrap().id, "s5");
        // Back to Grelwood (behind, a single step): the guide follows.
        assert_eq!(e.on_area("g1_4", 0).unwrap().to, 4);
        // Town again: it is the next step, so it advances; the earlier town step never wins.
        assert_eq!(e.on_area("g1_town", 0).unwrap().to, 5);
        e.on_area("g1_5", 0); // s6
        assert!(e.on_area("g1_town", 0).is_none(), "town behind: stays");
        assert_eq!(e.current().unwrap().id, "s6");
        // Walking on after going back reaches the step the player left.
        e.on_area("g1_4", 0);
        assert_eq!(e.on_area("g1_5", 0).unwrap().to, 6);
    }

    #[test]
    fn optional_without_reward_is_hidden_by_default() {
        let e = engine();
        assert!(!e.is_visible(3));
        assert_eq!(
            e.upcoming(3)
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            ["s1", "s2", "s4"]
        );
    }

    #[test]
    fn skipping_an_important_step_is_reported_as_missed() {
        let mut e = engine();
        e.on_area("g1_town", 0);
        let a = e.on_area("g1_4", 0).unwrap();
        assert_eq!(a.skipped_important, [2]);
        assert_eq!(
            e.missed().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["s2"]
        );
    }

    #[test]
    fn manual_move_wins_for_two_seconds() {
        let mut e = engine();
        assert!(e.next(1_000)); // -> s1
        assert!(e.next(1_000)); // -> s2
        assert!(
            e.on_area("g1_4", 2_500).is_none(),
            "inside the grace window"
        );
        assert_eq!(e.on_area("g1_4", 3_100).unwrap().to, 4);
    }

    #[test]
    fn death_ignores_the_respawn_area() {
        let mut e = engine();
        e.on_area("g1_town", 0);
        e.on_death();
        assert!(e.on_area("g1_2", 0).is_none(), "respawn is ignored");
        assert_eq!(
            e.on_area("g1_2", 0).unwrap().to,
            2,
            "a real entry afterwards counts"
        );
    }

    #[test]
    fn lookahead_is_bounded() {
        let mut steps: Vec<Step> = (0..12)
            .map(|i| step(&format!("s{i}"), &format!("a{i}"), &[], false))
            .collect();
        steps.push(step("far", "far_area", &[], false));
        let mut e = GuideEngine::new(steps, GuideSettings::default());
        assert!(
            e.on_area("far_area", 0).is_none(),
            "12 steps ahead is beyond the lookahead"
        );
        assert_eq!(e.on_area("a8", 0).unwrap().to, 8);
    }

    #[test]
    fn restore_by_id_and_unknown_id() {
        let mut e = engine();
        assert!(e.restore("s4", &["s2".into()]));
        assert_eq!(e.current().unwrap().id, "s4");
        assert_eq!(e.missed().count(), 1);
        assert!(!e.restore("gone-in-1.0", &[]));
        assert_eq!(e.current().unwrap().id, "s4");
    }

    #[test]
    fn level_gap_warns_only_above_threshold() {
        let mut e = engine();
        e.on_area("g1_town", 0);
        let lookup = |id: &str| (id == "g1_2").then_some(19.0);
        assert_eq!(e.level_gap(14, lookup), Some(5.0));
        assert_eq!(e.level_gap(17, lookup), None);
    }

    #[test]
    fn league_start_steps_follow_the_setting() {
        let mut e = GuideEngine::new(
            vec![
                step("a", "x", &[], false),
                step("b", "y", &[Tag::LeagueStart], false),
                step("c", "z", &[], false),
            ],
            GuideSettings {
                show_optionals: false,
                league_start: false,
            },
        );
        assert_eq!(
            e.upcoming(5)
                .iter()
                .map(|s| s.id.as_str())
                .collect::<Vec<_>>(),
            ["c"]
        );
        e.set_settings(GuideSettings {
            show_optionals: false,
            league_start: true,
        });
        assert_eq!(e.upcoming(5).len(), 2);
    }
}
