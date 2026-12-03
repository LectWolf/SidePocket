use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};

use crate::state::ManagedAppState;
use crate::storage::models::VisibilityPolicy;
use crate::windows::{manager, win32};

pub fn compute_should_suppress(
    policy: VisibilityPolicy,
    excluded_processes: &[String],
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
        VisibilityPolicy::NonFullscreen => win32::is_fullscreen_active(),
        VisibilityPolicy::DesktopOnly => !win32::is_desktop_foreground(),
        VisibilityPolicy::Hidden => true,
    }
}

pub fn start_visibility_watcher(app: AppHandle) {
    thread::spawn(move || loop {
        thread::sleep(Duration::from_millis(250));

        let (policy, excluded, prev_suppressed, drawer_open) = {
            let state = app.state::<ManagedAppState>();
            let guard = state.0.lock().expect("app state lock poisoned");
            (
                guard.settings.visibility_policy,
                guard.settings.excluded_processes.clone(),
                guard.handle_suppressed,
                guard.drawer_open,
            )
        };

        let next_suppressed = compute_should_suppress(policy, &excluded);
        if next_suppressed == prev_suppressed {
            continue;
        }

        {
            let state = app.state::<ManagedAppState>();
            let mut guard = state.0.lock().expect("app state lock poisoned");
            guard.handle_suppressed = next_suppressed;
        }

        if !drawer_open {
            if let Some(handle_win) = app.get_webview_window("handle") {
                if next_suppressed {
                    let _ = handle_win.hide();
                } else {
                    manager::position_handle_window(&app, &handle_win);
                    let _ = handle_win.show();
                }
            }
        }

        manager::emit_state(&app);
    });
}
