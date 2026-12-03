//! Loads and validates `data/areas.json` (generated) and `guide/act-*.json` (authored).
//!
//! Governing: ADR-0004 (data files, not code), SPEC-0002 REQ "Modelo do guia" (validation fails
//! before a broken guide reaches the player).
//!
//! Adapting to a new patch (e.g. PoE2 1.0): re-run `cargo run -p xtask -- import-areas`, add or
//! edit `guide/act-N.json`, then `cargo test -p vibe-data` lists every problem by file and step.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use vibe_core::guide::{Element, Reward, RewardKind, Step, Tag, Task, Text};

// ---------- areas ----------

#[derive(Debug, Clone, Deserialize, PartialEq)]
pub struct Area {
    pub id: String,
    pub act: u32,
    pub name: String,
    pub level_min: Option<f32>,
    pub level_max: Option<f32>,
    #[serde(default)]
    pub town: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AreaFile {
    pub patch: String,
    pub areas: Vec<Area>,
}

#[derive(Debug, Clone)]
pub struct Areas {
    pub patch: String,
    by_id: BTreeMap<String, Area>,
}

impl Areas {
    /// Builds the table from a list (tests and tools). Later duplicates replace earlier ones.
    pub fn from_list(patch: impl Into<String>, list: Vec<Area>) -> Self {
        let by_id = list.into_iter().map(|a| (a.id.clone(), a)).collect();
        Self {
            patch: patch.into(),
            by_id,
        }
    }

    pub fn get(&self, id: &str) -> Option<&Area> {
        self.by_id.get(id)
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn min_level(&self, id: &str) -> Option<f32> {
        self.get(id).and_then(|a| a.level_min)
    }
}

// ---------- guide file format ----------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct GuideFile {
    act: u32,
    /// Play order of this file among all guide files. Defaults to `act * 10`, so acts keep their
    /// natural order and interludes (or a new act in 1.0) can be slotted anywhere.
    #[serde(default)]
    order: Option<u32>,
    patch: String,
    /// "draft" until checked in game.
    #[allow(dead_code)]
    status: String,
    steps: Vec<StepDto>,
}

/// `"area": "g1_2"` or `"area": ["g4_8a", "g4_8b"]`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum OneOrMany {
    One(String),
    Many(Vec<String>),
}

