//! Windows integration: game focus detection, focus-scoped hotkeys and overlay window styles.
//!
//! Governing: ADR-0002 (read-only queries on the foreground window, never the game process;
//! hotkeys only while the game is focused; one action per key), ADR-0001 (overlay window styles,
//! measured in `spikes/overlay-window`), SPEC-0005 REQ "Visível só com o jogo em foco", REQ "Atalhos".
#![allow(unsafe_code)] // Win32 FFI; every call is read-only or on our own window, see SAFETY notes.

use std::sync::OnceLock;

use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_NCRENDERING_POLICY, DwmSetWindowAttribute,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey,
    UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_SWITCHEND,
    FindWindowW, GWL_EXSTYLE, GetClassNameW, GetForegroundWindow, GetLayeredWindowAttributes,
    GetMessageW, GetWindowLongPtrW, HWND_TOPMOST, KillTimer, LAYERED_WINDOW_ATTRIBUTES_FLAGS,
    LWA_ALPHA, MSG, PostThreadMessageW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SetForegroundWindow, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos,
    TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_APP, WM_HOTKEY, WM_TIMER,
    WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};
use windows::core::HSTRING;

/// `DWMWA_COLOR_NONE`: no border colour.
const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

/// PoE (1 and 2) game window class.
pub const GAME_WINDOW_CLASS: &str = "POEWindowClass";

/// A key chord registered with the OS while the game is focused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub id: i32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    /// Windows virtual-key code (e.g. `0x27` = right arrow).
    pub vk: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinEvent {
    /// The game window gained (`true`) or lost (`false`) the foreground.
    GameFocus(bool),
    /// A registered hotkey was pressed (its `id`).
    Hotkey(i32),
}

struct Ctx {
    target_class: String,
    /// Registered set. Only the watcher thread registers and unregisters (OS requirement).
    hotkeys: std::sync::Mutex<Vec<Hotkey>>,
    /// New set waiting for the watcher thread (see [`update_hotkeys`]).
    pending_hotkeys: std::sync::Mutex<Option<Vec<Hotkey>>>,
    sink: Box<dyn Fn(WinEvent) + Send + Sync>,
    focused: std::sync::atomic::AtomicBool,
}

/// The `WinEvent` callback has no user pointer, so its context lives in a process-wide cell.
static CTX: OnceLock<Ctx> = OnceLock::new();
/// Thread ID of the watcher, to post it "hotkeys changed".
static WATCHER_THREAD: OnceLock<u32> = OnceLock::new();
/// Private thread message: re-read `pending_hotkeys`.
const WM_APP_HOTKEYS: u32 = WM_APP + 1;

/// Replaces the hotkeys (from the settings menu). Applied on the watcher thread; registered only
/// while the game is focused, like at start.
pub fn update_hotkeys(hotkeys: Vec<Hotkey>) {
    let (Some(ctx), Some(&tid)) = (CTX.get(), WATCHER_THREAD.get()) else {
        return;
    };
    if let Ok(mut p) = ctx.pending_hotkeys.lock() {
        *p = Some(hotkeys);
    }
    // SAFETY: posting a private message to our own thread.
    unsafe {
        let _ = PostThreadMessageW(tid, WM_APP_HOTKEYS, WPARAM(0), LPARAM(0));
    }
}

fn apply_pending_hotkeys(ctx: &Ctx) {
    use std::sync::atomic::Ordering;
    let Some(new) = ctx.pending_hotkeys.lock().ok().and_then(|mut p| p.take()) else {
        return;
    };
    let focused = ctx.focused.load(Ordering::Acquire);
    set_hotkeys(ctx, false);
    if let Ok(mut h) = ctx.hotkeys.lock() {
        *h = new;
    }
    set_hotkeys(ctx, focused);
}

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: valid buffer; GetClassNameW returns 0 for a null or stale HWND.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0)])
}

fn set_hotkeys(ctx: &Ctx, on: bool) {
    let Ok(list) = ctx.hotkeys.lock() else { return };
    for hk in list.iter() {
        // SAFETY: thread-level hotkeys (no window) owned by this message-loop thread.
        unsafe {
            if on {
                let mut mods = MOD_NOREPEAT;
                if hk.ctrl {
                    mods |= MOD_CONTROL;
                }
                if hk.shift {
                    mods |= MOD_SHIFT;
                }
                if hk.alt {
                    mods |= MOD_ALT;
                }
                let _ = RegisterHotKey(None, hk.id, HOT_KEY_MODIFIERS(mods.0), hk.vk);
            } else {
                let _ = UnregisterHotKey(None, hk.id);
            }
        }
    }
}

