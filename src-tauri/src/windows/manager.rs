use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

use crate::plugins::{DispatchedNotification, PluginPreviewPayload};
use crate::state::{AppStateSnapshot, ManagedAppState};
use crate::storage::models::{
    DockSide, EffectiveTheme, NotificationMode, NotificationPosition, ThemeMode, VisibilityPolicy,
};
use crate::windows::{visibility, win32};

const HANDLE_LOGICAL_WIDTH: f64 = 34.0;
const HANDLE_LOGICAL_HEIGHT: f64 = 96.0;
const HANDLE_MENU_LOGICAL_WIDTH: f64 = 288.0;
const LAUNCHER_LOGICAL_WIDTH: f64 = 600.0;
const LAUNCHER_LOGICAL_HEIGHT: f64 = 430.0;
const NOTIFY_LOGICAL_WIDTH: f64 = 384.0;
const NOTIFY_EDGE_MARGIN: f64 = 16.0;
const DRAWER_FOCUS_GRACE_MS: u128 = 240;
const LAUNCHER_FOCUS_GRACE_MS: u128 = 200;
const DRAWER_HIDE_DELAY_MS: u64 = 150;

static DRAWER_CLOSE_GEN: AtomicU64 = AtomicU64::new(0);
static HANDLE_MENU_OPEN: AtomicBool = AtomicBool::new(false);
static HANDLE_DRAGGING: AtomicBool = AtomicBool::new(false);
static LAST_HANDLE_DRAG_END_MS: AtomicU64 = AtomicU64::new(0);
static NOTIFY_LAST_LOGICAL_HEIGHT: AtomicU64 = AtomicU64::new(0);
static WINDOW_BUILD_LOCK: Mutex<()> = Mutex::new(());

const HANDLE_DRAG_COOLDOWN_MS: u64 = 400;

pub fn is_handle_dragging() -> bool {
    if HANDLE_DRAGGING.load(Ordering::SeqCst) {
        return true;
    }
    let ended = LAST_HANDLE_DRAG_END_MS.load(Ordering::SeqCst);
    ended != 0 && (now_ms() as u64).saturating_sub(ended) < HANDLE_DRAG_COOLDOWN_MS
}