impl OneOrMany {
    fn into_vec(self) -> Vec<String> {
        match self {
            Self::One(s) => vec![s],
            Self::Many(v) => v,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepDto {
    id: String,
    area: OneOrMany,
    /// Explicit opt-in for a step that happens in another act's area (e.g. a reward collected
    /// back in an earlier town). Without it, such a step is reported as a mistake.
    #[serde(default)]
    allow_other_act: bool,
    /// Short to-do lines, in order.
    tasks: Vec<TaskDto>,
    #[serde(default)]
    tags: Vec<TagDto>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TaskDto {
    pt: String,
    en: String,
    #[serde(default)]
    reward: Option<RewardDto>,
    #[serde(default)]
    optional: bool,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TagDto {
    Optional,
    LeagueStart,
    Important,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RewardDto {
    kind: RewardKindDto,
    #[serde(default)]
    value: Option<u32>,
    #[serde(default)]
    element: Option<ElementDto>,
    #[serde(default)]
    name: Option<String>,
    /// Boss, NPC or item that grants it (optional: the task text usually says it).
    #[serde(default)]
    source: String,
}

#[derive(Debug, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum RewardKindDto {
    PassivePoints,
    Resistance,
    Spirit,
    MaxLife,
    MaxLifePercent,
    MaxManaPercent,
    Unlock,
    Choice,
    Item,
}

#[derive(Debug, Deserialize, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum ElementDto {
    Fire,
    Cold,
    Lightning,
    Chaos,
}

// ---------- errors ----------

/// One problem found while loading or validating, with enough context to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    pub file: PathBuf,
    pub step: Option<String>,
    pub message: String,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.file.display())?;
        if let Some(s) = &self.step {
            write!(f, " [step {s}]")?;
        }
        write!(f, ": {}", self.message)
    }
}

// ---------- loading ----------

/// # Errors
/// File missing or not valid area JSON.
pub fn load_areas(path: &Path) -> Result<Areas, Problem> {
    let problem = |message: String| Problem {
        file: path.to_path_buf(),
        step: None,
        message,
    };
    let text = std::fs::read_to_string(path).map_err(|e| problem(e.to_string()))?;
    let file: AreaFile = serde_json::from_str(&text).map_err(|e| problem(e.to_string()))?;
    let mut by_id = BTreeMap::new();
    for a in file.areas {
        if by_id.insert(a.id.clone(), a.clone()).is_some() {
            return Err(problem(format!("duplicate area id {}", a.id)));
        }
    }
    Ok(Areas {
        patch: file.patch,
        by_id,
    })
}

/// Loads every `act-*.json` in `dir`, ordered by act, and validates it against `areas`.
/// Returns the steps in play order, or every problem found (not just the first).
///
/// # Errors
/// All problems found, each with file and step ID.
pub fn load_guide(dir: &Path, areas: &Areas) -> Result<Vec<Step>, Vec<Problem>> {
    let mut problems = Vec::new();
    let mut files: Vec<(u32, PathBuf, GuideFile)> = Vec::new();

    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            return Err(vec![Problem {
                file: dir.to_path_buf(),
                step: None,
                message: e.to_string(),
            }]);
        }
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let is_json = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("json"));
        if !(name.starts_with("act-") && is_json) {
            continue;
        }
        let parsed = std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| serde_json::from_str::<GuideFile>(&t).map_err(|e| e.to_string()));
        match parsed {
            Ok(g) => files.push((g.order.unwrap_or(g.act * 10), path, g)),
            Err(message) => problems.push(Problem {
                file: path,
                step: None,
                message,
            }),
        }
    }
    files.sort_by_key(|(order, _, _)| *order);

    let mut seen_ids = HashSet::new();
    let mut seen_acts = BTreeSet::new();
    let mut steps = Vec::new();
    for (_, path, file) in files {
        let act = file.act;
        if !seen_acts.insert(act) {
            problems.push(Problem {
                file: path.clone(),
                step: None,
                message: format!("act {act} defined twice"),
            });
        }
        if file.patch != areas.patch {
            problems.push(Problem {
                file: path.clone(),
                step: None,
                message: format!(
                    "guide written for patch {} but data/areas.json is patch {}",
                    file.patch, areas.patch
                ),
            });
        }
        if file.steps.is_empty() {
            problems.push(Problem {
                file: path.clone(),
                step: None,
                message: "no steps".into(),
            });
        }
        for dto in file.steps {
            match convert_step(act, dto, areas, &mut seen_ids) {
                Ok(s) => steps.push(s),
                Err((step, message)) => problems.push(Problem {
                    file: path.clone(),
                    step: Some(step),
                    message,
                }),
            }
        }
    }
    if problems.is_empty() {
        Ok(steps)
    } else {
        Err(problems)
    }
}

