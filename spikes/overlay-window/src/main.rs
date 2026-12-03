//! Spike: validate ADR-0001 (egui/wgpu overlay) before committing to the stack.
//!
//! Checks, on a real Windows desktop:
//! - transparent, borderless, always-on-top, click-through window, hidden from the taskbar;
//! - visible only while the game window is in the foreground, detected by an event hook
//!   (`SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`), with no polling;
//! - zero repaints while nothing changes (on-demand rendering);
//! - latency from the focus event to the first painted frame.
//!
//! Governing: ADR-0001 (egui overlay), ADR-0002 (only foreground-window queries, no process handle),
//! SPEC-0005 REQ "Janelas de overlay", REQ "Visível só com o jogo em foco", REQ "Metas de desempenho".
//!
//! Usage:
//!   overlay-window [--target-class POEWindowClass] [--exit-after-secs N]
//! Without the game, use any other window class, e.g. `--target-class Notepad`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "console")]

mod focus;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use eframe::egui;

/// State shared between the focus-hook thread and the UI thread.
#[derive(Default)]
pub struct Shared {
    /// Game window is in the foreground.
    pub game_focused: AtomicBool,
    /// Nanoseconds since `start` when the last focus change was observed (0 = none yet).
    pub last_event_ns: AtomicU64,
    /// Focus-change events received from the OS.
    pub events: AtomicU64,
}

const TITLE: &str = "VibeFinance overlay spike";

struct Args {
    target_class: String,
    exit_after: Option<Duration>,
    renderer: eframe::Renderer,
    harden: bool,
    passthrough: bool,
}

fn parse_args() -> Args {
    let mut args = Args {
        target_class: "POEWindowClass".into(),
        exit_after: None,
        renderer: eframe::Renderer::Wgpu,
        harden: true,
        // winit's passthrough hides the GL content (see focus::harden_overlay); off by default.
        passthrough: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--target-class" => {
                args.target_class = it.next().expect("--target-class needs a value")
            }
            "--exit-after-secs" => {
                let secs: u64 = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .expect("--exit-after-secs needs a number");
                args.exit_after = Some(Duration::from_secs(secs));
            }
            "--no-harden" => args.harden = false,
            "--winit-passthrough" => args.passthrough = true,
            "--renderer" => {
                args.renderer = match it.next().as_deref() {
                    Some("wgpu") => eframe::Renderer::Wgpu,
                    Some("glow") => eframe::Renderer::Glow,
                    other => panic!("--renderer must be wgpu|glow, got {other:?}"),
                }
            }
            other => panic!("unknown argument: {other}"),
        }
    }
    args
}

struct OverlayApp {
    shared: Arc<Shared>,
    start: Instant,
    exit_after: Option<Duration>,
    target_class: String,
    /// Frames painted so far.
    frames: u64,
    /// Event count already measured, so each event's latency is recorded once.
    measured_events: u64,
    latencies_us: Vec<u64>,
    reported: bool,
}

impl OverlayApp {
    fn report(&mut self) {
        if std::mem::replace(&mut self.reported, true) {
            return;
        }
        let mut l = self.latencies_us.clone();
        l.sort_unstable();
        let p = |q: f64| {
            l.get(((l.len() as f64 - 1.0) * q).round() as usize)
                .copied()
                .unwrap_or(0)
        };
        println!(
            "SUMMARY frames={} focus_events={} latency_us p50={} p95={} max={} samples={}",
            self.frames,
            self.shared.events.load(Ordering::Relaxed),
            p(0.5),
            p(0.95),
            l.last().copied().unwrap_or(0),
            l.len()
        );
    }
}

impl eframe::App for OverlayApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // fully transparent background
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frames += 1;
        let focused = self.shared.game_focused.load(Ordering::Acquire);

        // Latency: OS focus event -> this frame (the frame that reflects it).
        let events = self.shared.events.load(Ordering::Acquire);
        if events != self.measured_events {
            self.measured_events = events;
            let ev_ns = self.shared.last_event_ns.load(Ordering::Acquire);
            let now_ns = self.start.elapsed().as_nanos() as u64;
            let us = now_ns.saturating_sub(ev_ns) / 1000;
            self.latencies_us.push(us);
            println!(
                "event #{events}: game_focused={focused} -> frame #{} after {us} us",
                self.frames
            );
        }

        if focused {
            egui::Frame::NONE
                .fill(egui::Color32::from_rgba_unmultiplied(12, 10, 8, 225))
                .corner_radius(6)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.colored_label(
                        egui::Color32::from_rgb(230, 140, 60),
                        "VibeFinance overlay (spike)",
                    );
                    ui.label(format!(
                        "alvo: {}  ·  frames: {}",
                        self.target_class, self.frames
                    ));
                    if let Some(us) = self.latencies_us.last() {
                        ui.label(format!(
                            "última latência foco -> frame: {:.2} ms",
                            *us as f64 / 1000.0
                        ));
                    }
                    ui.small("clique passa para o jogo");
                });
        }
        // Nothing else requests repaints: the next frame happens only on a focus event
        // (the hook thread calls `request_repaint`) or on window events.

        if let Some(limit) = self.exit_after {
            if self.start.elapsed() >= limit {
                self.report();
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                // Only wake up for the deadline, not every frame.
                ui.ctx().request_repaint_after(limit - self.start.elapsed());
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.report();
    }
}

fn main() -> eframe::Result {
    let args = parse_args();
    let shared = Arc::new(Shared::default());
    let start = Instant::now();

    let viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([320.0, 110.0])
        .with_position([40.0, 40.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_mouse_passthrough(args.passthrough)
        .with_taskbar(false)
        .with_active(false)
        .with_resizable(false);

    println!("renderer={:?}", args.renderer);
    let options = eframe::NativeOptions {
        viewport,
        renderer: args.renderer,
        ..Default::default()
    };

    let target = args.target_class.clone();
    eframe::run_native(
        "VibeFinance overlay spike",
        options,
        Box::new(move |cc| {
            focus::spawn_hook(target, Arc::clone(&shared), start, cc.egui_ctx.clone());
            focus::spawn_selfcheck(TITLE, args.harden);
            Ok(Box::new(OverlayApp {
                shared,
                start,
                exit_after: args.exit_after,
                target_class: args.target_class,
                frames: 0,
                measured_events: 0,
                latencies_us: Vec::new(),
                reported: false,
            }))
        }),
    )
}
