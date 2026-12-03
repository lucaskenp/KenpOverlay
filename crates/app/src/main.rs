//! KenpOverlay: overlay for Path of Exile 2 (campaign HUD and settings menu).
//!
//! Governing: ADR-0001 (egui + glow overlay), ADR-0002 (log + focus only; hotkeys only while the
//! game is focused), ADR-0008 (update check and signed self-update), ADR-0009 (Build Planner
//! files), SPEC-0001, SPEC-0002, SPEC-0005, SPEC-0006, SPEC-0007.
//!
//! Options (development):
//!   --client-log <path>      use this Client.txt instead of auto-detecting it
//!   --target-class <class>   window class treated as "the game" (e.g. Notepad, for tests)
//!   --always-visible         draw the HUD even when the game is not focused
//!   --exit-after-secs <n>    quit after n seconds
//!   --progress-file <path>   save guide progress here instead of %APPDATA%
//!   --settings-file <path>   save settings here instead of %APPDATA%
//!   --open-menu              start with the settings menu open
//!   --build-planner-dir <p>  use this `BuildPlanner` folder instead of the one in Documents
//!   --downloads-dir <path>   look for downloaded builds here instead of Downloads

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod builds;
mod hud;
mod menu;
mod progress;
mod session;
mod settings;
mod tray;
mod updates;

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use eframe::egui;
use vibe_core::guide::GuideSettings;
use vibe_data::{load_areas, load_guide, repo_root};
use vibe_platform::LogTailer;
use vibe_platform::win::{self, Hotkey, WinEvent};

use crate::builds::Builds;
use crate::menu::{MenuAction, MenuState};
use crate::progress::ProgressStore;
use crate::session::Session;
use crate::settings::Settings;
use crate::tray::{Tray, TrayAction};
use crate::updates::{UpdateMsg, UpdateState};

const TITLE: &str = "KenpOverlay";
const HOTKEY_NEXT: i32 = 1;
const HOTKEY_PREV: i32 = 2;
const HOTKEY_MENU: i32 = 3;
const LOG_POLL: Duration = Duration::from_millis(500);
const RECHECK_FOR: Duration = Duration::from_secs(1);
const RECHECK_EVERY: Duration = Duration::from_millis(100);
/// After an update, how long the new instance waits for the old one to exit.
const OLD_INSTANCE_WAIT: Duration = Duration::from_secs(10);
/// The startup update check waits this long, so it does not compete with the window setup
/// (loading the TLS stack during the first frames made the menu lose its size and position).
const UPDATE_CHECK_DELAY: Duration = Duration::from_secs(3);
/// Distance of the default HUD position from the top-right corner.
const DEFAULT_MARGIN: [f32; 2] = [24.0, 110.0];

enum Msg {
    Lines { lines: Vec<String>, initial: bool },
    Win(WinEvent),
    Tray(TrayAction),
    Update(UpdateMsg),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Click-through HUD, visible only with the game focused.
    Hud,
    /// Settings menu: the window takes mouse and keyboard.
    Menu,
    /// Drag the HUD to a new place.
    MoveHud,
}

#[derive(Debug)]
struct Args {
    client_log: Option<PathBuf>,
    target_class: String,
    always_visible: bool,
    exit_after: Option<Duration>,
    progress_file: Option<PathBuf>,
    settings_file: Option<PathBuf>,
    open_menu: bool,
    build_planner_dir: Option<PathBuf>,
    downloads_dir: Option<PathBuf>,
}