fn convert_step(
    act: u32,
    dto: StepDto,
    areas: &Areas,
    seen: &mut HashSet<String>,
) -> Result<Step, (String, String)> {
    let id = dto.id.clone();
    let fail = |m: String| (id.clone(), m);
    if id.trim().is_empty() || id.contains(char::is_whitespace) {
        return Err(fail("step id must be non-empty and without spaces".into()));
    }
    if !seen.insert(id.clone()) {
        return Err(fail("duplicate step id".into()));
    }
    let area_ids = dto.area.into_vec();
    if area_ids.is_empty() {
        return Err(fail("at least one area is required".into()));
    }
    let mut town = false;
    for area_id in &area_ids {
        let Some(area) = areas.get(area_id) else {
            return Err(fail(format!(
                "area {area_id} does not exist in data/areas.json"
            )));
        };
        if area.act != act && !dto.allow_other_act {
            return Err(fail(format!(
                "area {area_id} belongs to act {}, not act {act} (set \"allow_other_act\": true if intended)",
                area.act
            )));
        }
        town |= area.town;
    }
    if dto.tasks.is_empty() {
        return Err(fail("a step needs at least one task".into()));
    }
    let mut tasks = Vec::with_capacity(dto.tasks.len());
    for (n, t) in dto.tasks.into_iter().enumerate() {
        if t.pt.trim().is_empty() || t.en.trim().is_empty() {
            return Err(fail(format!(
                "task {}: both pt and en texts are required",
                n + 1
            )));
        }
        let reward = t
            .reward
            .map(convert_reward)
            .transpose()
            .map_err(|e| fail(format!("task {}: {e}", n + 1)))?;
        tasks.push(Task {
            text: Text { pt: t.pt, en: t.en },
            reward,
            optional: t.optional,
        });
    }
    let tags = dto
        .tags
        .into_iter()
        .map(|t| match t {
            TagDto::Optional => Tag::Optional,
            TagDto::LeagueStart => Tag::LeagueStart,
            TagDto::Important => Tag::Important,
        })
        .collect();
    Ok(Step {
        id: dto.id,
        act,
        areas: area_ids,
        tasks,
        tags,
        town,
    })
}

fn convert_reward(r: RewardDto) -> Result<Reward, String> {
    let need_value = || {
        r.value
            .filter(|v| *v > 0)
            .ok_or_else(|| format!("{:?} reward needs a positive value", r.kind))
    };
    let need_name = || {
        r.name
            .clone()
            .filter(|n| !n.trim().is_empty())
            .ok_or_else(|| format!("{:?} reward needs a name", r.kind))
    };
    let kind = match r.kind {
        RewardKindDto::PassivePoints => RewardKind::PassivePoints(need_value()?),
        RewardKindDto::Spirit => RewardKind::Spirit(need_value()?),
        RewardKindDto::MaxLife => RewardKind::MaxLife(need_value()?),
        RewardKindDto::MaxLifePercent => RewardKind::MaxLifePercent(need_value()?),
        RewardKindDto::MaxManaPercent => RewardKind::MaxManaPercent(need_value()?),
        RewardKindDto::Resistance => RewardKind::Resistance {
            element: match r.element.ok_or("resistance reward needs an element")? {
                ElementDto::Fire => Element::Fire,
                ElementDto::Cold => Element::Cold,
                ElementDto::Lightning => Element::Lightning,
                ElementDto::Chaos => Element::Chaos,
            },
            percent: need_value()?,
        },
        RewardKindDto::Unlock => RewardKind::Unlock(need_name()?),
        RewardKindDto::Choice => RewardKind::Choice(need_name()?),
        RewardKindDto::Item => RewardKind::Item(need_name()?),
    };
    Ok(Reward {
        kind,
        source: r.source,
    })
}

