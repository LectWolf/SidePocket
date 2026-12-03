use tauri::WebviewWindow;

#[derive(Debug, Clone, Copy)]
pub struct WorkArea {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub scale: f64,
}

impl WorkArea {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(640)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(480)
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::WorkArea;
    use std::ffi::c_void;
    use std::path::Path;
    use tauri::WebviewWindow;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::{CloseHandle, HWND, RECT};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_DONOTROUND, DWMWCP_ROUND,
    };
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetClassNameW, GetForegroundWindow, GetWindowLongPtrW, GetWindowRect,
        GetWindowThreadProcessId, IsIconic, IsWindowVisible, SetWindowLongPtrW, SetWindowPos,
        SystemParametersInfoW, GWL_EXSTYLE, SPI_GETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
    };

    pub fn get_primary_work_area(window: Option<&WebviewWindow>) -> WorkArea {
        let scale = window
            .and_then(|w| w.scale_factor().ok())
            .unwrap_or(1.0)
            .max(1.0);
        let mut rect = RECT::default();
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                Some((&mut rect as *mut RECT).cast::<c_void>()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        if ok.is_ok() && rect.right > rect.left && rect.bottom > rect.top {
            WorkArea {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
                scale,
            }
        } else {
            WorkArea {
                left: 0,
                top: 0,
                right: (1920.0 * scale) as i32,
                bottom: (1040.0 * scale) as i32,
                scale,
            }
        }
    }

    pub fn apply_tool_window_style(window: &WebviewWindow) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = HWND(raw_hwnd.0);
        unsafe {
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let updated =
                (ex_style | WS_EX_TOOLWINDOW.0 as isize) & !(WS_EX_APPWINDOW.0 as isize);
            if updated != ex_style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub fn apply_dwm_appearance(
        window: &WebviewWindow,
        is_dark: bool,
        enable_acrylic: bool,
        rounded_corners: bool,
    ) {
        if let Ok(raw_hwnd) = window.hwnd() {
            let hwnd = HWND(raw_hwnd.0);
            unsafe {
                let dark_val: i32 = if is_dark { 1 } else { 0 };
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    (&dark_val as *const i32).cast::<c_void>(),
                    std::mem::size_of::<i32>() as u32,
                );
                let corner_val: i32 = if rounded_corners {
                    DWMWCP_ROUND.0
                } else {
                    DWMWCP_DONOTROUND.0
                };
                let _ = DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    (&corner_val as *const i32).cast::<c_void>(),
                    std::mem::size_of::<i32>() as u32,
                );
            }
        }

        if enable_acrylic {
            let tint = if is_dark {
                (22, 24, 30, 175)
            } else {
                (246, 247, 251, 195)
            };
            let _ = window_vibrancy::clear_acrylic(window);
            let _ = window_vibrancy::apply_acrylic(window, Some(tint));
        }
    }

    pub fn set_window_pos_xy(window: &WebviewWindow, x: i32, y: i32) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = HWND(raw_hwnd.0);
        unsafe {
            let _ = SetWindowPos(
                hwnd,
                None,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }

    fn get_window_class(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        }
    }

    fn is_shell_or_desktop_class(cls: &str) -> bool {
        matches!(
            cls,
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd"
        )
    }

    fn foreground_pid(hwnd: HWND) -> u32 {
        let mut pid = 0u32;
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }
        pid
    }

    pub fn get_foreground_process_name() -> Option<String> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return None;
        }
        let pid = foreground_pid(hwnd);
        if pid == 0 || pid == unsafe { GetCurrentProcessId() } {
            return None;
        }
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return None;
            };
            let mut buf = [0u16; 520];
            let mut size = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut size,
            );
            let _ = CloseHandle(handle);
            if ok.is_ok() && size > 0 {
                let full = String::from_utf16_lossy(&buf[..size as usize]);
                return Path::new(&full)
                    .file_name()
                    .map(|n| n.to_string_lossy().to_lowercase());
            }
        }
        None
    }

    pub fn is_fullscreen_active() -> bool {
        unsafe {
            if let Ok(state) = SHQueryUserNotificationState() {
                if state == QUNS_BUSY
                    || state == QUNS_RUNNING_D3D_FULL_SCREEN
                    || state == QUNS_PRESENTATION_MODE
                {
                    return true;
                }
            }

            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            if foreground_pid(hwnd) == GetCurrentProcessId() {
                return false;
            }
            let cls = get_window_class(hwnd);
            if is_shell_or_desktop_class(&cls) {
                return false;
            }
            if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
                return false;
            }

            let mut win_rect = RECT::default();
            if GetWindowRect(hwnd, &mut win_rect).is_err() {
                return false;
            }
            let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if !GetMonitorInfoW(monitor, &mut mi).as_bool() {
                return false;
            }
            let m = mi.rcMonitor;
            win_rect.left <= m.left + 2
                && win_rect.top <= m.top + 2
                && win_rect.right >= m.right - 2
                && win_rect.bottom >= m.bottom - 2
        }
    }

    pub fn is_desktop_foreground() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return true;
            }
            if foreground_pid(hwnd) == GetCurrentProcessId() {
                return true;
            }
            let cls = get_window_class(hwnd);
            is_shell_or_desktop_class(&cls)
        }
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::WorkArea;
    use tauri::WebviewWindow;

    pub fn get_primary_work_area(window: Option<&WebviewWindow>) -> WorkArea {
        let scale = window
            .and_then(|w| w.scale_factor().ok())
            .unwrap_or(1.0)
            .max(1.0);
        WorkArea {
            left: 0,
            top: 0,
            right: (1920.0 * scale) as i32,
            bottom: (1040.0 * scale) as i32,
            scale,
        }
    }

    pub fn apply_tool_window_style(_window: &WebviewWindow) {}

    pub fn apply_dwm_appearance(
        _window: &WebviewWindow,
        _is_dark: bool,
        _enable_acrylic: bool,
        _rounded_corners: bool,
    ) {
    }

    pub fn set_window_pos_xy(_window: &WebviewWindow, _x: i32, _y: i32) {}

    pub fn get_foreground_process_name() -> Option<String> {
        None
    }

    pub fn is_fullscreen_active() -> bool {
        false
    }

    pub fn is_desktop_foreground() -> bool {
        true
    }
}

pub fn get_primary_work_area(window: Option<&WebviewWindow>) -> WorkArea {
    imp::get_primary_work_area(window)
}

pub fn apply_tool_window_style(window: &WebviewWindow) {
    imp::apply_tool_window_style(window);
}

pub fn apply_dwm_appearance(
    window: &WebviewWindow,
    is_dark: bool,
    enable_acrylic: bool,
    rounded_corners: bool,
) {
    imp::apply_dwm_appearance(window, is_dark, enable_acrylic, rounded_corners);
}

pub fn set_window_pos_xy(window: &WebviewWindow, x: i32, y: i32) {
    imp::set_window_pos_xy(window, x, y);
}

pub fn get_foreground_process_name() -> Option<String> {
    imp::get_foreground_process_name()
}

pub fn is_fullscreen_active() -> bool {
    imp::is_fullscreen_active()
}

pub fn is_desktop_foreground() -> bool {
    imp::is_desktop_foreground()
}