fn parse_args() -> Args {
    let mut a = Args {
        client_log: None,
        target_class: win::GAME_WINDOW_CLASS.into(),
        always_visible: false,
        exit_after: None,
        progress_file: None,
        settings_file: None,
        open_menu: false,
        build_planner_dir: None,
        downloads_dir: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--client-log" => a.client_log = it.next().map(PathBuf::from),
            "--target-class" => a.target_class = it.next().unwrap_or_default(),
            "--always-visible" => a.always_visible = true,
            "--progress-file" => a.progress_file = it.next().map(PathBuf::from),
            "--settings-file" => a.settings_file = it.next().map(PathBuf::from),
            "--open-menu" => a.open_menu = true,
            "--build-planner-dir" => a.build_planner_dir = it.next().map(PathBuf::from),
            "--downloads-dir" => a.downloads_dir = it.next().map(PathBuf::from),
            "--exit-after-secs" => {
                a.exit_after = it
                    .next()
                    .and_then(|s| s.parse().ok())
                    .map(Duration::from_secs);
            }
            other => eprintln!("ignoring unknown argument {other}"),
        }
    }
    a
}

/// `data/` and `guide/` next to the executable (release) or in the repository (development).
fn data_root() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
        .filter(|dir| dir.join("data/areas.json").is_file())
        .unwrap_or_else(repo_root)
}

fn spawn_log_reader(path: PathBuf, tx: Sender<Msg>, ctx: egui::Context) {
    std::thread::Builder::new()
        .name("client-log".into())
        .spawn(move || {
            let mut tailer = LogTailer::new(path);
            loop {
                // A missing file is retried: the game may be installed or started later.
                if let Ok(batch) = tailer.poll()
                    && !batch.lines.is_empty()
                {
                    if tx
                        .send(Msg::Lines {
                            lines: batch.lines,
                            initial: batch.initial,
                        })
                        .is_err()
                    {
                        return;
                    }
                    ctx.request_repaint();
                }
                std::thread::sleep(LOG_POLL);
            }
        })
        .expect("spawn client-log thread");
}

fn hotkey_list(s: &Settings) -> Vec<Hotkey> {
    [
        (HOTKEY_NEXT, &s.hotkeys.next),
        (HOTKEY_PREV, &s.hotkeys.prev),
        (HOTKEY_MENU, &s.hotkeys.menu),
    ]
    .into_iter()
    .filter_map(|(id, chord)| chord.to_hotkey(id))
    .collect()
}

fn guide_settings(s: &Settings) -> GuideSettings {
    GuideSettings {
        show_optionals: s.show_optionals,
        league_start: s.league_start,
    }
}

// Independent flags (focus, options, one-shot window placement), not a state machine.
#[allow(clippy::struct_excessive_bools)]
struct OverlayApp {
    session: Session,
    settings: Settings,
    settings_path: Option<PathBuf>,
    menu: MenuState,
    /// Kept alive so the icon stays in the tray.
    tray: Option<Tray>,
    updates: UpdateState,
    builds: Builds,
    /// The startup check is still to be made (see [`UPDATE_CHECK_DELAY`]).
    check_pending: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    start: Instant,
    mode: Mode,
    focused: bool,
    always_visible: bool,
    exit_after: Option<Duration>,
    frames: u64,
    /// The window position follows the settings (set on start and after "reset").
    position_pending: bool,
    /// Centre the window for the menu on the next frame.
    menu_pos_pending: bool,
    window: Option<win::OverlayWindow>,
    /// Keep re-checking the window styles until then (after focus changes and resizes, when
    /// winit tends to rewrite them).
    recheck_until: Option<Instant>,
    last_size: egui::Vec2,
}