pub fn is_drawer_open(app: &AppHandle) -> bool {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.drawer_open
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HandleMenuLayout {
    pub capsule_top: f64,
    pub menu_x: f64,
    pub menu_y: f64,
}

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

fn current_is_dark(app: &AppHandle) -> bool {
    let state = app.state::<ManagedAppState>();
    let guard = state.0.lock().expect("app state lock poisoned");
    guard.effective_theme() == EffectiveTheme::Dark
}

pub fn ensure_drawer_window(app: &AppHandle) -> Option<WebviewWindow> {
    let _build_guard = WINDOW_BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = app.get_webview_window("drawer") {
        return Some(existing);
    }

    let is_dark = current_is_dark(app);
    let builder = WebviewWindowBuilder::new(app, "drawer", WebviewUrl::App("drawer.html".into()))
        .title("SidePocket")
        .inner_size(352.0, 760.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .disable_drag_drop_handler()
        .visible(false);

    let Ok(drawer_win) = builder.build() else {
        return None;
    };

    win32::apply_tool_window_style(&drawer_win);
    // 抽屉在显示器工作区内通过 CSS GPU transform 滑入/滑出，禁用整窗 Acrylic 与系统圆角
    win32::apply_dwm_appearance(&drawer_win, is_dark, false, false);
    position_drawer_window(app, &drawer_win);
    let win_drop = drawer_win.clone();
    let app_drop = app.clone();
    let _ = app.run_on_main_thread(move || {
        win32::install_rich_drop_target(&win_drop, &app_drop);
    });

    let app_handle = app.clone();
    drawer_win.on_window_event(move |event| match event {
        WindowEvent::Focused(false) => {
            let should_close = {
                let state = app_handle.state::<ManagedAppState>();
                let guard = state.0.lock().expect("app state lock poisoned");
                guard.drawer_open
                    && !guard.drawer_pinned
                    && !guard.drawer_interaction_locked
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

    Some(drawer_win)
}

pub fn ensure_launcher_window(app: &AppHandle) -> Option<WebviewWindow> {
    let _build_guard = WINDOW_BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = app.get_webview_window("launcher") {
        return Some(existing);
    }

    let is_dark = current_is_dark(app);
    let builder =
        WebviewWindowBuilder::new(app, "launcher", WebviewUrl::App("launcher.html".into()))
            .title("SidePocket 搜索")
            .inner_size(LAUNCHER_LOGICAL_WIDTH, LAUNCHER_LOGICAL_HEIGHT)
            .decorations(false)
            .transparent(true)
            .always_on_top(true)
            .skip_taskbar(true)
            .resizable(false)
            .shadow(false)
            .visible(false);

    let Ok(launcher_win) = builder.build() else {
        return None;
    };

    win32::apply_tool_window_style(&launcher_win);
    win32::apply_dwm_appearance(&launcher_win, is_dark, true, true);

    let app_handle = app.clone();
    launcher_win.on_window_event(move |event| match event {
        WindowEvent::Focused(false) => {
            let should_close = {
                let state = app_handle.state::<ManagedAppState>();
                let guard = state.0.lock().expect("app state lock poisoned");
                guard.launcher_open
                    && now_ms().saturating_sub(guard.last_launcher_open_ms)
                        > LAUNCHER_FOCUS_GRACE_MS
            };
            if should_close {
                close_launcher(&app_handle);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            close_launcher(&app_handle);
        }
        _ => {}
    });

    Some(launcher_win)
}

pub fn ensure_settings_window(app: &AppHandle) -> Option<WebviewWindow> {
    let _build_guard = WINDOW_BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = app.get_webview_window("settings") {
        return Some(existing);
    }

    let is_dark = current_is_dark(app);
    let builder =
        WebviewWindowBuilder::new(app, "settings", WebviewUrl::App("settings.html".into()))
            .title("SidePocket 设置")
            .inner_size(840.0, 600.0)
            .min_inner_size(740.0, 500.0)
            .center()
            .decorations(false)
            .transparent(true)
            .skip_taskbar(false)
            .resizable(true)
            .shadow(false)
            .visible(false);

    let Ok(settings_win) = builder.build() else {
        return None;
    };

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

    Some(settings_win)
}

pub fn ensure_handle_drop_wake_target(app: &AppHandle) {
    let Some(handle_win) = app.get_webview_window("handle") else {
        return;
    };
    let app_drop = app.clone();
    let _ = app.run_on_main_thread(move || {
        win32::install_handle_drop_wake_target(&handle_win, &app_drop);
    });
}

pub fn init_windows(app: &AppHandle) {
    let has_recovery_issues = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let mon = win32::resolve_monitor(guard.settings.dock_monitor.as_deref());
        let suppressed = visibility::compute_should_suppress(
            guard.settings.visibility_policy,
            &guard.settings.excluded_processes,
            &mon,
        );
        guard.handle_suppressed = suppressed;
        guard.recovery.has_issues
    };

    if let Some(handle_win) = app.get_webview_window("handle") {
        let is_dark = current_is_dark(app);
        win32::apply_tool_window_style(&handle_win);
        win32::apply_dwm_appearance(&handle_win, is_dark, false, false);
        position_handle_window(app, &handle_win);
        let suppressed = {
            let state = app.state::<ManagedAppState>();
            let guard = state.0.lock().expect("app state lock poisoned");
            guard.handle_suppressed
        };
        if suppressed {
            win32::hide_window_immediate(&handle_win);
            let _ = handle_win.hide();
        } else {
            let _ = handle_win.show();
        }

        let app_handle = app.clone();
        ensure_handle_drop_wake_target(app);
        handle_win.on_window_event(move |event| match event {
            WindowEvent::Focused(false) => {
                if HANDLE_MENU_OPEN.load(Ordering::SeqCst) {
                    set_handle_menu_open(&app_handle, false, 0);
                    let _ = app_handle.emit("handle:close-menu", ());
                }
            }
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                if let Some(w) = app_handle.get_webview_window("handle") {
                    win32::hide_window_immediate(&w);
                    let _ = w.hide();
                }
            }
            _ => {}
        });
    }

    if has_recovery_issues {
        let app_settings = app.clone();
        thread::spawn(move || {
            open_settings(&app_settings);
        });
    }

    // 极速冷启动：主窗口已就绪后在后台错峰预热抽屉和启动台，设置窗口保持完全按需创建
    let app_prewarm = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(180));
        ensure_handle_drop_wake_target(&app_prewarm);
        let app_drawer = app_prewarm.clone();
        let _ = app_prewarm.run_on_main_thread(move || {
            let _ = ensure_drawer_window(&app_drawer);
        });

        thread::sleep(Duration::from_millis(320));
        let app_launcher = app_prewarm.clone();
        let _ = app_prewarm.run_on_main_thread(move || {
            let _ = ensure_launcher_window(&app_launcher);
        });

        thread::sleep(Duration::from_millis(240));
        let app_notify = app_prewarm.clone();
        let _ = app_prewarm.run_on_main_thread(move || {
            let _ = ensure_notify_window(&app_notify);
        });

        thread::sleep(Duration::from_millis(460));
        ensure_handle_drop_wake_target(&app_prewarm);
    });
}

pub fn position_handle_window(app: &AppHandle, handle_win: &WebviewWindow) {
    HANDLE_MENU_OPEN.store(false, Ordering::SeqCst);
    let (dock_side, dock_monitor, y_ratio) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.settings.dock_side,
            guard.settings.dock_monitor.clone(),
            guard.settings.handle_y_ratio,
        )
    };

    let mon = win32::resolve_monitor(dock_monitor.as_deref());
    let w = (HANDLE_LOGICAL_WIDTH * mon.scale).round() as i32;
    let h = (HANDLE_LOGICAL_HEIGHT * mon.scale).round() as i32;
    let pad_y = (16.0 * mon.scale).round() as i32;

    let min_y = mon.work_top + pad_y;
    let max_y = (mon.work_bottom - h - pad_y).max(min_y);
    let y = (min_y as f64 + (max_y - min_y) as f64 * y_ratio.clamp(0.0, 1.0)).round() as i32;
    let x = match dock_side {
        DockSide::Right => mon.work_right - w,
        DockSide::Left => mon.work_left,
    };

    win32::set_window_rect_physical(handle_win, x, y, w, h);
}

