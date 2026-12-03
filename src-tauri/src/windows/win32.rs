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
    use tauri::WebviewWindow;
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
        DWMWCP_ROUND,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, SystemParametersInfoW, GWL_EXSTYLE,
        SPI_GETWORKAREA, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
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

    pub fn apply_dwm_appearance(window: &WebviewWindow, is_dark: bool, enable_acrylic: bool) {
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
                let corner_val: i32 = DWMWCP_ROUND.0;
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

    pub fn apply_dwm_appearance(_window: &WebviewWindow, _is_dark: bool, _enable_acrylic: bool) {}
}

pub fn get_primary_work_area(window: Option<&WebviewWindow>) -> WorkArea {
    imp::get_primary_work_area(window)
}

pub fn apply_tool_window_style(window: &WebviewWindow) {
    imp::apply_tool_window_style(window);
}

pub fn apply_dwm_appearance(window: &WebviewWindow, is_dark: bool, enable_acrylic: bool) {
    imp::apply_dwm_appearance(window, is_dark, enable_acrylic);
}