impl OverlayApp {
    fn now_ms(&self) -> u64 {
        u64::try_from(self.start.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn recheck(&mut self) {
        self.recheck_until = Some(Instant::now() + RECHECK_FOR);
    }

    fn set_mode(&mut self, mode: Mode) {
        if self.mode != mode {
            // The menu opens centred at the top (it is wider than the HUD and would leave the
            // screen at the HUD's corner); the HUD goes back to its own place afterwards.
            self.menu_pos_pending = mode == Mode::Menu;
            self.position_pending = mode == Mode::Hud;
            self.mode = mode;
            self.menu.reset();
            if mode == Mode::Menu {
                self.builds.refresh();
            }
            self.recheck();
        }
    }

    fn apply_settings(&mut self) {
        self.session
            .set_guide_settings(guide_settings(&self.settings));
        win::update_hotkeys(hotkey_list(&self.settings));
        self.settings.save(self.settings_path.as_deref());
    }

    fn drain(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.rx.try_recv() {
            let now = self.now_ms();
            match msg {
                Msg::Lines { lines, initial } => self.session.on_lines(&lines, initial, now),
                Msg::Win(WinEvent::GameFocus(f)) => {
                    self.focused = f;
                    self.recheck();
                }
                Msg::Win(WinEvent::Hotkey(HOTKEY_NEXT)) => self.session.next(now),
                Msg::Win(WinEvent::Hotkey(HOTKEY_PREV)) => self.session.prev(now),
                Msg::Win(WinEvent::Hotkey(HOTKEY_MENU)) => {
                    let next = if self.mode == Mode::Hud {
                        Mode::Menu
                    } else {
                        Mode::Hud
                    };
                    self.set_mode(next);
                }
                Msg::Win(WinEvent::Hotkey(_)) => {}
                Msg::Tray(TrayAction::OpenMenu) => self.set_mode(Mode::Menu),
                Msg::Tray(TrayAction::Quit) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Msg::Update(m) => self.on_update(m, ctx),
            }
        }
    }

    fn update_sender(&self, ctx: &egui::Context) -> impl Fn(UpdateMsg) + Send + 'static {
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        move |m| {
            let _ = tx.send(Msg::Update(m));
            ctx.request_repaint();
        }
    }

    fn check_updates(&mut self, ctx: &egui::Context) {
        self.updates = UpdateState::Checking;
        updates::spawn_check(self.update_sender(ctx));
    }

    fn install_update(&mut self, ctx: &egui::Context) {
        let UpdateState::Available(release) = &self.updates else {
            return;
        };
        let release = release.clone();
        match std::env::current_exe() {
            Ok(exe) => {
                self.updates = UpdateState::Working(vibe_net::Stage::Downloading);
                updates::spawn_install(release, exe, self.update_sender(ctx));
            }
            Err(e) => self.updates = UpdateState::Failed(e.to_string()),
        }
    }

    fn on_update(&mut self, msg: UpdateMsg, ctx: &egui::Context) {
        self.updates.on_msg(msg);
        if let (Some(v), Some(tray)) = (self.updates.available(), &mut self.tray) {
            tray.show_update(&v.to_string());
        }
        if self.updates == UpdateState::Installed {
            // Same arguments; the new instance waits for this one to exit (see `main`).
            let restarted = std::env::current_exe().and_then(|exe| {
                std::process::Command::new(exe)
                    .args(std::env::args().skip(1))
                    .spawn()
            });
            match restarted {
                Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                Err(_) => {
                    self.updates = UpdateState::Failed(
                        "Atualizado, mas não reiniciou: abra o KenpOverlay de novo.".into(),
                    );
                }
            }
        }
    }

    fn place_window(&mut self, ctx: &egui::Context) {
        if self.menu_pos_pending
            && let Some(m) = ctx.input(|i| i.viewport().monitor_size)
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(
                ((m.x - menu::WIDTH) / 2.0).max(0.0),
                DEFAULT_MARGIN[1],
            )));
            self.menu_pos_pending = false;
        }
        if !self.position_pending || self.mode == Mode::Menu {
            return;
        }
        let pos = match self.settings.hud_pos {
            Some([x, y]) => Some(egui::pos2(x, y)),
            None => ctx
                .input(|i| i.viewport().monitor_size)
                .map(|m| egui::pos2(m.x - hud::WIDTH - DEFAULT_MARGIN[0], DEFAULT_MARGIN[1])),
        };
        if let Some(pos) = pos {
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
            self.position_pending = false;
        }
    }

    fn resize_to(&mut self, ctx: &egui::Context, size: egui::Vec2) {
        if (size - self.last_size).length() > 1.0 {
            self.last_size = size;
            ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
            self.recheck();
        }
    }

    fn footer(&self) -> String {
        let h = &self.settings.hotkeys;
        format!(
            "Passo: {} · Menu: {}",
            h.prev.pair_label(&h.next),
            h.menu.label()
        )
    }

    fn draw_menu(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let (action, height) = self
            .menu
            .draw(ui, &mut self.settings, &self.updates, &self.builds);
        self.resize_to(ctx, egui::vec2(menu::WIDTH, height + 2.0));
        match action {
            MenuAction::None => {}
            MenuAction::Close => self.set_mode(Mode::Hud),
            MenuAction::Changed => self.apply_settings(),
            MenuAction::MoveHud => self.set_mode(Mode::MoveHud),
            MenuAction::ResetHudPosition => {
                self.settings.hud_pos = None;
                self.position_pending = true;
                self.apply_settings();
            }
            MenuAction::CheckUpdates => self.check_updates(ctx),
            MenuAction::InstallUpdate => self.install_update(ctx),
            MenuAction::RescanBuilds => {
                self.builds.message = None;
                self.builds.refresh();
            }
            MenuAction::InstallBuild(i) => self.builds.install(i),
            MenuAction::RemoveBuild(i) => self.builds.remove(i),
            MenuAction::OpenGuide(i) => self.builds.open_guide(i),
            MenuAction::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    fn draw_move(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut view = self.session.view();
        if view.current.is_none() {
            view.current = Some(session::StepView {
                title: "Posição do HUD".into(),
                tasks: vec![session::TaskView {
                    text: "O guia aparece aqui.".into(),
                    reward: None,
                    optional: false,
                }],
                important: false,
            });
        }
        // Registered before the buttons so they stay on top and keep their clicks.
        let drag = ui.interact(
            ui.max_rect(),
            ui.scope_id().with("hud-drag"),
            egui::Sense::drag(),
        );
        if drag.drag_started() {
            ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        let mut save = false;
        let mut cancel = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let height = hud::draw_with_banner(ui, &view, "Arraste para posicionar", |ui| {
            ui.horizontal(|ui| {
                save = ui.button("Salvar posição").clicked();
                cancel |= ui.button("Cancelar").clicked();
            });
        });
        self.resize_to(ctx, egui::vec2(hud::WIDTH, height + 2.0));
        if save {
            if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
                self.settings.hud_pos = Some([r.min.x, r.min.y]);
                self.apply_settings();
            }
            self.set_mode(Mode::Hud);
        } else if cancel {
            self.position_pending = true;
            self.set_mode(Mode::Hud);
        }
    }
}

impl eframe::App for OverlayApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.frames += 1;
        let ctx = ui.ctx().clone();
        self.drain(&ctx);
        if self.check_pending {
            let waited = self.start.elapsed();
            if waited >= UPDATE_CHECK_DELAY {
                self.check_pending = false;
                self.check_updates(&ctx);
            } else {
                ctx.request_repaint_after(UPDATE_CHECK_DELAY.saturating_sub(waited));
            }
        }
        self.place_window(&ctx);
        if self.window.is_none() && self.frames >= 2 {
            self.window = win::OverlayWindow::find(TITLE);
            self.recheck();
        }

        let visible = match self.mode {
            Mode::Menu => {
                self.draw_menu(ui, &ctx);
                true
            }
            Mode::MoveHud => {
                self.draw_move(ui, &ctx);
                true
            }
            Mode::Hud => {
                let view = self.session.view();
                let xp_only = self.settings.show_xp && view.xp.is_some();
                let show = (self.focused || self.always_visible) && (view.in_campaign || xp_only);
                if show {
                    let footer = self.settings.show_hotkey_hint.then(|| self.footer());
                    let height = hud::draw(ui, &view, footer.as_deref(), self.settings.show_xp);
                    self.resize_to(&ctx, egui::vec2(hud::WIDTH, height + 2.0));
                }
                show
            }
        };
        // Hidden = fully transparent window (content, border and shadow), not just an empty UI.
        let interactive = self.mode != Mode::Hud;
        if let Some(w) = &mut self.window {
            w.set_visible(visible);
            w.set_interactive(interactive);
            w.ensure();
        }
        match self.recheck_until {
            Some(until) if Instant::now() < until => ctx.request_repaint_after(RECHECK_EVERY),
            Some(_) => self.recheck_until = None,
            None if self.window.is_none() => ctx.request_repaint_after(RECHECK_EVERY),
            None => {}
        }

        if let Some(limit) = self.exit_after {
            let elapsed = self.start.elapsed();
            if elapsed >= limit {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                ctx.request_repaint_after(limit.saturating_sub(elapsed));
            }
        }
    }
}