pub fn set_handle_menu_open(
    app: &AppHandle,
    open: bool,
    item_count: usize,
) -> Option<HandleMenuLayout> {
    let handle_win = app.get_webview_window("handle")?;

    if !open {
        HANDLE_MENU_OPEN.store(false, Ordering::SeqCst);
        position_handle_window(app, &handle_win);
        return None;
    }

    let (dock_side, dock_monitor, y_ratio) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.settings.dock_side,
            guard.settings.dock_monitor.clone(),
            guard.settings.handle_y_ratio,
        )
    };

    let mon = win32::resolve_monitor(dock_monitor.as_deref());
    let hh = (HANDLE_LOGICAL_HEIGHT * mon.scale).round() as i32;
    let pad_y = (16.0 * mon.scale).round() as i32;
    let min_y = mon.work_top + pad_y;
    let max_y = (mon.work_bottom - hh - pad_y).max(min_y);
    let hy = (min_y as f64 + (max_y - min_y) as f64 * y_ratio.clamp(0.0, 1.0)).round() as i32;

    let logical_h = ((item_count as f64) * 34.0 + 36.0).clamp(210.0, 380.0);
    let pw = (HANDLE_MENU_LOGICAL_WIDTH * mon.scale).round() as i32;
    let ph = (logical_h * mon.scale).round() as i32;

    let wx = match dock_side {
        DockSide::Right => mon.work_right - pw,
        DockSide::Left => mon.work_left,
    };
    let min_wy = mon.work_top + 8;
    let max_wy = (mon.work_bottom - ph - 8).max(min_wy);
    let mut wy = (hy + hh / 2 - ph / 2).clamp(min_wy, max_wy);
    if wy > hy {
        wy = hy;
    }
    if wy + ph < hy + hh {
        wy = (hy + hh - ph).max(mon.work_top);
    }

    HANDLE_MENU_OPEN.store(true, Ordering::SeqCst);
    win32::set_window_rect_physical(&handle_win, wx, wy, pw, ph);
    let _ = handle_win.set_focus();

    let capsule_top = ((hy - wy).max(0) as f64) / mon.scale;
    let menu_x = match dock_side {
        DockSide::Right => 8.0,
        DockSide::Left => 42.0,
    };

    Some(HandleMenuLayout {
        capsule_top,
        menu_x,
        menu_y: 8.0,
    })
}

pub fn position_drawer_window(app: &AppHandle, drawer_win: &WebviewWindow) {
    let (dock_side, dock_monitor, drawer_width) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.settings.dock_side,
            guard.settings.dock_monitor.clone(),
            guard.settings.drawer_width,
        )
    };

    let mon = win32::resolve_monitor(dock_monitor.as_deref());
    let desired_w = ((drawer_width as f64) * mon.scale).round() as i32;
    let w = desired_w.min((mon.work_width() / 2).max(300));
    let h = mon.work_height().max(400);
    let y = mon.work_top;
    // 严格保持在当前显示器工作区内，绝对不跨出到相邻显示器
    let x = match dock_side {
        DockSide::Right => mon.work_right - w,
        DockSide::Left => mon.work_left,
    };

    win32::set_window_rect_physical(drawer_win, x, y, w, h);
}

