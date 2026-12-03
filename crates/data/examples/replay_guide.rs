//! Replays a real campaign from `Client.txt` through the guide engine (read-only).
//!
//! Finds the first character that reaches level 2 (a fresh campaign), then feeds every area
//! change of that run into `GuideEngine` until the guide ends or the player leaves the guided acts.
//! Prints each step change and the permanent rewards reported as missed.
//!
//! `cargo run -p vibe-data --example replay_guide -- "<path to Client.txt>"`

use vibe_core::guide::{GuideEngine, GuideSettings};
use vibe_core::{LogEvent, parse_line};
use vibe_data::{load_areas, load_guide, repo_root};

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("pass the path to Client.txt");
    let root = repo_root();
    let areas = load_areas(&root.join("data/areas.json")).expect("areas");
    let steps = load_guide(&root.join("guide"), &areas).expect("guide");
    let last_act = steps.iter().map(|s| s.act).max().unwrap_or(1);
    let mut engine = GuideEngine::new(steps, GuideSettings::default());

    let bytes = std::fs::read(&path).expect("read Client.txt");
    let text = String::from_utf8_lossy(&bytes);
    let events: Vec<LogEvent> = text
        .lines()
        .filter_map(parse_line)
        .map(|l| l.event)
        .collect();

    // Start right before the first "is now level 2": that character's fresh campaign.
    let Some(start) = events
        .iter()
        .position(|e| matches!(e, LogEvent::LevelUp { level: 2, .. }))
    else {
        println!("no fresh campaign (level 2) found in this log");
        return;
    };
    let LogEvent::LevelUp { class, .. } = &events[start] else {
        unreachable!()
    };
    // Areas entered before level 2 (the beach) are just before `start`.
    let begin = events[..start]
        .iter()
        .rposition(|e| matches!(e, LogEvent::LogOpened | LogEvent::Login))
        .unwrap_or(0);
    println!("campaign of a {class}, replaying from event {begin}");
    println!("start: {}", engine.current().map_or("-", |s| s.id.as_str()));

    let mut t = 0u64;
    let mut level = 1u32;
    for e in &events[begin..] {
        t += 10_000; // log lines are far apart; keep the manual grace window irrelevant
        match e {
            LogEvent::LevelUp { level: l, .. } => level = *l,
            LogEvent::Death { .. } => engine.on_death(),
            LogEvent::AreaGenerated { area_id, .. } => {
                let act = areas.get(area_id).map(|a| a.act);
                if act.is_some_and(|a| a > last_act) {
                    println!("left the guided acts at {area_id} (lvl {level})");
                    break;
                }
                if let Some(adv) = engine.on_area(area_id, t) {
                    let to = &engine.steps()[adv.to];
                    let skipped: Vec<&str> = adv
                        .skipped_important
                        .iter()
                        .map(|&i| engine.steps()[i].id.as_str())
                        .collect();
                    println!(
                        "  lvl {level:>2} {area_id:<10} -> {:<20}{}",
                        to.id,
                        if skipped.is_empty() {
                            String::new()
                        } else {
                            format!("  SKIPPED {skipped:?}")
                        }
                    );
                }
            }
            _ => {}
        }
    }
    println!(
        "final step: {}",
        engine.current().map_or("-", |s| s.id.as_str())
    );
    let missed: Vec<&str> = engine.missed().map(|s| s.id.as_str()).collect();
    println!("missed important: {missed:?}");
}
