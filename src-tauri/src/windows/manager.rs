use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewWindow,
    WindowEvent,
};

use crate::state::{AppStateSnapshot, ManagedAppState};
use crate::storage::models::{DockSide, EffectiveTheme, ThemeMode, VisibilityPolicy};
use crate::windows::{visibility, win32};

const HANDLE_LOGICAL_WIDTH: f64 = 34.0;
const HANDLE_LOGICAL_HEIGHT: f64 = 96.0;
const DRAWER_FOCUS_GRACE_MS: u128 = 340;
const SLIDE_OPEN_MS: u64 = 180;
const SLIDE_CLOSE_MS: u64 = 150;
const SLIDE_STEP_MS: u64 = 8;

static DRAWER_ANIM_GEN: AtomicU64 = AtomicU64::new(0);

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn emit_state(app: &AppHandle) {
    let snapshot = get_snapshot(app);
    let _ = app.emit("app:state-changed", snapshot);
}

pub fn get_snapshot(app: &AppHandle) -> AppStateSnapshot {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.snapshot()
}

pub fn init_windows(app: &AppHandle) {
    let (is_dark, policy, excluded, has_recovery_issues) = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let suppressed = visibility::compute_should_suppress(
            guard.settings.visibility_policy,
            &guard.settings.excluded_processes,
        );
        guard.handle_suppressed = suppressed;
        (
            guard.effective_theme() == EffectiveTheme::Dark,
            guard.settings.visibility_policy,
            guard.settings.excluded_processes.clone(),
            guard.recovery.has_issues,
        )
    };
    let _ = (policy, excluded);

    if let Some(handle_win) = app.get_webview_window("handle") {
        win32::apply_tool_window_style(&handle_win);
        position_handle_window(app, &handle_win);
        let suppressed = {
            let state = app.state::<ManagedAppState>();
            let guard = state.0.lock().expect("app state lock poisoned");
            guard.handle_suppressed
        };
        if suppressed {
            let _ = handle_win.hide();
        } else {
            let _ = handle_win.show();
        }

        let app_handle = app.clone();
        handle_win.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(w) = app_handle.get_webview_window("handle") {
                    let _ = w.hide();
                }
            }
        });
    }

    if let Some(drawer_win) = app.get_webview_window("drawer") {
        win32::apply_tool_window_style(&drawer_win);
        // 侧栏本体全高平贴无圆角：rounded_corners = false
        win32::apply_dwm_appearance(&drawer_win, is_dark, true, false);
        let (_, target_x, y, w, h) = compute_drawer_geometry(app, &drawer_win);
        let _ = drawer_win.set_size(Size::Physical(PhysicalSize::new(w as u32, h as u32)));
        let _ = drawer_win.set_position(Position::Physical(PhysicalPosition::new(target_x, y)));

        let app_handle = app.clone();
        drawer_win.on_window_event(move |event| match event {
            WindowEvent::Focused(false) => {
                let should_close = {
                    let state = app_handle.state::<ManagedAppState>();
                    let guard = state.0.lock().expect("app state lock poisoned");
                    guard.drawer_open
                        && !guard.drawer_pinned
                        && now_ms().saturating_sub(guard.last_drawer_open_ms) > DRAWER_FOCUS_GRACE_MS
                };
                if should_close {
                    close_drawer(&app_handle);
                }
            }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                close_drawer(&app_handle);
            }
            _ => {}
        });
    }

    if let Some(settings_win) = app.get_webview_window("settings") {
        win32::apply_dwm_appearance(&settings_win, is_dark, true, true);
        let app_handle = app.clone();
        settings_win.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(w) = app_handle.get_webview_window("settings") {
                    let _ = w.hide();
                }
            }
        });

        if has_recovery_issues {
            open_settings(app);
        }
    }
}