pub fn open_drawer(app: &AppHandle, triggered_by_pointer: bool) {
    DRAWER_CLOSE_GEN.fetch_add(1, Ordering::SeqCst);
    HANDLE_MENU_OPEN.store(false, Ordering::SeqCst);

    if let Some(handle_win) = app.get_webview_window("handle") {
        // 先同步用 Win32 SW_HIDE 立刻隐藏胶囊并恢复紧凑尺寸，再显示侧栏，消除残影
        win32::hide_window_immediate(&handle_win);
        let _ = handle_win.hide();
        position_handle_window(app, &handle_win);
    }

    HANDLE_DRAGGING.store(false, Ordering::SeqCst);
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.drawer_open = true;
        guard.drawer_pointer_entered = triggered_by_pointer;
        guard.last_drawer_open_ms = now_ms();
    }

    if let Some(drawer_win) = ensure_drawer_window(app) {
        position_drawer_window(app, &drawer_win);
        let win_drop = drawer_win.clone();
        let app_drop = app.clone();
        let _ = app.run_on_main_thread(move || {
            win32::install_rich_drop_target(&win_drop, &app_drop);
        });
        let _ = drawer_win.show();
        let _ = drawer_win.set_focus();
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
            guard.drawer_interaction_locked = false;
            guard.drawer_pointer_entered = false;
            true
        }
    };
    if !should_run {
        return;
    }

    let gen = DRAWER_CLOSE_GEN.fetch_add(1, Ordering::SeqCst) + 1;
    // 立即通知前端播放 160ms GPU 平滑滑出动画（严格裁剪在显示器内）
    emit_state(app);

    let app_handle = app.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(DRAWER_HIDE_DELAY_MS));
        if DRAWER_CLOSE_GEN.load(Ordering::SeqCst) != gen {
            return;
        }

        if let Some(drawer_win) = app_handle.get_webview_window("drawer") {
            let _ = drawer_win.hide();
        }

        let (policy, suppressed) = {
            let state = app_handle.state::<ManagedAppState>();
            let mut guard = state.0.lock().expect("app state lock poisoned");
            if guard.drawer_open {
                return;
            }
            let mon = win32::resolve_monitor(guard.settings.dock_monitor.as_deref());
            let sup = visibility::compute_should_suppress(
                guard.settings.visibility_policy,
                &guard.settings.excluded_processes,
                &mon,
            );
            guard.handle_suppressed = sup;
            (guard.settings.visibility_policy, sup)
        };

        if policy != VisibilityPolicy::Hidden && !suppressed {
            if let Some(handle_win) = app_handle.get_webview_window("handle") {
                position_handle_window(&app_handle, &handle_win);
                let _ = handle_win.show();
                ensure_handle_drop_wake_target(&app_handle);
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
        open_drawer(app, false);
    }
}

pub fn open_launcher(app: &AppHandle) {
    let mon = if let Some((cx, cy)) = win32::get_cursor_pos() {
        win32::get_monitor_at_point(cx, cy)
    } else {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        win32::resolve_monitor(guard.settings.dock_monitor.as_deref())
    };

    let w = ((LAUNCHER_LOGICAL_WIDTH * mon.scale).round() as i32).min(mon.work_width() - 32);
    let h = ((LAUNCHER_LOGICAL_HEIGHT * mon.scale).round() as i32).min(mon.work_height() - 48);
    let x = mon.work_left + (mon.work_width() - w) / 2;
    let y = (mon.work_top + (mon.work_height() as f64 * 0.20).round() as i32)
        .min(mon.work_bottom - h - 16)
        .max(mon.work_top + 16);

    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.launcher_open = true;
        guard.last_launcher_open_ms = now_ms();
    }

    if let Some(launcher_win) = ensure_launcher_window(app) {
        win32::set_window_rect_physical(&launcher_win, x, y, w, h);
        let _ = launcher_win.show();
        // 显示后再次应用物理坐标与尺寸，防止首次跨屏显示时被系统迟到的 DPI 调整覆盖
        win32::set_window_rect_physical(&launcher_win, x, y, w, h);
        let _ = launcher_win.set_focus();
        let _ = app.emit("launcher:opened", ());
    }

    emit_state(app);
}

pub fn close_launcher(app: &AppHandle) {
    let was_open = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let prev = guard.launcher_open;
        guard.launcher_open = false;
        prev
    };
    if !was_open {
        return;
    }
    if let Some(launcher_win) = app.get_webview_window("launcher") {
        win32::hide_window_immediate(&launcher_win);
        let _ = launcher_win.hide();
    }
    emit_state(app);
}