fn on_foreground_window(hwnd: HWND) {
    use std::sync::atomic::Ordering;
    let Some(ctx) = CTX.get() else { return };
    let focused = class_of(hwnd) == ctx.target_class;
    if ctx.focused.swap(focused, Ordering::AcqRel) != focused {
        // Hotkeys exist only while the game is focused (ADR-0002).
        set_hotkeys(ctx, focused);
        (ctx.sink)(WinEvent::GameFocus(focused));
    }
}

/// Decides from the window that is really in front, not from the event's window: after a quick
/// Alt+Tab back to the game, Windows may never send a foreground event for the game (it never
/// stopped being "the" foreground app), and the HUD stayed hidden (seen in game, 2026-12-03).
fn reevaluate() {
    // SAFETY: read-only query.
    on_foreground_window(unsafe { GetForegroundWindow() });
}

/// Delay of the second look after an event, once the task switcher has settled.
const SETTLE_MS: u32 = 300;

thread_local! {
    static SETTLE_TIMER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

unsafe extern "system" fn hook_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    reevaluate();
    // One-shot re-check on this thread's message loop (WM_TIMER); restarted by each event.
    SETTLE_TIMER.with(|t| {
        // SAFETY: thread timers without a window, owned by this message-loop thread.
        unsafe {
            if t.get() != 0 {
                let _ = KillTimer(None, t.get());
            }
            t.set(SetTimer(None, 0, SETTLE_MS, None));
        }
    });
}