fn main() -> eframe::Result {
    let args = parse_args();
    if let Ok(exe) = std::env::current_exe() {
        vibe_net::update::cleanup_old(&exe, OLD_INSTANCE_WAIT);
    }
    progress::migrate_legacy_dir();
    let settings_path = args.settings_file.clone().or_else(Settings::default_path);
    let settings = Settings::load(settings_path.as_deref());
    let session = load_session(&args, &settings);
    let log_path = args
        .client_log
        .clone()
        .or_else(vibe_platform::find_client_log);
    run(args, settings, settings_path, session, log_path)
}

/// Areas, guide and saved progress. A broken install stops here with the list of problems.
fn load_session(args: &Args, settings: &Settings) -> Session {
    let root = data_root();
    let areas = match load_areas(&root.join("data/areas.json")) {
        Ok(a) => a,
        Err(e) => panic!("{e}"),
    };
    let steps = match load_guide(&root.join("guide"), &areas) {
        Ok(s) => s,
        Err(problems) => {
            let list: Vec<String> = problems.iter().map(ToString::to_string).collect();
            panic!("guide has problems:\n{}", list.join("\n"));
        }
    };
    Session::new(
        steps,
        areas,
        ProgressStore::open(
            args.progress_file
                .clone()
                .or_else(ProgressStore::default_path),
        ),
        guide_settings(settings),
    )
}

