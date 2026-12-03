//! Reads the real `Client.txt` (read-only) and prints the reconstructed state.
//! Character names are masked so the output can be shared.
//!
//! `cargo run --release -p vibe-platform --example read_client_log [path] [--follow-secs N]`

use std::time::{Duration, Instant};

use vibe_core::{Change, GameState, parse_line};
use vibe_platform::{LogTailer, find_client_log};

fn mask(name: &str) -> String {
    let first: String = name.chars().take(1).collect();
    format!("{first}***")
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mut path = None;
    let mut follow = 0u64;
    while let Some(a) = args.next() {
        if a == "--follow-secs" {
            follow = args.next().and_then(|s| s.parse().ok()).unwrap_or(0);
        } else {
            path = Some(a.into());
        }
    }
    let Some(path) = path.or_else(find_client_log) else {
        eprintln!("Client.txt not found; pass the path as an argument");
        std::process::exit(2);
    };
    println!("log: {}", std::path::Path::new(&path).display());

    let mut tailer = LogTailer::new(&path);
    let mut state = GameState::new();

    let t0 = Instant::now();
    let batch = tailer.poll().expect("read Client.txt");
    let read = t0.elapsed();
    let t1 = Instant::now();
    let (mut events, mut changes) = (0usize, 0usize);
    for line in &batch.lines {
        if let Some(parsed) = parse_line(line) {
            events += 1;
            changes += state.apply(&parsed, batch.initial).len();
        }
    }
    let parse = t1.elapsed();
    println!(
        "backscan: {} lines, {events} events, {changes} changes | read {read:?}, parse+apply {parse:?}",
        batch.lines.len()
    );

    for c in state.characters() {
        println!(
            "  character {} class={} level={} deaths={} area={:?}",
            mask(&c.name),
            c.class,
            c.level,
            c.deaths,
            c.area.as_ref().map(|a| (&a.id, a.level))
        );
    }
    match state.active() {
        Some(c) => println!("active: {} ({} lvl {})", mask(&c.name), c.class, c.level),
        None => println!("active: none yet"),
    }
    println!("current area: {:?}", state.area().map(|a| (&a.id, a.level)));

    if follow > 0 {
        println!("following for {follow}s (poll every 500 ms)...");
        let end = Instant::now() + Duration::from_secs(follow);
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(500));
            let Ok(batch) = tailer.poll() else { continue };
            for line in &batch.lines {
                if let Some(parsed) = parse_line(line) {
                    for ch in state.apply(&parsed, false) {
                        match ch {
                            Change::AreaChanged { area, .. } => {
                                println!("  [live] area -> {} (lvl {})", area.id, area.level);
                            }
                            Change::LevelChanged {
                                character, level, ..
                            } => {
                                println!("  [live] {} -> level {level}", mask(&character));
                            }
                            other => println!("  [live] {other:?}"),
                        }
                    }
                }
            }
        }
    }
}