pub fn toggle_launcher(app: &AppHandle) {
    let is_open = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.launcher_open
    };
    if is_open {
        close_launcher(app);
    } else {
        open_launcher(app);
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

pub fn set_drawer_interaction_locked(app: &AppHandle, locked: bool) {
    let state = app.state::<ManagedAppState>();
    let mut guard = state.0.lock().expect("app state lock poisoned");
    guard.drawer_interaction_locked = locked;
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

pub fn set_dock_monitor(app: &AppHandle, monitor_name: Option<String>) {
    let (drawer_open, suppressed) = {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.dock_monitor = monitor_name;
        let mon = win32::resolve_monitor(guard.settings.dock_monitor.as_deref());
        let sup = visibility::compute_should_suppress(
            guard.settings.visibility_policy,
            &guard.settings.excluded_processes,
            &mon,
        );
        guard.handle_suppressed = sup;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
        (guard.drawer_open, sup)
    };
    if let Some(handle_win) = app.get_webview_window("handle") {
        position_handle_window(app, &handle_win);
        if !drawer_open {
            if suppressed {
                let _ = handle_win.hide();
            } else {
                let _ = handle_win.show();
            }
        }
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
        let mon = win32::resolve_monitor(guard.settings.dock_monitor.as_deref());
        let sup =
            visibility::compute_should_suppress(policy, &guard.settings.excluded_processes, &mon);
        guard.handle_suppressed = sup;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
        (guard.drawer_open, sup)
    };

    if !drawer_open {
        if let Some(handle_win) = app.get_webview_window("handle") {
            if suppressed {
                win32::hide_window_immediate(&handle_win);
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
        let mon = win32::resolve_monitor(guard.settings.dock_monitor.as_deref());
        let sup = visibility::compute_should_suppress(
            guard.settings.visibility_policy,
            &guard.settings.excluded_processes,
            &mon,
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
                win32::hide_window_immediate(&handle_win);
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
    if let Some(handle_win) = app.get_webview_window("handle") {
        win32::apply_dwm_appearance(&handle_win, is_dark, false, false);
    }
    if let Some(drawer_win) = app.get_webview_window("drawer") {
        win32::apply_dwm_appearance(&drawer_win, is_dark, false, false);
    }
    if let Some(settings_win) = app.get_webview_window("settings") {
        win32::apply_dwm_appearance(&settings_win, is_dark, true, true);
    }
    if let Some(launcher_win) = app.get_webview_window("launcher") {
        win32::apply_dwm_appearance(&launcher_win, is_dark, true, true);
    }
    if let Some(uninstall_win) = app.get_webview_window("uninstall") {
        win32::apply_dwm_appearance(&uninstall_win, is_dark, true, true);
    }
    if let Some(notify_win) = app.get_webview_window("notify") {
        win32::apply_dwm_appearance(&notify_win, is_dark, false, false);
    }
    if let Some(preview_win) = app.get_webview_window("preview") {
        let is_fs = preview_win.is_fullscreen().unwrap_or(false);
        win32::apply_dwm_appearance(&preview_win, is_dark, !is_fs, !is_fs);
    }
}

pub fn ensure_preview_window(app: &AppHandle) -> Option<WebviewWindow> {
    let _build_guard = WINDOW_BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = app.get_webview_window("preview") {
        return Some(existing);
    }

    let is_dark = current_is_dark(app);
    let builder = WebviewWindowBuilder::new(app, "preview", WebviewUrl::App("preview.html".into()))
        .title("SidePocket 预览")
        .inner_size(940.0, 660.0)
        .min_inner_size(520.0, 380.0)
        .center()
        .decorations(false)
        .transparent(true)
        .skip_taskbar(false)
        .resizable(true)
        .shadow(false)
        .visible(false);

    let Ok(preview_win) = builder.build() else {
        return None;
    };

    win32::apply_dwm_appearance(&preview_win, is_dark, true, true);
    let app_handle = app.clone();
    preview_win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            close_preview_window(&app_handle);
        }
    });

    Some(preview_win)
}

pub fn open_preview_window(app: &AppHandle, payload: PluginPreviewPayload) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.current_preview = Some(payload.clone());
    }

    let preview_win = ensure_preview_window(app).ok_or_else(|| "创建预览窗口失败".to_string())?;
    let is_fs = preview_win.is_fullscreen().unwrap_or(false);
    let is_dark = current_is_dark(app);
    win32::apply_dwm_appearance(&preview_win, is_dark, !is_fs, !is_fs);
    let _ = preview_win.unminimize();
    let _ = preview_win.show();
    let _ = preview_win.set_focus();
    let _ = app.emit_to("preview", "preview:update", payload);
    Ok(())
}

pub fn close_preview_window(app: &AppHandle) {
    let _ = app.emit_to("preview", "preview:closed", ());
    if let Some(preview_win) = app.get_webview_window("preview") {
        if preview_win.is_fullscreen().unwrap_or(false) {
            let _ = preview_win.set_fullscreen(false);
        }
        let is_dark = current_is_dark(app);
        win32::apply_dwm_appearance(&preview_win, is_dark, true, true);
        let _ = preview_win.hide();
    }
}

pub fn set_preview_fullscreen(app: &AppHandle, fullscreen: bool) -> Result<bool, String> {
    let Some(preview_win) = app.get_webview_window("preview") else {
        return Ok(false);
    };
    preview_win
        .set_fullscreen(fullscreen)
        .map_err(|e| format!("切换全屏失败: {e}"))?;
    let is_dark = current_is_dark(app);
    win32::apply_dwm_appearance(&preview_win, is_dark, !fullscreen, !fullscreen);
    Ok(preview_win.is_fullscreen().unwrap_or(fullscreen))
}

pub fn ensure_notify_window(app: &AppHandle) -> Option<WebviewWindow> {
    let _build_guard = WINDOW_BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = app.get_webview_window("notify") {
        return Some(existing);
    }

    let is_dark = current_is_dark(app);
    let builder = WebviewWindowBuilder::new(app, "notify", WebviewUrl::App("notify.html".into()))
        .title("SidePocket 通知")
        .inner_size(NOTIFY_LOGICAL_WIDTH, 120.0)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .shadow(false)
        .focused(false)
        .visible(false);

    let Ok(notify_win) = builder.build() else {
        return None;
    };

    win32::apply_notification_window_style(&notify_win);
    win32::apply_dwm_appearance(&notify_win, is_dark, false, false);

    let app_handle = app.clone();
    notify_win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if let Some(w) = app_handle.get_webview_window("notify") {
                win32::hide_window_immediate(&w);
                let _ = w.hide();
            }
        }
    });

    Some(notify_win)
}