pub fn position_handle_window(app: &AppHandle, handle_win: &WebviewWindow) {
    let (dock_side, y_ratio) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (guard.settings.dock_side, guard.settings.handle_y_ratio)
    };

    let work = win32::get_primary_work_area(Some(handle_win));
    let w = (HANDLE_LOGICAL_WIDTH * work.scale).round() as i32;
    let h = (HANDLE_LOGICAL_HEIGHT * work.scale).round() as i32;
    let pad_y = (16.0 * work.scale).round() as i32;

    let min_y = work.top + pad_y;
    let max_y = (work.bottom - h - pad_y).max(min_y);
    let y = (min_y as f64 + (max_y - min_y) as f64 * y_ratio.clamp(0.0, 1.0)).round() as i32;
    let x = match dock_side {
        DockSide::Right => work.right - w,
        DockSide::Left => work.left,
    };

    let _ = handle_win.set_size(Size::Physical(PhysicalSize::new(w as u32, h as u32)));
    let _ = handle_win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
}

/// 返回 (offscreen_x, target_x, y, width, height)
fn compute_drawer_geometry(app: &AppHandle, drawer_win: &WebviewWindow) -> (i32, i32, i32, i32, i32) {
    let (dock_side, drawer_width) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (guard.settings.dock_side, guard.settings.drawer_width)
    };

    let work = win32::get_primary_work_area(Some(drawer_win));
    let w = ((drawer_width as f64) * work.scale).round() as i32;
    let h = work.height().max(400);
    let y = work.top;

    match dock_side {
        DockSide::Right => (work.right, work.right - w, y, w, h),
        DockSide::Left => (work.left - w, work.left, y, w, h),
    }
}

pub fn position_drawer_window(app: &AppHandle, drawer_win: &WebviewWindow) {
    let (_, target_x, y, w, h) = compute_drawer_geometry(app, drawer_win);
    let _ = drawer_win.set_size(Size::Physical(PhysicalSize::new(w as u32, h as u32)));
    let _ = drawer_win.set_position(Position::Physical(PhysicalPosition::new(target_x, y)));
}

pub fn open_drawer(app: &AppHandle) {
    let gen = DRAWER_ANIM_GEN.fetch_add(1, Ordering::SeqCst) + 1;

    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.drawer_open = true;
        guard.last_drawer_open_ms = now_ms();
    }

    if let Some(handle_win) = app.get_webview_window("handle") {
        let _ = handle_win.hide();
    }

    if let Some(drawer_win) = app.get_webview_window("drawer") {
        let (offscreen_x, target_x, y, w, h) = compute_drawer_geometry(app, &drawer_win);
        let _ = drawer_win.set_size(Size::Physical(PhysicalSize::new(w as u32, h as u32)));
        let _ = drawer_win.set_position(Position::Physical(PhysicalPosition::new(offscreen_x, y)));
        let _ = drawer_win.show();
        let _ = drawer_win.set_focus();

        thread::spawn(move || {
            let steps = (SLIDE_OPEN_MS / SLIDE_STEP_MS).max(1);
            for step in 1..=steps {
                if DRAWER_ANIM_GEN.load(Ordering::SeqCst) != gen {
                    return;
                }
                let t = step as f64 / steps as f64;
                // Cubic ease-out
                let eased = 1.0 - (1.0 - t).powi(3);
                let cur_x = (offscreen_x as f64 + (target_x - offscreen_x) as f64 * eased).round() as i32;
                win32::set_window_pos_xy(&drawer_win, cur_x, y);
                thread::sleep(Duration::from_millis(SLIDE_STEP_MS));
            }
            if DRAWER_ANIM_GEN.load(Ordering::SeqCst) == gen {
                win32::set_window_pos_xy(&drawer_win, target_x, y);
            }
        });
    }

    emit_state(app);
}

