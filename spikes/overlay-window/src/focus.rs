//! Foreground-window detection through an OS event hook (no polling).
//!
//! Only read-only user32 queries on the foreground window (class name). The game process is never
//! opened. Governing: ADR-0002, SPEC-0005 REQ "Visível só com o jogo em foco".

use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use eframe::egui;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetClassNameW, GetForegroundWindow, GetMessageW,
    MSG, TranslateMessage, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::Shared;

struct HookCtx {
    target_class: String,
    shared: Arc<Shared>,
    start: Instant,
    egui_ctx: egui::Context,
}

/// The WinEvent callback has no user pointer, so its context lives in a process-wide cell.
static CTX: OnceLock<HookCtx> = OnceLock::new();

fn class_of(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    // SAFETY: valid buffer; GetClassNameW tolerates a null/stale HWND by returning 0.
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    String::from_utf16_lossy(&buf[..usize::try_from(n).unwrap_or(0)])
}

fn update(hwnd: HWND) {
    let Some(ctx) = CTX.get() else { return };
    let focused = class_of(hwnd) == ctx.target_class;
    let prev = ctx.shared.game_focused.swap(focused, Ordering::AcqRel);
    if prev != focused {
        let ns = ctx.start.elapsed().as_nanos() as u64;
        ctx.shared.last_event_ns.store(ns, Ordering::Release);
        ctx.shared.events.fetch_add(1, Ordering::AcqRel);
        ctx.egui_ctx.request_repaint();
    }
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    update(hwnd);
}

/// Makes the overlay a tool window that never takes focus: out of the taskbar and Alt+Tab
/// (`WS_EX_TOOLWINDOW`, no `WS_EX_APPWINDOW`) and never activated (`WS_EX_NOACTIVATE`).
/// winit's `with_taskbar(false)` alone leaves `WS_EX_APPWINDOW` set (measured in this spike).
///
/// Click-through is done here too, NOT with winit's `with_mouse_passthrough`: winit sets
/// `WS_EX_LAYERED` without `SetLayeredWindowAttributes`, and then DWM does not show the GL
/// content (only the window outline was visible over PoE2). A layered window with
/// `LWA_ALPHA = 255` keeps the per-pixel transparency and shows the content.
pub fn harden_overlay(hwnd: HWND) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::UI::WindowsAndMessaging::{
        GWL_EXSTYLE, GetWindowLongPtrW, HWND_TOPMOST, LWA_ALPHA, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
        WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };
    // SAFETY: style changes on our own top-level window.
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let add = WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
        let new = (ex | add as isize) & !(WS_EX_APPWINDOW.0 as isize);
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new);
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        // Windows 11 draws a 1px border around borderless windows; remove it.
        {
            use windows::Win32::Graphics::Dwm::{DWMWA_BORDER_COLOR, DwmSetWindowAttribute};
            const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;
            let none = DWMWA_COLOR_NONE;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                (&raw const none).cast(),
                size_of::<u32>() as u32,
            );
        }
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

/// Verifies the window really is top-most, click-through and hidden from the taskbar, by asking
/// Windows (not by trusting the builder flags). `WindowFromPoint` skips `WS_EX_TRANSPARENT`
/// layered windows, so a click-through overlay must NOT be the window found at its own center.
pub fn spawn_selfcheck(title: &'static str, harden: bool) {
    use windows::Win32::Foundation::{POINT, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowRect, WS_EX_APPWINDOW, WS_EX_LAYERED,
        WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WindowFromPoint,
    };
    use windows::core::HSTRING;

    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        // SAFETY: read-only query on our own window.
        let Ok(hwnd) = (unsafe { FindWindowW(None, &HSTRING::from(title)) }) else {
            println!("SELFCHECK window not found");
            return;
        };
        report_styles("before", hwnd);
        if harden {
            harden_overlay(hwnd);
        }
        std::thread::sleep(std::time::Duration::from_millis(300));
        report_styles("after_harden", hwnd);
        // Did winit overwrite the styles again later (e.g. on the next show/redraw)?
        std::thread::sleep(std::time::Duration::from_secs(8));
        report_styles("after_8s", hwnd);
    });

    fn report_styles(stage: &str, hwnd: HWND) {
        // SAFETY: read-only queries on our own window.
        unsafe {
            let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
            let has = |f: u32| ex & f != 0;
            let mut r = RECT::default();
            let _ = GetWindowRect(hwnd, &mut r);
            let center = POINT {
                x: (r.left + r.right) / 2,
                y: (r.top + r.bottom) / 2,
            };
            let under = WindowFromPoint(center);
            println!(
                "SELFCHECK {stage} topmost={} transparent={} layered={} toolwindow={} appwindow={} noactivate={} click_through={} rect=({},{},{},{})",
                has(WS_EX_TOPMOST.0),
                has(WS_EX_TRANSPARENT.0),
                has(WS_EX_LAYERED.0),
                has(WS_EX_TOOLWINDOW.0),
                has(WS_EX_APPWINDOW.0),
                has(WS_EX_NOACTIVATE.0),
                under != hwnd,
                r.left,
                r.top,
                r.right,
                r.bottom
            );
        }
    }
}

/// Starts the hook on its own thread (WinEvent hooks need a message loop on the installing thread).
pub fn spawn_hook(
    target_class: String,
    shared: Arc<Shared>,
    start: Instant,
    egui_ctx: egui::Context,
) {
    CTX.set(HookCtx {
        target_class,
        shared,
        start,
        egui_ctx,
    })
    .ok()
    .expect("hook already started");
    std::thread::Builder::new()
        .name("focus-hook".into())
        .spawn(|| {
            // Initial state: the game may already be focused when we start.
            // SAFETY: read-only query.
            update(unsafe { GetForegroundWindow() });
            // SAFETY: out-of-context hook; the callback is a plain `extern "system"` fn.
            let hook = unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    None,
                    Some(on_foreground),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                )
            };
            assert!(!hook.is_invalid(), "SetWinEventHook failed");
            let mut msg = MSG::default();
            // SAFETY: standard message loop for this thread.
            unsafe {
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        })
        .expect("spawn focus-hook thread");
}