pub fn set_notify_window_height(app: &AppHandle, logical_height: f64) {
    if logical_height <= 1.0 {
        NOTIFY_LAST_LOGICAL_HEIGHT.store(0, Ordering::SeqCst);
        if let Some(notify_win) = app.get_webview_window("notify") {
            win32::hide_window_immediate(&notify_win);
            let _ = notify_win.hide();
        }
        return;
    }

    let clamped_logical_h = logical_height.max(64.0).min(760.0);
    NOTIFY_LAST_LOGICAL_HEIGHT.store(clamped_logical_h.round() as u64, Ordering::SeqCst);

    let Some(notify_win) = ensure_notify_window(app) else {
        return;
    };

    let (monitor_name, position) = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        (
            guard.settings.notification_monitor.clone(),
            guard.settings.notification_position,
        )
    };

    let mon = win32::resolve_monitor(monitor_name.as_deref());
    let margin = (NOTIFY_EDGE_MARGIN * mon.scale).round() as i32;
    let w = ((NOTIFY_LOGICAL_WIDTH * mon.scale).round() as i32).min(mon.work_width() - margin * 2);
    let max_h = (mon.work_height() - margin * 2).max(120);
    let h = ((clamped_logical_h * mon.scale).round() as i32).min(max_h);

    let x = match position {
        NotificationPosition::BottomLeft | NotificationPosition::TopLeft => mon.work_left + margin,
        NotificationPosition::BottomRight | NotificationPosition::TopRight => {
            mon.work_right - w - margin
        }
    };
    let y = match position {
        NotificationPosition::TopLeft | NotificationPosition::TopRight => mon.work_top + margin,
        NotificationPosition::BottomLeft | NotificationPosition::BottomRight => {
            mon.work_bottom - h - margin
        }
    };

    win32::apply_notification_window_style(&notify_win);
    win32::set_window_rect_physical(&notify_win, x, y, w, h);
    win32::show_window_no_activate(&notify_win);
}

pub fn reposition_notify_window_if_visible(app: &AppHandle) {
    let h = NOTIFY_LAST_LOGICAL_HEIGHT.load(Ordering::SeqCst);
    if h > 0 {
        set_notify_window_height(app, h as f64);
    }
}

