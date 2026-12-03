use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewWindow,
    WindowEvent,
};

use crate::state::{
    AppStateSnapshot, DockSide, EffectiveTheme, ManagedAppState, ThemeMode, VisibilityPolicy,
};
use crate::windows::win32;

const HANDLE_LOGICAL_WIDTH: f64 = 34.0;
const HANDLE_LOGICAL_HEIGHT: f64 = 96.0;
const DRAWER_MARGIN_LOGICAL: f64 = 8.0;
const DRAWER_FOCUS_GRACE_MS: u128 = 240;

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn emit_state(app: &AppHandle) {
    let snapshot = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.snapshot()
    };
    let _ = app.emit("app:state-changed", snapshot);
}

pub fn get_snapshot(app: &AppHandle) -> AppStateSnapshot {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.snapshot()
}

pub fn init_windows(app: &AppHandle) {
    let is_dark = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.effective_theme() == EffectiveTheme::Dark
    };

    if let Some(handle_win) = app.get_webview_window("handle") {
        win32::apply_tool_window_style(&handle_win);
        position_handle_window(app, &handle_win);
        let app_handle = app.clone();
        handle_win.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = app_handle.get_webview_window("handle").map(|w| w.hide());
            }
        });
    }

    if let Some(drawer_win) = app.get_webview_window("drawer") {
        win32::apply_tool_window_style(&drawer_win);
        win32::apply_dwm_appearance(&drawer_win, is_dark, true);
        position_drawer_window(app, &drawer_win);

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
        win32::apply_dwm_appearance(&settings_win, is_dark, true);
        let app_handle = app.clone();
        settings_win.on_window_event(move |event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(w) = app_handle.get_webview_window("settings") {
                    let _ = w.hide();
                }
            }
        });
    }
}

pub fn position_handle_window(app: &AppHandle, handle_win: &WebviewWindow) {
    let (dock_side, y_ratio) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (guard.dock_side, guard.handle_y_ratio)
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

pub fn position_drawer_window(app: &AppHandle, drawer_win: &WebviewWindow) {
    let (dock_side, drawer_width) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (guard.dock_side, guard.drawer_width)
    };

    let work = win32::get_primary_work_area(Some(drawer_win));
    let margin = (DRAWER_MARGIN_LOGICAL * work.scale).round() as i32;
    let w = ((drawer_width as f64) * work.scale).round() as i32;
    let h = (work.height() - margin * 2).max(400);
    let y = work.top + margin;
    let x = match dock_side {
        DockSide::Right => work.right - w - margin,
        DockSide::Left => work.left + margin,
    };

    let _ = drawer_win.set_size(Size::Physical(PhysicalSize::new(w as u32, h as u32)));
    let _ = drawer_win.set_position(Position::Physical(PhysicalPosition::new(x, y)));
}

pub fn open_drawer(app: &AppHandle) {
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
        position_drawer_window(app, &drawer_win);
        let _ = drawer_win.show();
        let _ = drawer_win.set_focus();
    }

    emit_state(app);
}

pub fn close_drawer(app: &AppHandle) {
    let policy = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        if !guard.drawer_open {
            return;
        }
        guard.drawer_open = false;
        guard.visibility_policy
    };

    if let Some(drawer_win) = app.get_webview_window("drawer") {
        let _ = drawer_win.hide();
    }

    if policy != VisibilityPolicy::Hidden {
        if let Some(handle_win) = app.get_webview_window("handle") {
            position_handle_window(app, &handle_win);
            let _ = handle_win.show();
        }
    }

    emit_state(app);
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
        guard.dock_side = side;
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
        guard.drawer_width = clamped;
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
        guard.hover_to_open = enabled;
    }
    emit_state(app);
}

pub fn set_visibility_policy(app: &AppHandle, policy: VisibilityPolicy) {
    let drawer_open = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.visibility_policy = policy;
        guard.drawer_open
    };
    if !drawer_open {
        if let Some(handle_win) = app.get_webview_window("handle") {
            if policy == VisibilityPolicy::Hidden {
                let _ = handle_win.hide();
            } else {
                position_handle_window(app, &handle_win);
                let _ = handle_win.show();
            }
        }
    }
    emit_state(app);
}

pub fn set_launch_on_startup(app: &AppHandle, enabled: bool) {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.launch_on_startup = enabled;
    }
    emit_state(app);
}

pub fn set_theme_mode(app: &AppHandle, mode: ThemeMode) {
    let is_dark = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.theme_mode = mode;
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
            guard.theme_mode == ThemeMode::System,
            guard.effective_theme() == EffectiveTheme::Dark,
        )
    };
    if changed {
        sync_dwm_theme(app, is_dark);
        emit_state(app);
    }
}

fn sync_dwm_theme(app: &AppHandle, is_dark: bool) {
    if let Some(drawer_win) = app.get_webview_window("drawer") {
        win32::apply_dwm_appearance(&drawer_win, is_dark, true);
    }
    if let Some(settings_win) = app.get_webview_window("settings") {
        win32::apply_dwm_appearance(&settings_win, is_dark, true);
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
        guard.handle_y_ratio = ratio;
        if guard.dock_side == DockSide::Right && phys_x < mid_x - hysteresis {
            guard.dock_side = DockSide::Left;
        } else if guard.dock_side == DockSide::Left && phys_x > mid_x + hysteresis {
            guard.dock_side = DockSide::Right;
        }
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