pub fn close_drawer(app: &AppHandle) {
    let should_run = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if !guard.drawer_open {
            false
        } else {
            guard.drawer_open = false;
            true
        }
    };
    if !should_run {
        return;
    }

    let gen = DRAWER_ANIM_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    emit_state(app);

    let Some(drawer_win) = app.get_webview_window("drawer") else {
        return;
    };
    let (offscreen_x, target_x, y, _, _) = compute_drawer_geometry(app, &drawer_win);
    let app_handle = app.clone();

    thread::spawn(move || {
        let steps = (SLIDE_CLOSE_MS / SLIDE_STEP_MS).max(1);
        for step in 1..=steps {
            if DRAWER_ANIM_GEN.load(Ordering::SeqCst) != gen {
                return;
            }
            let t = step as f64 / steps as f64;
            let eased = t * t * (3.0 - 2.0 * t);
            let cur_x = (target_x as f64 + (offscreen_x - target_x) as f64 * eased).round() as i32;
            win32::set_window_pos_xy(&drawer_win, cur_x, y);
            thread::sleep(Duration::from_millis(SLIDE_STEP_MS));
        }
        if DRAWER_ANIM_GEN.load(Ordering::SeqCst) != gen {
            return;
        }
        let _ = drawer_win.hide();

        let (policy, excluded) = {
            let state = app_handle.state::<ManagedAppState>();
            let mut guard = state.0.lock().expect("app state lock poisoned");
            let sup = visibility::compute_should_suppress(
                guard.settings.visibility_policy,
                &guard.settings.excluded_processes,
            );
            guard.handle_suppressed = sup;
            (guard.settings.visibility_policy, guard.settings.excluded_processes.clone())
        };
        let _ = excluded;

        let suppressed = {
            let state = app_handle.state::<ManagedAppState>();
            let guard = state.0.lock().expect("app state lock poisoned");
            guard.handle_suppressed
        };

        if policy != VisibilityPolicy::Hidden && !suppressed {
            if let Some(handle_win) = app_handle.get_webview_window("handle") {
                position_handle_window(&app_handle, &handle_win);
                let _ = handle_win.show();
            }
        }
        emit_state(&app_handle);
    });
}

pub fn toggle_drawer(app: &AppHandle) {
    let is_open = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.drawer_open
    };
    if is_open {
        close_drawer(app);
    } else {
        open_drawer(app);
    }
}

pub fn set_drawer_pinned(app: &AppHandle, pinned: bool) {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.drawer_pinned = pinned;
    }
    emit_state(app);
}

pub fn set_dock_side(app: &AppHandle, side: DockSide) {
    let drawer_open = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.dock_side = side;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
        guard.drawer_open
    };
    if let Some(handle_win) = app.get_webview_window("handle") {
        position_handle_window(app, &handle_win);
    }
    if let Some(drawer_win) = app.get_webview_window("drawer") {
        if drawer_open {
            position_drawer_window(app, &drawer_win);
        }
    }
    emit_state(app);
}

pub fn set_drawer_width(app: &AppHandle, width: u32) {
    let clamped = width.clamp(300, 440);
    let drawer_open = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.drawer_width = clamped;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
        guard.drawer_open
    };
    if let Some(drawer_win) = app.get_webview_window("drawer") {
        if drawer_open {
            position_drawer_window(app, &drawer_win);
        }
    }
    emit_state(app);
}

pub fn set_hover_to_open(app: &AppHandle, enabled: bool) {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.hover_to_open = enabled;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
    }
    emit_state(app);
}

pub fn set_visibility_policy(app: &AppHandle, policy: VisibilityPolicy) {
    let (drawer_open, suppressed) = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.visibility_policy = policy;
        let sup = visibility::compute_should_suppress(policy, &guard.settings.excluded_processes);
        guard.handle_suppressed = sup;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
        (guard.drawer_open, sup)
    };

    if !drawer_open {
        if let Some(handle_win) = app.get_webview_window("handle") {
            if suppressed {
                let _ = handle_win.hide();
            } else {
                position_handle_window(app, &handle_win);
                let _ = handle_win.show();
            }
        }
    }
    emit_state(app);
}