fn flatten_notification_for_windows(notif: &DispatchedNotification) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !notif.body.trim().is_empty() {
        parts.push(notif.body.trim().to_string());
    }
    if !notif.badges.is_empty() {
        let badge_line = notif
            .badges
            .iter()
            .map(|b| format!("[{}]", b.label.trim()))
            .collect::<Vec<_>>()
            .join(" ");
        if !badge_line.is_empty() {
            parts.push(badge_line);
        }
    }
    if !notif.fields.is_empty() {
        let field_line = notif
            .fields
            .iter()
            .map(|f| format!("{}: {}", f.label.trim(), f.value.trim()))
            .collect::<Vec<_>>()
            .join(" · ");
        if !field_line.is_empty() {
            parts.push(field_line);
        }
    }
    if let Some(p) = notif.progress {
        if p.is_finite() {
            parts.push(format!("进度: {:.0}%", p.clamp(0.0, 100.0)));
        }
    }
    if parts.is_empty() {
        "来自 SidePocket 的系统提示".to_string()
    } else {
        parts.join("\n")
    }
}

pub fn dispatch_notification(app: &AppHandle, notif: DispatchedNotification) {
    let mode = {
        let state = app.state::<ManagedAppState>();
        let guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.notification_mode
    };

    if mode == NotificationMode::Windows {
        let flat_body = flatten_notification_for_windows(&notif);
        win32::send_windows_native_toast(&notif.title, &notif.subtitle, &flat_body);
        return;
    }

    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.active_notifications.retain(|n| n.id != notif.id);
        guard.active_notifications.push(notif.clone());
        if guard.active_notifications.len() > 12 {
            let overflow = guard.active_notifications.len() - 12;
            guard.active_notifications.drain(0..overflow);
        }
    }

    let app_for_win = app.clone();
    let notif_clone = notif.clone();
    if app.get_webview_window("notify").is_some() {
        let _ = app.emit_to("notify", "notify:push", notif_clone);
    } else {
        let _ = app.run_on_main_thread(move || {
            let _ = ensure_notify_window(&app_for_win);
            let _ = app_for_win.emit_to("notify", "notify:push", notif_clone);
        });
    }
}

pub fn dismiss_notification(app: &AppHandle, id: &str) {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.active_notifications.retain(|n| n.id != id);
    }
    let _ = app.emit_to("notify", "notify:dismiss", id.to_string());
}

pub fn set_notification_mode(app: &AppHandle, mode: NotificationMode) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.notification_mode = mode;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    if mode == NotificationMode::Windows {
        set_notify_window_height(app, 0.0);
    }
    emit_state(app);
    Ok(())
}

pub fn set_notification_monitor(app: &AppHandle, monitor: Option<String>) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.notification_monitor = monitor;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    reposition_notify_window_if_visible(app);
    emit_state(app);
    Ok(())
}

pub fn set_notification_position(
    app: &AppHandle,
    position: NotificationPosition,
) -> Result<(), String> {
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        guard.settings.notification_position = position;
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        guard.storage.save_settings(&s, &w)?;
    }
    reposition_notify_window_if_visible(app);
    emit_state(app);
    Ok(())
}

pub fn ensure_uninstall_window(app: &AppHandle, exit_on_close: bool) -> Option<WebviewWindow> {
    let _build_guard = WINDOW_BUILD_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = app.get_webview_window("uninstall") {
        return Some(existing);
    }

    let is_dark = current_is_dark(app);
    let builder =
        WebviewWindowBuilder::new(app, "uninstall", WebviewUrl::App("uninstall.html".into()))
            .title("卸载 SidePocket")
            .inner_size(560.0, 560.0)
            .center()
            .decorations(false)
            .transparent(true)
            .skip_taskbar(false)
            .resizable(false)
            .shadow(false)
            .visible(false);

    let Ok(uninstall_win) = builder.build() else {
        return None;
    };

    win32::apply_dwm_appearance(&uninstall_win, is_dark, true, true);
    let app_handle = app.clone();
    uninstall_win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            if crate::uninstall::has_completed_uninstall() {
                crate::uninstall::finish_uninstall_and_exit(&app_handle, None);
            } else if exit_on_close {
                app_handle.exit(0);
            } else if let Some(w) = app_handle.get_webview_window("uninstall") {
                let _ = w.hide();
            }
        }
    });

    Some(uninstall_win)
}

pub fn open_uninstall(app: &AppHandle, exit_on_close: bool) {
    if let Some(win) = ensure_uninstall_window(app, exit_on_close) {
        let _ = win.unminimize();
        let _ = win.center();
        let _ = win.show();
        let _ = win.set_focus();
    }
}

fn compute_handle_y_ratio(
    cy: i32,
    min_y: i32,
    max_y: i32,
    scale: f64,
    grab_offset_logical_y: f64,
) -> f64 {
    let span = (max_y - min_y).max(1) as f64;
    let grab_px =
        (grab_offset_logical_y.clamp(0.0, HANDLE_LOGICAL_HEIGHT) * scale).round() as i32;
    ((cy - grab_px - min_y) as f64 / span).clamp(0.0, 1.0)
}

