use tauri::AppHandle;

use crate::state::{AppStateSnapshot, DockSide, ThemeMode, VisibilityPolicy};
use crate::windows::manager;

#[tauri::command]
pub fn get_app_state(app: AppHandle) -> AppStateSnapshot {
    manager::get_snapshot(&app)
}

#[tauri::command]
pub fn open_drawer(app: AppHandle) {
    manager::open_drawer(&app);
}

#[tauri::command]
pub fn close_drawer(app: AppHandle) {
    manager::close_drawer(&app);
}

#[tauri::command]
pub fn toggle_drawer(app: AppHandle) {
    manager::toggle_drawer(&app);
}

#[tauri::command]
pub fn set_drawer_pinned(app: AppHandle, pinned: bool) {
    manager::set_drawer_pinned(&app, pinned);
}

#[tauri::command]
pub fn set_dock_side(app: AppHandle, side: DockSide) {
    manager::set_dock_side(&app, side);
}

#[tauri::command]
pub fn set_drawer_width(app: AppHandle, width: u32) {
    manager::set_drawer_width(&app, width);
}

#[tauri::command]
pub fn set_hover_to_open(app: AppHandle, enabled: bool) {
    manager::set_hover_to_open(&app, enabled);
}

#[tauri::command]
pub fn set_visibility_policy(app: AppHandle, policy: VisibilityPolicy) {
    manager::set_visibility_policy(&app, policy);
}

#[tauri::command]
pub fn set_launch_on_startup(app: AppHandle, enabled: bool) {
    manager::set_launch_on_startup(&app, enabled);
}

#[tauri::command]
pub fn set_theme_mode(app: AppHandle, mode: ThemeMode) {
    manager::set_theme_mode(&app, mode);
}

#[tauri::command]
pub fn report_system_theme(app: AppHandle, is_dark: bool) {
    manager::report_system_theme(&app, is_dark);
}

#[tauri::command]
pub fn drag_handle_to(app: AppHandle, screen_x: f64, screen_y: f64) {
    manager::drag_handle_to(&app, screen_x, screen_y);
}

#[tauri::command]
pub fn open_settings(app: AppHandle) {
    manager::open_settings(&app);
}

#[tauri::command]
pub fn exit_app(app: AppHandle) {
    app.exit(0);
}