fn run(
    args: Args,
    settings: Settings,
    settings_path: Option<PathBuf>,
    session: Session,
    log_path: Option<PathBuf>,
) -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title(TITLE)
        .with_inner_size([hud::WIDTH, 200.0])
        .with_position([40.0, 110.0])
        .with_decorations(false)
        .with_transparent(true)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(false)
        .with_resizable(false);
    let options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };

    eframe::run_native(
        TITLE,
        options,
        Box::new(move |cc| {
            let (tx, rx) = channel();
            if let Some(path) = log_path {
                spawn_log_reader(path, tx.clone(), cc.egui_ctx.clone());
            }
            let tray = {
                let (tx, ctx) = (tx.clone(), cc.egui_ctx.clone());
                Tray::new(move |action| {
                    let _ = tx.send(Msg::Tray(action));
                    ctx.request_repaint();
                })
            };
            {
                let (tx, ctx) = (tx.clone(), cc.egui_ctx.clone());
                win::spawn_watcher(&args.target_class, hotkey_list(&settings), move |ev| {
                    let _ = tx.send(Msg::Win(ev));
                    ctx.request_repaint();
                });
            }
            let check_pending = settings.check_updates;
            let mut builds =
                Builds::new(args.build_planner_dir.clone(), args.downloads_dir.clone());
            if args.open_menu {
                builds.refresh();
            }
            Ok(Box::new(OverlayApp {
                session,
                settings,
                settings_path,
                menu: MenuState::default(),
                tray,
                updates: UpdateState::Idle,
                builds,
                check_pending,
                tx,
                rx,
                start: Instant::now(),
                mode: if args.open_menu {
                    Mode::Menu
                } else {
                    Mode::Hud
                },
                focused: false,
                always_visible: args.always_visible,
                exit_after: args.exit_after,
                frames: 0,
                position_pending: true,
                menu_pos_pending: args.open_menu,
                window: None,
                recheck_until: None,
                last_size: egui::Vec2::ZERO,
            }))
        }),
    )
}