pub fn set_excluded_processes(app: &AppHandle, processes: Vec<String>) {
    let (drawer_open, suppressed) = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.excluded_processes = processes;
        let sup = visibility::compute_should_suppress(
            guard.settings.visibility_policy,
            &guard.settings.excluded_processes,
        );
        guard.handle_suppressed = sup;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
        (guard.drawer_open, sup)
    };

    if !drawer_open {
        if let Some(handle_win) = app.get_webview_window("handle") {
            if suppressed {
                let _ = handle_win.hide();
            } else {
                position_handle_window(app, &handle_win);
                let _ = handle_win.show();
            }
        }
    }
    emit_state(app);
}

pub fn set_theme_mode(app: &AppHandle, mode: ThemeMode) {
    let is_dark = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.theme_mode = mode;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
        guard.effective_theme() == EffectiveTheme::Dark
    };
    sync_dwm_theme(app, is_dark);
    emit_state(app);
}

pub fn report_system_theme(app: &AppHandle, system_dark: bool) {
    let (changed, is_dark) = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if guard.system_dark == system_dark {
            return;
        }
        guard.system_dark = system_dark;
        (
            guard.settings.theme_mode == ThemeMode::System,
            guard.effective_theme() == EffectiveTheme::Dark,
        )
    };
    if changed {
        sync_dwm_theme(app, is_dark);
        emit_state(app);
    }
}

pub fn sync_dwm_theme(app: &AppHandle, is_dark: bool) {
    if let Some(drawer_win) = app.get_webview_window("drawer") {
        win32::apply_dwm_appearance(&drawer_win, is_dark, true, false);
    }
    if let Some(settings_win) = app.get_webview_window("settings") {
        win32::apply_dwm_appearance(&settings_win, is_dark, true, true);
    }
}

pub fn drag_handle_to(app: &AppHandle, screen_x: f64, screen_y: f64) {
    let Some(handle_win) = app.get_webview_window("handle") else {
        return;
    };
    let work = win32::get_primary_work_area(Some(&handle_win));
    let h = (HANDLE_LOGICAL_HEIGHT * work.scale).round() as i32;
    let pad_y = (16.0 * work.scale).round() as i32;
    let min_y = work.top + pad_y;
    let max_y = (work.bottom - h - pad_y).max(min_y);
    let span = (max_y - min_y).max(1) as f64;

    let phys_x = (screen_x * work.scale).round() as i32;
    let phys_y = (screen_y * work.scale).round() as i32;
    let ratio = ((phys_y - h / 2 - min_y) as f64 / span).clamp(0.0, 1.0);

    let mid_x = work.left + work.width() / 2;
    let hysteresis = (100.0 * work.scale).round() as i32;

    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.handle_y_ratio = ratio;
        if guard.settings.dock_side == DockSide::Right && phys_x < mid_x - hysteresis {
            guard.settings.dock_side = DockSide::Left;
        } else if guard.settings.dock_side == DockSide::Left && phys_x > mid_x + hysteresis {
            guard.settings.dock_side = DockSide::Right;
        }
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
    }

    position_handle_window(app, &handle_win);
    emit_state(app);
}

pub fn open_settings(app: &AppHandle) {
    if let Some(settings_win) = app.get_webview_window("settings") {
        let _ = settings_win.unminimize();
        let _ = settings_win.center();
        let _ = settings_win.show();
        let _ = settings_win.set_focus();
    }
}

pub fn apply_restored_state(app: &AppHandle) {
    let (is_dark, dock_open, suppressed) = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let sup = visibility::compute_should_suppress(
            guard.settings.visibility_policy,
            &guard.settings.excluded_processes,
        );
        guard.handle_suppressed = sup;
        (
            guard.effective_theme() == EffectiveTheme::Dark,
            guard.drawer_open,
            sup,
        )
    };
    sync_dwm_theme(app, is_dark);
    if let Some(handle_win) = app.get_webview_window("handle") {
        position_handle_window(app, &handle_win);
        if !dock_open && !suppressed {
            let _ = handle_win.show();
        } else if suppressed {
            let _ = handle_win.hide();
        }
    }
    if let Some(drawer_win) = app.get_webview_window("drawer") {
        if dock_open {
            position_drawer_window(app, &drawer_win);
        }
    }
    emit_state(app);
}
