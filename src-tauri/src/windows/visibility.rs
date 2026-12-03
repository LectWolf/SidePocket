use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

use crate::state::ManagedAppState;
use crate::storage::models::VisibilityPolicy;
use crate::windows::{manager, win32};
use crate::windows::win32::MonitorInfo;

const MOUSE_LEAVE_GRACE_MS: u128 = 200;
const MOUSE_LEAVE_CLOSE_DELAY_MS: u64 = 80;

fn now_ms() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn compute_should_suppress(
    policy: VisibilityPolicy,
    excluded_processes: &[String],
    target_monitor: &MonitorInfo,
) -> bool {
    if policy == VisibilityPolicy::Hidden {
        return true;
    }

    if !excluded_processes.is_empty() {
        if let Some(proc_name) = win32::get_foreground_process_name() {
            let matched = excluded_processes.iter().any(|item| {
                let norm = item.trim().to_lowercase();
                !norm.is_empty()
                    && (proc_name == norm || proc_name == format!("{}.exe", norm))
            });
            if matched {
                return true;
            }
        }
    }

    match policy {
        VisibilityPolicy::NonFullscreen => win32::is_fullscreen_active(target_monitor),
        VisibilityPolicy::DesktopOnly => !win32::is_desktop_foreground(),
        VisibilityPolicy::Hidden => true,
    }
}

pub fn start_visibility_watcher(app: AppHandle) {
    thread::spawn(move || {
        let mut outside_since: Option<Instant> = None;
        let mut external_drag_armed = false;

        loop {
            let (
                policy,
                dock_monitor,
                excluded,
                prev_suppressed,
                drawer_open,
                drawer_pinned,
                interaction_locked,
                pointer_entered,
                last_open_ms,
            ) = {
                let state = app.state::<ManagedAppState>();
                let guard = state.0.lock().expect("app state lock poisoned");
                (
                    guard.settings.visibility_policy,
                    guard.settings.dock_monitor.clone(),
                    guard.settings.excluded_processes.clone(),
                    guard.handle_suppressed,
                    guard.drawer_open,
                    guard.drawer_pinned,
                    guard.drawer_interaction_locked,
                    guard.drawer_pointer_entered,
                    guard.last_drawer_open_ms,
                )
            };

            if drawer_open {
                external_drag_armed = false;
                if !drawer_pinned
                    && !interaction_locked
                    && now_ms().saturating_sub(last_open_ms) > MOUSE_LEAVE_GRACE_MS
                {
                    if let Some(drawer_win) = app.get_webview_window("drawer") {
                        let inside = win32::is_cursor_inside_window(&drawer_win, 4);
                        if inside {
                            outside_since = None;
                            if !pointer_entered {
                                let state = app.state::<ManagedAppState>();
                                let mut guard = state.0.lock().expect("app state lock poisoned");
                                guard.drawer_pointer_entered = true;
                            }
                        } else if pointer_entered {
                            let started = outside_since.get_or_insert_with(Instant::now);
                            if started.elapsed() >= Duration::from_millis(MOUSE_LEAVE_CLOSE_DELAY_MS)
                            {
                                outside_since = None;
                                manager::close_drawer(&app);
                            }
                        }
                    }
                } else {
                    outside_since = None;
                }

                thread::sleep(Duration::from_millis(40));
                continue;
            }

            outside_since = None;
            let left_down = win32::is_left_mouse_down();
            if !left_down {
                external_drag_armed = false;
            } else if !prev_suppressed && !manager::is_handle_dragging() {
                if let Some(handle_win) = app.get_webview_window("handle") {
                    let inside_handle = win32::is_cursor_inside_window(&handle_win, 6);
                    if !inside_handle {
                        external_drag_armed = true;
                    } else if external_drag_armed {
                        external_drag_armed = false;
                        manager::open_drawer(&app, true);
                        thread::sleep(Duration::from_millis(40));
                        continue;
                    }
                }
            }

            let mon = win32::resolve_monitor(dock_monitor.as_deref());
            let next_suppressed = compute_should_suppress(policy, &excluded, &mon);
            if next_suppressed != prev_suppressed {
                let still_closed = {
                    let state = app.state::<ManagedAppState>();
                    let mut guard = state.0.lock().expect("app state lock poisoned");
                    guard.handle_suppressed = next_suppressed;
                    !guard.drawer_open
                };

                if still_closed {
                    if let Some(handle_win) = app.get_webview_window("handle") {
                        if next_suppressed {
                            win32::hide_window_immediate(&handle_win);
                            let _ = handle_win.hide();
                        } else {
                            manager::position_handle_window(&app, &handle_win);
                            let _ = handle_win.show();
                        }
                    }
                    manager::emit_state(&app);
                }
            }

            thread::sleep(Duration::from_millis(if left_down { 50 } else { 240 }));
        }
    });
}