/// Starts the focus watcher on its own thread: an OS event hook (no polling) plus the message loop
/// that also receives hotkeys. Call once per process.
///
/// # Panics
/// If called twice, or if the OS refuses the hook.
pub fn spawn_watcher(
    target_class: &str,
    hotkeys: Vec<Hotkey>,
    sink: impl Fn(WinEvent) + Send + Sync + 'static,
) {
    let ctx = Ctx {
        target_class: target_class.to_owned(),
        hotkeys: std::sync::Mutex::new(hotkeys),
        pending_hotkeys: std::sync::Mutex::new(None),
        sink: Box::new(sink),
        focused: std::sync::atomic::AtomicBool::new(false),
    };
    assert!(CTX.set(ctx).is_ok(), "win::spawn_watcher called twice");
    std::thread::Builder::new()
        .name("game-focus".into())
        .spawn(|| {
            // SAFETY: plain query of the current thread ID.
            let _ = WATCHER_THREAD.set(unsafe { GetCurrentThreadId() });
            reevaluate();
            // Foreground changes, plus end of Alt+Tab and minimize/restore (a quick Alt+Tab back
            // can skip the foreground event). All are rare system events: no polling.
            for (from, to) in [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_SYSTEM_SWITCHEND, EVENT_SYSTEM_MINIMIZEEND),
            ] {
                // SAFETY: out-of-context hook; the callback is a plain `extern "system"` fn.
                let hook = unsafe {
                    SetWinEventHook(
                        from,
                        to,
                        None,
                        Some(hook_proc),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                assert!(!hook.is_invalid(), "SetWinEventHook failed");
            }
            let mut msg = MSG::default();
            // SAFETY: standard message loop for this thread.
            unsafe {
                while GetMessageW(&raw mut msg, None, 0, 0).as_bool() {
                    if msg.message == WM_APP_HOTKEYS {
                        if let Some(ctx) = CTX.get() {
                            apply_pending_hotkeys(ctx);
                        }
                        continue;
                    }
                    if msg.message == WM_TIMER {
                        let _ = KillTimer(None, msg.wParam.0);
                        SETTLE_TIMER.with(|t| t.set(0));
                        reevaluate();
                        continue;
                    }
                    if msg.message == WM_HOTKEY
                        && let Some(ctx) = CTX.get()
                    {
                        (ctx.sink)(WinEvent::Hotkey(i32::try_from(msg.wParam.0).unwrap_or(-1)));
                    }
                    let _ = TranslateMessage(&raw const msg);
                    DispatchMessageW(&raw const msg);
                }
            }
        })
        .expect("spawn game-focus thread");
}

/// Our overlay window, found once by title. Keeps it click-through, top-most, out of the
/// taskbar and Alt+Tab, never activated, without the Windows 11 border and shadow.
///
/// winit rewrites the extended styles at unpredictable moments (after resizes, and around focus
/// changes, seen over the real game): call [`OverlayWindow::ensure`] on every frame; it is a
/// couple of cheap queries and only re-applies when something was undone.
/// winit's own `with_mouse_passthrough` is NOT used, because it sets `WS_EX_LAYERED` without
/// `SetLayeredWindowAttributes` and the GL content becomes invisible (ADR-0001 spike).
#[derive(Debug, Clone, Copy)]
pub struct OverlayWindow {
    hwnd: HWND,
    visible: bool,
    /// Menu mode: receives mouse and keyboard (no click-through, can be activated).
    interactive: bool,
}

/// Always set.
const BASE_EX: u32 = WS_EX_TOOLWINDOW.0 | WS_EX_LAYERED.0;
/// Set only in HUD mode (click-through, never activated).
const PASSIVE_EX: u32 = WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0;

impl OverlayWindow {
    pub fn find(window_title: &str) -> Option<Self> {
        // SAFETY: lookup of our own window by its exact title.
        let hwnd = unsafe { FindWindowW(None, &HSTRING::from(window_title)) }.ok()?;
        let mut w = Self {
            hwnd,
            visible: false,
            interactive: false,
        };
        w.apply();
        Some(w)
    }

    /// Re-applies the styles if winit undid them. Returns true when it had to.
    pub fn ensure(&mut self) -> bool {
        if self.styles_ok() {
            return false;
        }
        self.apply();
        true
    }

    /// Shows or hides the whole window (content, border and shadow) through layered alpha,
    /// without hiding it from the OS, so egui keeps painting normally.
    pub fn set_visible(&mut self, visible: bool) {
        if self.visible != visible {
            self.visible = visible;
            self.apply_alpha();
        }
    }

    /// Switches between HUD mode (click-through) and menu mode (clickable, takes the keyboard).
    pub fn set_interactive(&mut self, interactive: bool) {
        if self.interactive != interactive {
            self.interactive = interactive;
            self.apply();
            if interactive {
                // SAFETY: activating our own window; allowed because our process just received
                // the hotkey or tray click that opened the menu.
                unsafe {
                    let _ = SetForegroundWindow(self.hwnd);
                }
            }
        }
    }

    /// (bits that must be set, bits that must be clear)
    fn wanted_ex(&self) -> (u32, u32) {
        if self.interactive {
            (BASE_EX, PASSIVE_EX | WS_EX_APPWINDOW.0)
        } else {
            (BASE_EX | PASSIVE_EX, WS_EX_APPWINDOW.0)
        }
    }

    fn styles_ok(&self) -> bool {
        let (on, off) = self.wanted_ex();
        let mut key = COLORREF(0);
        let mut alpha = 0u8;
        let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        // SAFETY: read-only queries on our own window.
        unsafe {
            #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)] // style bits
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) as u32;
            let attrs = GetLayeredWindowAttributes(
                self.hwnd,
                Some(&raw mut key),
                Some(&raw mut alpha),
                Some(&raw mut flags),
            );
            ex & on == on
                && ex & off == 0
                && attrs.is_ok()
                && flags.0 & LWA_ALPHA.0 != 0
                && alpha == self.alpha()
        }
    }

    fn alpha(&self) -> u8 {
        if self.visible { 255 } else { 0 }
    }

    fn apply_alpha(&self) {
        // SAFETY: attribute change on our own layered window.
        unsafe {
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), self.alpha(), LWA_ALPHA);
        }
    }

    fn apply(&mut self) {
        // SAFETY: style changes on our own top-level window.
        unsafe {
            let ex = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE);
            let (on, off) = self.wanted_ex();
            #[allow(clippy::cast_possible_wrap)] // style bit masks fit in isize
            let new = (ex | on as isize) & !(off as isize);
            SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, new);
            self.apply_alpha();
            let none = DWMWA_COLOR_NONE;
            let _ =
                DwmSetWindowAttribute(self.hwnd, DWMWA_BORDER_COLOR, (&raw const none).cast(), 4);
            // No non-client rendering: removes the shadow/outline seen around the empty window.
            let policy = DWMNCRP_DISABLED;
            let _ = DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_NCRENDERING_POLICY,
                (&raw const policy).cast(),
                4,
            );
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}