pub fn drag_handle_to(app: &AppHandle, persist: bool, grab_offset_y: Option<f64>) {
    let Some(handle_win) = app.get_webview_window("handle") else {
        return;
    };

    if !persist {
        if !win32::is_left_mouse_down() {
            if HANDLE_DRAGGING.swap(false, Ordering::SeqCst) {
                LAST_HANDLE_DRAG_END_MS.store(now_ms() as u64, Ordering::SeqCst);
            }
            return;
        }
        HANDLE_DRAGGING.store(true, Ordering::SeqCst);
        let Some((cx, cy)) = win32::get_cursor_pos() else {
            return;
        };
        // 使用 Win32 全局物理坐标定位鼠标所在显示器，彻底兼容混屏 DPI
        let mon = win32::get_monitor_at_point(cx, cy);
        let h = (HANDLE_LOGICAL_HEIGHT * mon.scale).round() as i32;
        let pad_y = (16.0 * mon.scale).round() as i32;
        let min_y = mon.work_top + pad_y;
        let max_y = (mon.work_bottom - h - pad_y).max(min_y);

        let ratio = compute_handle_y_ratio(
            cy,
            min_y,
            max_y,
            mon.scale,
            grab_offset_y.unwrap_or(HANDLE_LOGICAL_HEIGHT / 2.0),
        );
        let mid_x = mon.work_left + mon.work_width() / 2;
        let next_side = if cx < mid_x {
            DockSide::Left
        } else {
            DockSide::Right
        };

        let side_changed = {
            let state = app.state::<ManagedAppState>();
            let mut guard = state.0.lock().expect("app state lock poisoned");
            let changed = guard.settings.dock_side != next_side;
            guard.settings.dock_monitor = Some(mon.name.clone());
            guard.settings.handle_y_ratio = ratio;
            guard.settings.dock_side = next_side;
            changed
        };

        position_handle_window(app, &handle_win);
        if side_changed {
            emit_state(app);
        }
        return;
    }

    HANDLE_DRAGGING.store(false, Ordering::SeqCst);
    LAST_HANDLE_DRAG_END_MS.store(now_ms() as u64, Ordering::SeqCst);
    {
        let state = app.state::<ManagedAppState>();
        let mut guard = state.0.lock().expect("app state lock poisoned");
        let s = guard.settings.clone();
        let w = guard.workspace.clone();
        let _ = guard.storage.save_settings(&s, &w);
    }

    position_handle_window(app, &handle_win);
    emit_state(app);
}

pub fn open_settings(app: &AppHandle) {
    if let Some(settings_win) = ensure_settings_window(app) {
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
        let mon = win32::resolve_monitor(guard.settings.dock_monitor.as_deref());
        let sup = visibility::compute_should_suppress(
            guard.settings.visibility_policy,
            &guard.settings.excluded_processes,
            &mon,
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
            win32::hide_window_immediate(&handle_win);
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

#[cfg(test)]
mod tests {
    use super::{compute_handle_y_ratio, HANDLE_LOGICAL_HEIGHT};

    #[test]
    fn test_compute_handle_y_ratio_anchors_grab_point() {
        // 1080p (1.0x), work_height = 1040, pad = 16 -> min_y = 16, max_y = 1040 - 96 - 16 = 928
        let min_y = 16;
        let max_y = 928;
        let grab_offset = 86.0;
        let desired_top = 500;
        let cy = desired_top + 86;
        let ratio = compute_handle_y_ratio(cy, min_y, max_y, 1.0, grab_offset);
        let computed_top = (min_y as f64 + (max_y - min_y) as f64 * ratio).round() as i32;
        assert_eq!(computed_top, desired_top);

        // 1.5x DPI
        let scale = 1.5;
        let h_px = (HANDLE_LOGICAL_HEIGHT * scale).round() as i32;
        let pad_px = (16.0 * scale).round() as i32;
        let min_y_hi = pad_px;
        let max_y_hi = 1440 - h_px - pad_px;
        let desired_top_hi = 600;
        let cy_hi = desired_top_hi + (grab_offset * scale).round() as i32;
        let ratio_hi = compute_handle_y_ratio(cy_hi, min_y_hi, max_y_hi, scale, grab_offset);
        let computed_top_hi =
            (min_y_hi as f64 + (max_y_hi - min_y_hi) as f64 * ratio_hi).round() as i32;
        assert_eq!(computed_top_hi, desired_top_hi);
    }
}