/// Repository root (two levels above this crate).
///
/// # Panics
/// Never in practice: the crate always lives at `<root>/crates/data`.
pub fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("repo root")
        .to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The real files in the repository. This is the safety net when the game changes:
    /// it fails with the exact file and step that need fixing.
    #[test]
    fn repository_guide_is_valid() {
        let root = repo_root();
        let areas = load_areas(&root.join("data/areas.json")).expect("data/areas.json");
        assert!(!areas.is_empty());
        match load_guide(&root.join("guide"), &areas) {
            Ok(steps) => assert_ne!(steps.len(), 0, "guide has no steps"),
            Err(problems) => {
                let list: Vec<String> = problems.iter().map(ToString::to_string).collect();
                panic!("guide has {} problem(s):\n{}", list.len(), list.join("\n"));
            }
        }
    }

    fn areas() -> Areas {
        let mut by_id = BTreeMap::new();
        for (id, act) in [("g1_1", 1), ("g1_2", 1), ("g2_1", 2)] {
            by_id.insert(
                id.to_owned(),
                Area {
                    id: id.into(),
                    act,
                    name: id.into(),
                    level_min: None,
                    level_max: None,
                    town: false,
                },
            );
        }
        Areas {
            patch: "0.5".into(),
            by_id,
        }
    }

    fn tmp_guide(files: &[(&str, &str)]) -> PathBuf {
        use std::sync::atomic::{AtomicU32, Ordering};
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!(
            "vibe-guide-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, body) in files {
            std::fs::write(dir.join(name), body).unwrap();
        }
        dir
    }

    #[test]
    fn reports_every_problem_with_context() {
        let dir = tmp_guide(&[(
            "act-1.json",
            r#"{"act":1,"patch":"0.5","status":"draft","steps":[
                {"id":"a","area":"g1_1","tasks":[{"pt":"x","en":"x"}]},
                {"id":"a","area":"g1_2","tasks":[{"pt":"x","en":"x"}]},
                {"id":"b","area":"gone_in_1_0","tasks":[{"pt":"x","en":"x"}]},
                {"id":"c","area":"g2_1","tasks":[{"pt":"x","en":"x"}]},
                {"id":"d","area":"g1_2","tasks":[{"pt":"x","en":"x","reward":{"kind":"resistance","value":10,"source":"Beira"}}]}
            ]}"#,
        )]);
        let problems = load_guide(&dir, &areas()).unwrap_err();
        let msgs: Vec<String> = problems.iter().map(ToString::to_string).collect();
        assert_eq!(problems.len(), 4, "{msgs:#?}");
        assert!(
            msgs.iter()
                .any(|m| m.contains("[step a]") && m.contains("duplicate"))
        );
        assert!(
            msgs.iter()
                .any(|m| m.contains("[step b]") && m.contains("does not exist"))
        );
        assert!(
            msgs.iter()
                .any(|m| m.contains("[step c]") && m.contains("act 2"))
        );
        assert!(
            msgs.iter()
                .any(|m| m.contains("[step d]") && m.contains("element"))
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn order_field_multi_area_and_other_act() {
        let dir = tmp_guide(&[
            // Interlude-like file played before act 1 thanks to `order`.
            (
                "act-2.json",
                r#"{"act":2,"order":5,"patch":"0.5","status":"draft","steps":[
                    {"id":"z","area":"g2_1","tasks":[{"pt":"x","en":"x"}]},
                    {"id":"back","area":"g1_1","allow_other_act":true,"tasks":[{"pt":"x","en":"x"}]}
                ]}"#,
            ),
            (
                "act-1.json",
                r#"{"act":1,"patch":"0.5","status":"draft","steps":[{"id":"a","area":["g1_1","g1_2"],"tasks":[{"pt":"x","en":"x"}]}]}"#,
            ),
        ]);
        let steps = load_guide(&dir, &areas()).unwrap();
        assert_eq!(
            steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["z", "back", "a"]
        );
        assert!(steps[2].is_at("g1_2"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn patch_mismatch_is_reported() {
        let dir = tmp_guide(&[(
            "act-1.json",
            r#"{"act":1,"patch":"1.0","status":"draft","steps":[{"id":"a","area":"g1_1","tasks":[{"pt":"x","en":"x"}]}]}"#,
        )]);
        let problems = load_guide(&dir, &areas()).unwrap_err();
        assert!(problems[0].message.contains("patch 1.0"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn acts_are_ordered_and_unknown_fields_rejected() {
        let dir = tmp_guide(&[
            (
                "act-2.json",
                r#"{"act":2,"patch":"0.5","status":"draft","steps":[{"id":"z","area":"g2_1","tasks":[{"pt":"x","en":"x"}]}]}"#,
            ),
            (
                "act-1.json",
                r#"{"act":1,"patch":"0.5","status":"draft","steps":[{"id":"a","area":"g1_1","tasks":[{"pt":"x","en":"x"}]}]}"#,
            ),
        ]);
        let steps = load_guide(&dir, &areas()).unwrap();
        assert_eq!(
            steps.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            ["a", "z"]
        );
        std::fs::write(
            dir.join("act-3.json"),
            r#"{"act":3,"patch":"0.5","status":"draft","typo_field":1,"steps":[]}"#,
        )
        .unwrap();
        assert!(load_guide(&dir, &areas()).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
