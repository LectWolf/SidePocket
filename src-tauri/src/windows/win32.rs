use serde::Serialize;
use tauri::WebviewWindow;

use crate::storage::models::{MonitorDescriptor, RunningWindowInfo};

#[derive(Debug, Clone)]
pub struct RawClipboardData {
    pub kind: String,
    pub text: Option<String>,
    pub html: Option<String>,
    pub paths: Vec<String>,
    pub image_png_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardPayload {
    pub kind: String,
    pub text: Option<String>,
    pub html: Option<String>,
    pub paths: Vec<String>,
    pub image_base64: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RichDropPayload {
    #[serde(rename = "type")]
    pub event_type: String,
    pub position: RichDropPosition,
    pub kind: String,
    pub paths: Vec<String>,
    pub text: Option<String>,
    pub html: Option<String>,
    pub url: Option<String>,
    pub image_src: Option<String>,
    pub staged_image_path: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RichDropPosition {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub name: String,
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub work_left: i32,
    pub work_top: i32,
    pub work_right: i32,
    pub work_bottom: i32,
    pub scale: f64,
    pub is_primary: bool,
}

impl MonitorInfo {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(640)
    }

    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(480)
    }

    pub fn work_width(&self) -> i32 {
        (self.work_right - self.work_left).max(640)
    }

    pub fn work_height(&self) -> i32 {
        (self.work_bottom - self.work_top).max(480)
    }

    pub fn to_descriptor(&self, index: usize) -> MonitorDescriptor {
        let label = if self.is_primary {
            format!("屏幕 {}（主屏）", index + 1)
        } else {
            format!("屏幕 {}", index + 1)
        };
        MonitorDescriptor {
            name: self.name.clone(),
            label,
            width: self.width(),
            height: self.height(),
            scale: self.scale,
            is_primary: self.is_primary,
        }
    }
}

#[cfg(target_os = "windows")]
mod imp {
    use super::{
        ClipboardPayload, MonitorInfo, RawClipboardData, RichDropPayload, RichDropPosition,
        RunningWindowInfo,
    };
    use base64::engine::general_purpose::STANDARD as BASE64;
    use base64::Engine as _;
    use std::cell::{RefCell, UnsafeCell};
    use std::collections::{HashMap, HashSet};
    use std::ffi::{c_void, OsString};
    use std::os::windows::ffi::OsStringExt;
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::{Command, Stdio};
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};
    use tauri::{AppHandle, Emitter, WebviewWindow};
    use windows::core::{implement, w, HRESULT, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GlobalFree, BOOL, DATA_S_SAMEFORMATETC, DRAGDROP_E_INVALIDHWND,
        DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, DV_E_FORMATETC,
        E_NOTIMPL, HGLOBAL, HWND, LPARAM, OLE_E_ADVISENOTSUPPORTED, POINT, POINTL, RECT, S_OK,
        WPARAM,
    };
    use windows::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAKED,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        DWMWCP_ROUND,
    };
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow,
        ScreenToClient, BITMAPINFOHEADER, BI_RGB, HDC, HMONITOR, MONITORINFOEXW,
        MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Com::{
        CoTaskMemFree, IAdviseSink, IDataObject, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA,
        DATADIR_GET, DVASPECT_CONTENT, FORMATETC, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, GetClipboardData, IsClipboardFormatAvailable,
        OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, IDropTarget, IDropTarget_Impl, OleInitialize,
        OleUninitialize, RegisterDragDrop, ReleaseStgMedium, RevokeDragDrop, CF_DIB, CF_HDROP,
        CF_UNICODETEXT, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE,
        DROPEFFECT_NONE,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, ReleaseCapture, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
        KEYEVENTF_KEYUP, VK_D, VK_ESCAPE, VK_LBUTTON, VK_LWIN, VK_RBUTTON,
    };
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        DragQueryFileW, IShellFolder, IShellItemArray, SHBindToParent,
        SHCreateShellItemArrayFromDataObject, SHCreateStdEnumFmtEtc, SHParseDisplayName,
        SHQueryUserNotificationState, DROPFILES, HDROP, QUNS_BUSY, QUNS_PRESENTATION_MODE,
        QUNS_RUNNING_D3D_FULL_SCREEN, SIGDN_FILESYSPATH,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumChildWindows, EnumWindows, FindWindowW, GetAncestor, GetClassNameW, GetCursorPos,
        GetForegroundWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW,
        GetWindowTextW, GetWindowThreadProcessId, IsChild, IsIconic, IsWindow, IsWindowVisible,
        PostMessageW, SetWindowLongPtrW, SetWindowPos, ShowWindow, WindowFromPoint, GA_ROOT,
        GWL_EXSTYLE, HWND_TOPMOST, MONITORINFOF_PRIMARY, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_MINIMIZE, SW_RESTORE,
        SW_SHOWNOACTIVATE, WM_COMMAND, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn extract_monitor_info(hmonitor: HMONITOR) -> Option<MonitorInfo> {
        let mut mi = MONITORINFOEXW::default();
        mi.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let ok = unsafe {
            GetMonitorInfoW(hmonitor, (&mut mi as *mut MONITORINFOEXW).cast()).as_bool()
        };
        if !ok {
            return None;
        }
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let scale = unsafe {
            if GetDpiForMonitor(hmonitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y).is_ok()
                && dpi_x >= 96
            {
                dpi_x as f64 / 96.0
            } else {
                1.0
            }
        };

        let raw_name = &mi.szDevice;
        let end = raw_name
            .iter()
            .position(|&c| c == 0)
            .unwrap_or(raw_name.len());
        let name = String::from_utf16_lossy(&raw_name[..end]);

        let rc = mi.monitorInfo.rcMonitor;
        let wk = mi.monitorInfo.rcWork;
        let is_primary = (mi.monitorInfo.dwFlags & MONITORINFOF_PRIMARY) != 0;

        Some(MonitorInfo {
            name,
            left: rc.left,
            top: rc.top,
            right: rc.right,
            bottom: rc.bottom,
            work_left: wk.left,
            work_top: wk.top,
            work_right: wk.right,
            work_bottom: wk.bottom,
            scale,
            is_primary,
        })
    }

    unsafe extern "system" fn enum_monitor_proc(
        hmonitor: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        data: LPARAM,
    ) -> BOOL {
        let list = &mut *(data.0 as *mut Vec<MonitorInfo>);
        if let Some(info) = extract_monitor_info(hmonitor) {
            list.push(info);
        }
        BOOL(1)
    }

    pub fn list_monitors() -> Vec<MonitorInfo> {
        let mut list: Vec<MonitorInfo> = Vec::new();
        unsafe {
            let _ = EnumDisplayMonitors(
                None,
                None,
                Some(enum_monitor_proc),
                LPARAM((&mut list as *mut Vec<MonitorInfo>) as isize),
            );
        }
        list.sort_by(|a, b| {
            b.is_primary
                .cmp(&a.is_primary)
                .then(a.left.cmp(&b.left))
                .then(a.top.cmp(&b.top))
        });
        if list.is_empty() {
            list.push(MonitorInfo {
                name: "DISPLAY1".to_string(),
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
                work_left: 0,
                work_top: 0,
                work_right: 1920,
                work_bottom: 1040,
                scale: 1.0,
                is_primary: true,
            });
        }
        list
    }

    pub fn get_cursor_pos() -> Option<(i32, i32)> {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt).is_ok() } {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }

    pub fn is_left_mouse_down() -> bool {
        (unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } as u16 & 0x8000) != 0
    }

    pub fn toggle_show_desktop() {
        unsafe {
            if let Ok(tray) = FindWindowW(&HSTRING::from("Shell_TrayWnd"), PCWSTR::null()) {
                if tray.0 != std::ptr::null_mut() {
                    let _ = PostMessageW(tray, WM_COMMAND, WPARAM(407), LPARAM(0));
                    return;
                }
            }
            let inputs = [
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_LWIN,
                            ..Default::default()
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_D,
                            ..Default::default()
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_D,
                            dwFlags: KEYEVENTF_KEYUP,
                            ..Default::default()
                        },
                    },
                },
                INPUT {
                    r#type: INPUT_KEYBOARD,
                    Anonymous: INPUT_0 {
                        ki: KEYBDINPUT {
                            wVk: VK_LWIN,
                            dwFlags: KEYEVENTF_KEYUP,
                            ..Default::default()
                        },
                    },
                },
            ];
            let _ = SendInput(&inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    static MONITOR_MINIMIZED: OnceLock<Mutex<HashMap<String, Vec<isize>>>> = OnceLock::new();

    fn is_window_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        let res = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32).cast::<c_void>(),
                std::mem::size_of::<u32>() as u32,
            )
        };
        res.is_ok() && cloaked != 0
    }

    struct CollectMonitorWindowsCtx {
        target_monitor: String,
        hwnds: Vec<isize>,
    }

    unsafe extern "system" fn collect_monitor_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }
        if is_window_cloaked(hwnd) {
            return BOOL(1);
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if (ex_style & WS_EX_TOOLWINDOW.0 as isize) != 0 {
            return BOOL(1);
        }
        let title = get_window_title(hwnd);
        if title.trim().is_empty() {
            return BOOL(1);
        }
        let cls = get_window_class(hwnd);
        if is_shell_or_desktop_class(&cls) {
            return BOOL(1);
        }
        if let Some(proc_name) = get_process_name_by_hwnd(hwnd) {
            if is_ignored_shell_process(&proc_name) {
                return BOOL(1);
            }
        } else {
            return BOOL(1);
        }

        let ctx = &mut *(lparam.0 as *mut CollectMonitorWindowsCtx);
        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if let Some(mon) = extract_monitor_info(hmon) {
            if mon.name == ctx.target_monitor {
                ctx.hwnds.push(hwnd.0 as isize);
            }
        }
        BOOL(1)
    }

    /// 独立切换指定显示器桌面：最小化该屏可见窗口；若该屏已清空则一键还原刚才最小化的窗口
    pub fn toggle_show_desktop_for_monitor(monitor_name: Option<&str>) {
        let Some(target) = monitor_name.filter(|s| !s.trim().is_empty()) else {
            toggle_show_desktop();
            return;
        };

        let mut ctx = CollectMonitorWindowsCtx {
            target_monitor: target.to_string(),
            hwnds: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(
                Some(collect_monitor_windows_proc),
                LPARAM((&mut ctx as *mut CollectMonitorWindowsCtx) as isize),
            );
        }

        let store = MONITOR_MINIMIZED.get_or_init(|| Mutex::new(HashMap::new()));
        let mut map = store.lock().expect("monitor minimize map poisoned");

        if !ctx.hwnds.is_empty() {
            for &raw in &ctx.hwnds {
                unsafe {
                    let _ = ShowWindow(HWND(raw as *mut c_void), SW_MINIMIZE);
                }
            }
            map.insert(target.to_string(), ctx.hwnds);
        } else if let Some(saved) = map.remove(target) {
            for raw in saved.into_iter().rev() {
                let hwnd = HWND(raw as *mut c_void);
                unsafe {
                    if IsWindow(hwnd).as_bool() && IsIconic(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    }
                }
            }
        }
    }

    pub fn get_monitor_at_point(x: i32, y: i32) -> MonitorInfo {
        let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
        extract_monitor_info(hmon).unwrap_or_else(|| list_monitors().into_iter().next().unwrap())
    }

    pub fn hide_window_immediate(window: &WebviewWindow) {
        if let Ok(raw_hwnd) = window.hwnd() {
            unsafe {
                let _ = ShowWindow(HWND(raw_hwnd.0), SW_HIDE);
            }
        }
    }

    pub fn set_window_rect_physical(window: &WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = HWND(raw_hwnd.0);
        let pw = w.max(1);
        let ph = h.max(1);
        let flags = SWP_NOZORDER | SWP_NOACTIVATE;
        unsafe {
            // 1st SetWindowPos atomically lands on target monitor (triggers WM_DPICHANGED if DPI differs)
            let _ = SetWindowPos(hwnd, None, x, y, pw, ph, flags);
            // 2nd SetWindowPos re-applies exact physical rect under settled monitor DPI
            let _ = SetWindowPos(hwnd, None, x, y, pw, ph, flags);
        }
    }

    pub fn is_cursor_inside_window(window: &WebviewWindow, padding_px: i32) -> bool {
        let Some((cx, cy)) = get_cursor_pos() else {
            return false;
        };
        let Ok(raw_hwnd) = window.hwnd() else {
            return false;
        };
        let mut rect = RECT::default();
        if unsafe { GetWindowRect(HWND(raw_hwnd.0), &mut rect).is_err() } {
            return false;
        }
        cx >= rect.left - padding_px
            && cx <= rect.right + padding_px
            && cy >= rect.top - padding_px
            && cy <= rect.bottom + padding_px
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

    pub fn apply_notification_window_style(window: &WebviewWindow) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = HWND(raw_hwnd.0);
        unsafe {
            let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
            let updated = (ex_style | WS_EX_TOOLWINDOW.0 as isize | WS_EX_NOACTIVATE.0 as isize)
                & !(WS_EX_APPWINDOW.0 as isize);
            if updated != ex_style {
                SetWindowLongPtrW(hwnd, GWL_EXSTYLE, updated);
                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub fn show_window_no_activate(window: &WebviewWindow) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let hwnd = HWND(raw_hwnd.0);
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    pub fn send_windows_native_toast(title: &str, subtitle: &str, body: &str) {
        let full_title = if subtitle.trim().is_empty() || subtitle.trim() == title.trim() {
            title.trim().to_string()
        } else {
            format!("{} · {}", title.trim(), subtitle.trim())
        };
        let full_body = body.trim().to_string();
        thread::spawn(move || {
            let ps_script = r#"
$ErrorActionPreference = 'Stop'
$t = [System.Security.SecurityElement]::Escape($env:SP_TOAST_TITLE)
$b = [System.Security.SecurityElement]::Escape($env:SP_TOAST_BODY)
[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] | Out-Null
[Windows.Data.Xml.Dom.XmlDocument, Windows.Data.Xml.Dom.XmlDocument, ContentType = WindowsRuntime] | Out-Null
$xmlStr = "<toast><visual><binding template='ToastGeneric'><text>$t</text><text>$b</text></binding></visual></toast>"
$xml = New-Object Windows.Data.Xml.Dom.XmlDocument
$xml.LoadXml($xmlStr)
$toast = [Windows.UI.Notifications.ToastNotification]::new($xml)
$appId = '{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\WindowsPowerShell\v1.0\powershell.exe'
[Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier($appId).Show($toast)
"#;
            let _ = Command::new("powershell")
                .creation_flags(CREATE_NO_WINDOW)
                .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", ps_script])
                .env("SP_TOAST_TITLE", full_title)
                .env("SP_TOAST_BODY", full_body)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        });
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

    fn get_process_name_by_hwnd(hwnd: HWND) -> Option<String> {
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

    pub fn get_foreground_process_name() -> Option<String> {
        let hwnd = unsafe { GetForegroundWindow() };
        get_process_name_by_hwnd(hwnd)
    }

    fn get_window_title(hwnd: HWND) -> String {
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if copied > 0 {
            String::from_utf16_lossy(&buf[..copied as usize])
        } else {
            String::new()
        }
    }

    fn is_ignored_shell_process(proc_name: &str) -> bool {
        matches!(
            proc_name,
            "textinputhost.exe"
                | "shellexperiencehost.exe"
                | "searchhost.exe"
                | "startmenuexperiencehost.exe"
                | "lockapp.exe"
                | "applicationframehost.exe"
        )
    }

    struct EnumWindowsCtx {
        seen: HashSet<String>,
        results: Vec<RunningWindowInfo>,
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        if (ex_style & WS_EX_TOOLWINDOW.0 as isize) != 0 {
            return BOOL(1);
        }
        let title = get_window_title(hwnd);
        if title.trim().is_empty() {
            return BOOL(1);
        }
        let cls = get_window_class(hwnd);
        if is_shell_or_desktop_class(&cls) {
            return BOOL(1);
        }
        let Some(proc_name) = get_process_name_by_hwnd(hwnd) else {
            return BOOL(1);
        };
        if is_ignored_shell_process(&proc_name) {
            return BOOL(1);
        }
        let ctx = &mut *(lparam.0 as *mut EnumWindowsCtx);
        if ctx.seen.insert(proc_name.clone()) {
            ctx.results.push(RunningWindowInfo {
                process_name: proc_name,
                window_title: title,
            });
        }
        BOOL(1)
    }

    pub fn list_running_windows() -> Vec<RunningWindowInfo> {
        let mut ctx = EnumWindowsCtx {
            seen: HashSet::new(),
            results: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(
                Some(enum_windows_proc),
                LPARAM((&mut ctx as *mut EnumWindowsCtx) as isize),
            );
        }
        ctx.results
            .sort_by(|a, b| a.window_title.to_lowercase().cmp(&b.window_title.to_lowercase()));
        ctx.results
    }

    fn is_key_down(vk: u16) -> bool {
        unsafe { (GetAsyncKeyState(i32::from(vk)) as u16 & 0x8000) != 0 }
    }

    pub fn capture_window_by_click(timeout_ms: u64) -> Option<RunningWindowInfo> {
        // 先等待触发「点击捕获」按钮时的鼠标左键抬起
        let release_deadline = Instant::now() + Duration::from_millis(800);
        while is_key_down(VK_LBUTTON.0) && Instant::now() < release_deadline {
            thread::sleep(Duration::from_millis(16));
        }
        thread::sleep(Duration::from_millis(80));

        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        while Instant::now() < deadline {
            if is_key_down(VK_ESCAPE.0) || is_key_down(VK_RBUTTON.0) {
                return None;
            }
            if is_key_down(VK_LBUTTON.0) {
                let Some((cx, cy)) = get_cursor_pos() else {
                    return None;
                };
                let hit = unsafe { WindowFromPoint(POINT { x: cx, y: cy }) };
                if hit.0.is_null() {
                    return None;
                }
                let root = unsafe { GetAncestor(hit, GA_ROOT) };
                let target = if root.0.is_null() { hit } else { root };
                if let Some(proc_name) = get_process_name_by_hwnd(target) {
                    let cls = get_window_class(target);
                    if !is_shell_or_desktop_class(&cls) {
                        let title = get_window_title(target);
                        return Some(RunningWindowInfo {
                            window_title: if title.trim().is_empty() {
                                proc_name.clone()
                            } else {
                                title
                            },
                            process_name: proc_name,
                        });
                    }
                }
                return None;
            }
            thread::sleep(Duration::from_millis(20));
        }
        None
    }

    pub fn is_fullscreen_active(target_monitor: &MonitorInfo) -> bool {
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
            win_rect.left <= target_monitor.left + 2
                && win_rect.top <= target_monitor.top + 2
                && win_rect.right >= target_monitor.right - 2
                && win_rect.bottom >= target_monitor.bottom - 2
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

    #[implement(IDropSource)]
    struct NativeDropSource;

    impl IDropSource_Impl for NativeDropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: MODIFIERKEYS_FLAGS,
        ) -> HRESULT {
            if fescapepressed.as_bool() {
                DRAGDROP_S_CANCEL
            } else if (grfkeystate.0 & MK_LBUTTON.0) == 0 {
                DRAGDROP_S_DROP
            } else {
                S_OK
            }
        }

        fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    pub fn start_external_file_drag(
        window: &WebviewWindow,
        paths: &[String],
    ) -> Result<String, String> {
        let valid_paths: Vec<String> = paths
            .iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty() && Path::new(p).exists())
            .collect();
        if valid_paths.is_empty() {
            return Err("没有可拖出的有效文件".to_string());
        }
        if !is_left_mouse_down() {
            return Ok("cancel".to_string());
        }

        let hwnd = window
            .hwnd()
            .map(|h| HWND(h.0))
            .unwrap_or_default();

        unsafe {
            let ole_init = OleInitialize(None);
            let _ = ReleaseCapture();

            struct PidlGuard(Vec<*mut ITEMIDLIST>);
            impl Drop for PidlGuard {
                fn drop(&mut self) {
                    for pidl in self.0.drain(..) {
                        if !pidl.is_null() {
                            unsafe { CoTaskMemFree(Some(pidl.cast())) };
                        }
                    }
                }
            }

            let res: Result<String, String> = (|| {
                let mut full_pidls = PidlGuard(Vec::with_capacity(valid_paths.len()));
                let mut child_pidls: Vec<*const ITEMIDLIST> =
                    Vec::with_capacity(valid_paths.len());
                let mut parent_folder: Option<IShellFolder> = None;

                for p in &valid_paths {
                    let mut full_pidl: *mut ITEMIDLIST = std::ptr::null_mut();
                    SHParseDisplayName(&HSTRING::from(p), None, &mut full_pidl, 0, None)
                        .map_err(|e| format!("解析文件拖放对象失败 ({p}): {e}"))?;
                    full_pidls.0.push(full_pidl);

                    let mut child_pidl: *mut ITEMIDLIST = std::ptr::null_mut();
                    let folder: IShellFolder =
                        SHBindToParent(full_pidl, Some(&mut child_pidl))
                            .map_err(|e| format!("绑定父目录 ShellFolder 失败: {e}"))?;
                    if parent_folder.is_none() {
                        parent_folder = Some(folder);
                    }
                    child_pidls.push(child_pidl.cast_const());
                }

                let folder = parent_folder.ok_or_else(|| "缺少拖放源目录".to_string())?;
                let data_obj: IDataObject = folder
                    .GetUIObjectOf(hwnd, &child_pidls, None)
                    .map_err(|e| format!("创建原生拖放 IDataObject 失败: {e}"))?;
                drop(full_pidls);

                let drop_source: IDropSource = NativeDropSource.into();
                let mut effect = DROPEFFECT_NONE;
                let hr = DoDragDrop(
                    &data_obj,
                    &drop_source,
                    DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
                    &mut effect,
                );

                if hr == DRAGDROP_S_DROP {
                    if (effect.0 & DROPEFFECT_MOVE.0) != 0 {
                        Ok("move".to_string())
                    } else if (effect.0 & DROPEFFECT_COPY.0) != 0 {
                        Ok("copy".to_string())
                    } else if (effect.0 & DROPEFFECT_LINK.0) != 0 {
                        Ok("link".to_string())
                    } else {
                        Ok("drop".to_string())
                    }
                } else {
                    Ok("cancel".to_string())
                }
            })();

            if ole_init.is_ok() {
                OleUninitialize();
            }
            res
        }
    }

    unsafe fn alloc_hglobal_bytes(bytes: &[u8]) -> Result<HGLOBAL, String> {
        let len = bytes.len().max(1);
        let hmem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, len)
            .map_err(|e| format!("分配全局内存失败: {e}"))?;
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            return Err("锁定全局内存失败".to_string());
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr.cast::<u8>(), bytes.len());
        let _ = GlobalUnlock(hmem);
        Ok(hmem)
    }

    unsafe fn read_hglobal_bytes(hmem: HGLOBAL) -> Option<Vec<u8>> {
        if hmem.0.is_null() {
            return None;
        }
        let size = GlobalSize(hmem);
        if size == 0 {
            return Some(Vec::new());
        }
        let ptr = GlobalLock(hmem);
        if ptr.is_null() {
            return None;
        }
        let slice = std::slice::from_raw_parts(ptr.cast::<u8>(), size);
        let out = slice.to_vec();
        let _ = GlobalUnlock(hmem);
        Some(out)
    }

    fn utf16_z_bytes(text: &str) -> Vec<u8> {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let mut bytes = Vec::with_capacity(wide.len() * 2);
        for w in wide {
            bytes.extend_from_slice(&w.to_le_bytes());
        }
        bytes
    }

    fn decode_utf16_bytes(bytes: &[u8]) -> String {
        let mut u16s = Vec::with_capacity(bytes.len() / 2);
        for chunk in bytes.chunks_exact(2) {
            let val = u16::from_le_bytes([chunk[0], chunk[1]]);
            if val == 0 {
                break;
            }
            u16s.push(val);
        }
        String::from_utf16_lossy(&u16s)
    }

    fn build_hdrop_bytes(paths: &[String]) -> Result<Vec<u8>, String> {
        let valid: Vec<String> = paths
            .iter()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty() && Path::new(p).exists())
            .collect();
        if valid.is_empty() {
            return Err("没有有效的本地文件路径".to_string());
        }
        let header_size = std::mem::size_of::<DROPFILES>();
        let mut out = vec![0u8; header_size];
        let dropfiles = DROPFILES {
            pFiles: header_size as u32,
            pt: POINT { x: 0, y: 0 },
            fNC: BOOL(0),
            fWide: BOOL(1),
        };
        unsafe {
            std::ptr::copy_nonoverlapping(
                (&dropfiles as *const DROPFILES).cast::<u8>(),
                out.as_mut_ptr(),
                header_size,
            );
        }
        for p in &valid {
            out.extend_from_slice(&utf16_z_bytes(p));
        }
        out.extend_from_slice(&[0u8, 0u8]);
        Ok(out)
    }

    fn png_bytes_to_dib_bytes(png_bytes: &[u8]) -> Result<Vec<u8>, String> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(png_bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder
            .read_info()
            .map_err(|e| format!("解析 PNG 图片失败: {e}"))?;
        let mut buf = vec![0u8; reader.output_buffer_size()];
        let info = reader
            .next_frame(&mut buf)
            .map_err(|e| format!("读取 PNG 像素失败: {e}"))?;
        let pixels = &buf[..info.buffer_size()];
        let w = info.width as usize;
        let h = info.height as usize;
        if w == 0 || h == 0 {
            return Err("无效的空图片".to_string());
        }

        let header_size = std::mem::size_of::<BITMAPINFOHEADER>();
        let mut out = vec![0u8; header_size + w * h * 4];
        let bih = BITMAPINFOHEADER {
            biSize: header_size as u32,
            biWidth: w as i32,
            biHeight: h as i32, // bottom-up DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            biSizeImage: (w * h * 4) as u32,
            biXPelsPerMeter: 0,
            biYPelsPerMeter: 0,
            biClrUsed: 0,
            biClrImportant: 0,
        };
        unsafe {
            std::ptr::copy_nonoverlapping(
                (&bih as *const BITMAPINFOHEADER).cast::<u8>(),
                out.as_mut_ptr(),
                header_size,
            );
        }

        let dst_pixels = &mut out[header_size..];
        let ch = info.color_type.samples();
        for row in 0..h {
            let src_row = (h - 1) - row;
            for col in 0..w {
                let sidx = (src_row * w + col) * ch;
                let didx = (row * w + col) * 4;
                let (r, g, b, a) = match info.color_type {
                    png::ColorType::Rgba => {
                        (pixels[sidx], pixels[sidx + 1], pixels[sidx + 2], pixels[sidx + 3])
                    }
                    png::ColorType::Rgb => (pixels[sidx], pixels[sidx + 1], pixels[sidx + 2], 255),
                    png::ColorType::GrayscaleAlpha => {
                        let v = pixels[sidx];
                        (v, v, v, pixels[sidx + 1])
                    }
                    png::ColorType::Grayscale => {
                        let v = pixels[sidx];
                        (v, v, v, 255)
                    }
                    _ => return Err("不支持的图片色彩格式".to_string()),
                };
                dst_pixels[didx] = b;
                dst_pixels[didx + 1] = g;
                dst_pixels[didx + 2] = r;
                dst_pixels[didx + 3] = a;
            }
        }
        Ok(out)
    }

    fn dib_bytes_to_png_bytes(dib: &[u8]) -> Option<Vec<u8>> {
        if dib.len() < std::mem::size_of::<BITMAPINFOHEADER>() {
            return None;
        }
        let bih: BITMAPINFOHEADER =
            unsafe { std::ptr::read_unaligned(dib.as_ptr().cast::<BITMAPINFOHEADER>()) };
        let w = bih.biWidth;
        let h_raw = bih.biHeight;
        if w <= 0 || h_raw == 0 || bih.biSize < 40 {
            return None;
        }
        let top_down = h_raw < 0;
        let h = h_raw.unsigned_abs() as usize;
        let w = w as usize;
        let bpp = bih.biBitCount;
        if bpp != 24 && bpp != 32 {
            return None;
        }
        // BI_RGB(0) or BI_BITFIELDS(3)
        if bih.biCompression != 0 && bih.biCompression != 3 {
            return None;
        }
        let extra_masks = if bih.biCompression == 3 && bih.biSize == 40 {
            12usize
        } else {
            0usize
        };
        let pixel_offset = (bih.biSize as usize).saturating_add(extra_masks);
        if pixel_offset >= dib.len() {
            return None;
        }
        let stride = ((w * (bpp as usize) + 31) / 32) * 4;
        if pixel_offset + stride * h > dib.len() {
            return None;
        }
        let src = &dib[pixel_offset..];
        let mut rgba = vec![0u8; w * h * 4];
        for row in 0..h {
            let src_row = if top_down { row } else { (h - 1) - row };
            let row_base = src_row * stride;
            for col in 0..w {
                let s = row_base + col * ((bpp as usize) / 8);
                let d = (row * w + col) * 4;
                rgba[d] = src[s + 2];
                rgba[d + 1] = src[s + 1];
                rgba[d + 2] = src[s];
                rgba[d + 3] = if bpp == 32 {
                    let a = src[s + 3];
                    if a == 0 {
                        255
                    } else {
                        a
                    }
                } else {
                    255
                };
            }
        }
        let mut png_out = Vec::new();
        let mut encoder = png::Encoder::new(&mut png_out, w as u32, h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().ok()?;
        writer.write_image_data(&rgba).ok()?;
        drop(writer);
        Some(png_out)
    }

    struct ClipboardGuard;
    impl Drop for ClipboardGuard {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseClipboard();
            }
        }
    }

    fn open_clipboard_with_retry() -> Result<ClipboardGuard, String> {
        for _ in 0..6 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(ClipboardGuard);
            }
            thread::sleep(Duration::from_millis(12));
        }
        Err("剪贴板正被其他应用占用，请稍后重试".to_string())
    }

    unsafe fn set_clipboard_bytes(format: u32, bytes: &[u8]) -> Result<(), String> {
        let hmem = alloc_hglobal_bytes(bytes)?;
        if SetClipboardData(format, HANDLE_FROM_HGLOBAL(hmem)).is_err() {
            let _ = GlobalFree(hmem);
            return Err("写入系统剪贴板失败".to_string());
        }
        Ok(())
    }

    #[allow(non_snake_case)]
    #[inline]
    fn HANDLE_FROM_HGLOBAL(h: HGLOBAL) -> windows::Win32::Foundation::HANDLE {
        windows::Win32::Foundation::HANDLE(h.0)
    }

    pub fn build_cf_html_bytes(raw_or_fragment: &str) -> Vec<u8> {
        let trimmed = raw_or_fragment.trim_matches('\0').trim();
        let fragment = if let Some(s) = trimmed.find("<!--StartFragment-->") {
            let after = &trimmed[s + "<!--StartFragment-->".len()..];
            after.split("<!--EndFragment-->").next().unwrap_or(after)
        } else {
            trimmed
        };

        let header_placeholder = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
        let prefix = "<html><body>\r\n<!--StartFragment-->";
        let suffix = "<!--EndFragment-->\r\n</body></html>";

        let start_html = header_placeholder.len();
        let start_fragment = start_html + prefix.len();
        let end_fragment = start_fragment + fragment.len();
        let end_html = end_fragment + suffix.len();

        let full = format!(
            "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n{prefix}{fragment}{suffix}\0"
        );
        full.into_bytes()
    }

    pub fn copy_text_to_clipboard(text: &str, html: Option<&str>) -> Result<(), String> {
        let _guard = open_clipboard_with_retry()?;
        unsafe {
            EmptyClipboard().map_err(|e| format!("清空剪贴板失败: {e}"))?;
            let bytes = utf16_z_bytes(text);
            set_clipboard_bytes(CF_UNICODETEXT.0 as u32, &bytes)?;
            if let Some(h) = html.map(str::trim).filter(|s| !s.is_empty()) {
                let html_fmt = RegisterClipboardFormatW(w!("HTML Format"));
                if html_fmt != 0 {
                    let cf_html = build_cf_html_bytes(h);
                    let _ = set_clipboard_bytes(html_fmt, &cf_html);
                }
            }
            Ok(())
        }
    }

    pub fn copy_files_to_clipboard(paths: &[String]) -> Result<(), String> {
        let hdrop_bytes = build_hdrop_bytes(paths)?;
        let _guard = open_clipboard_with_retry()?;
        unsafe {
            EmptyClipboard().map_err(|e| format!("清空剪贴板失败: {e}"))?;
            set_clipboard_bytes(CF_HDROP.0 as u32, &hdrop_bytes)
        }
    }

    pub fn copy_image_to_clipboard(
        png_bytes: &[u8],
        file_path: Option<&str>,
    ) -> Result<(), String> {
        let dib_bytes = png_bytes_to_dib_bytes(png_bytes)?;
        let hdrop_bytes = file_path
            .map(str::trim)
            .filter(|p| !p.is_empty() && Path::new(p).is_file())
            .and_then(|p| build_hdrop_bytes(&[p.to_string()]).ok());

        let _guard = open_clipboard_with_retry()?;
        unsafe {
            EmptyClipboard().map_err(|e| format!("清空剪贴板失败: {e}"))?;
            set_clipboard_bytes(CF_DIB.0 as u32, &dib_bytes)?;
            let png_fmt = RegisterClipboardFormatW(w!("PNG"));
            if png_fmt != 0 {
                let _ = set_clipboard_bytes(png_fmt, png_bytes);
            }
            if let Some(hdrop) = hdrop_bytes {
                let _ = set_clipboard_bytes(CF_HDROP.0 as u32, &hdrop);
            }
        }
        Ok(())
    }

    pub fn read_clipboard_binary() -> Result<RawClipboardData, String> {
        let _guard = open_clipboard_with_retry()?;
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() {
                if let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) {
                    let hdrop = HDROP(handle.0);
                    let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
                    let mut paths = Vec::new();
                    for i in 0..count {
                        let len = DragQueryFileW(hdrop, i, None) as usize;
                        let mut buf = vec![0u16; len + 1];
                        DragQueryFileW(hdrop, i, Some(&mut buf));
                        let s = OsString::from_wide(&buf[..len])
                            .to_string_lossy()
                            .into_owned();
                        if !s.is_empty() {
                            paths.push(s);
                        }
                    }
                    if !paths.is_empty() {
                        return Ok(RawClipboardData {
                            kind: "files".to_string(),
                            text: None,
                            html: None,
                            paths,
                            image_png_bytes: None,
                        });
                    }
                }
            }

            let png_fmt = RegisterClipboardFormatW(w!("PNG"));
            if png_fmt != 0 && IsClipboardFormatAvailable(png_fmt).is_ok() {
                if let Ok(handle) = GetClipboardData(png_fmt) {
                    if let Some(bytes) = read_hglobal_bytes(HGLOBAL(handle.0)) {
                        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                            return Ok(RawClipboardData {
                                kind: "image".to_string(),
                                text: None,
                                html: None,
                                paths: Vec::new(),
                                image_png_bytes: Some(bytes),
                            });
                        }
                    }
                }
            }

            if IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
                if let Ok(handle) = GetClipboardData(CF_DIB.0 as u32) {
                    if let Some(dib_bytes) = read_hglobal_bytes(HGLOBAL(handle.0)) {
                        if let Some(png_bytes) = dib_bytes_to_png_bytes(&dib_bytes) {
                            return Ok(RawClipboardData {
                                kind: "image".to_string(),
                                text: None,
                                html: None,
                                paths: Vec::new(),
                                image_png_bytes: Some(png_bytes),
                            });
                        }
                    }
                }
            }

            if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
                if let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
                    if let Some(bytes) = read_hglobal_bytes(HGLOBAL(handle.0)) {
                        let text = decode_utf16_bytes(&bytes);
                        if !text.trim().is_empty() {
                            let mut html: Option<String> = None;
                            let html_fmt = RegisterClipboardFormatW(w!("HTML Format"));
                            if html_fmt != 0 && IsClipboardFormatAvailable(html_fmt).is_ok() {
                                if let Ok(h_handle) = GetClipboardData(html_fmt) {
                                    if let Some(h_bytes) = read_hglobal_bytes(HGLOBAL(h_handle.0)) {
                                        let h_str = String::from_utf8_lossy(&h_bytes)
                                            .trim_matches('\0')
                                            .trim()
                                            .to_string();
                                        if !h_str.is_empty() {
                                            html = Some(h_str);
                                        }
                                    }
                                }
                            }
                            return Ok(RawClipboardData {
                                kind: "text".to_string(),
                                text: Some(text),
                                html,
                                paths: Vec::new(),
                                image_png_bytes: None,
                            });
                        }
                    }
                }
            }
        }

        Ok(RawClipboardData {
            kind: "empty".to_string(),
            text: None,
            html: None,
            paths: Vec::new(),
            image_png_bytes: None,
        })
    }

    pub fn read_clipboard_payload() -> Result<ClipboardPayload, String> {
        let raw = read_clipboard_binary()?;
        Ok(ClipboardPayload {
            kind: raw.kind,
            text: raw.text,
            html: raw.html,
            paths: raw.paths,
            image_base64: raw.image_png_bytes.map(|b| BASE64.encode(&b)),
        })
    }

    #[implement(IDataObject)]
    struct TextDataObject {
        utf16_bytes: Vec<u8>,
        html_format_id: u16,
        html_bytes: Option<Vec<u8>>,
    }

    impl TextDataObject {
        fn text_format() -> FORMATETC {
            FORMATETC {
                cfFormat: CF_UNICODETEXT.0,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            }
        }

        fn html_format(cf: u16) -> FORMATETC {
            FORMATETC {
                cfFormat: cf,
                ptd: std::ptr::null_mut(),
                dwAspect: DVASPECT_CONTENT.0,
                lindex: -1,
                tymed: TYMED_HGLOBAL.0 as u32,
            }
        }
    }

    impl IDataObject_Impl for TextDataObject_Impl {
        fn GetData(&self, pformatetcin: *const FORMATETC) -> windows::core::Result<STGMEDIUM> {
            unsafe {
                let fmt = &*pformatetcin;
                if fmt.cfFormat == CF_UNICODETEXT.0 && (fmt.tymed & TYMED_HGLOBAL.0 as u32) != 0 {
                    let hmem = alloc_hglobal_bytes(&self.utf16_bytes)
                        .map_err(|_| windows::core::Error::from(DV_E_FORMATETC))?;
                    Ok(STGMEDIUM {
                        tymed: TYMED_HGLOBAL.0 as u32,
                        u: STGMEDIUM_0 { hGlobal: hmem },
                        pUnkForRelease: std::mem::ManuallyDrop::new(None),
                    })
                } else if self.html_format_id != 0
                    && fmt.cfFormat == self.html_format_id
                    && (fmt.tymed & TYMED_HGLOBAL.0 as u32) != 0
                {
                    if let Some(ref html_bytes) = self.html_bytes {
                        let hmem = alloc_hglobal_bytes(html_bytes)
                            .map_err(|_| windows::core::Error::from(DV_E_FORMATETC))?;
                        return Ok(STGMEDIUM {
                            tymed: TYMED_HGLOBAL.0 as u32,
                            u: STGMEDIUM_0 { hGlobal: hmem },
                            pUnkForRelease: std::mem::ManuallyDrop::new(None),
                        });
                    }
                    Err(DV_E_FORMATETC.into())
                } else {
                    Err(DV_E_FORMATETC.into())
                }
            }
        }

        fn GetDataHere(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *mut STGMEDIUM,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn QueryGetData(&self, pformatetc: *const FORMATETC) -> HRESULT {
            unsafe {
                if pformatetc.is_null() {
                    return DV_E_FORMATETC;
                }
                let fmt = &*pformatetc;
                let want_hglobal = (fmt.tymed & TYMED_HGLOBAL.0 as u32) != 0;
                if want_hglobal
                    && (fmt.cfFormat == CF_UNICODETEXT.0
                        || (self.html_format_id != 0
                            && self.html_bytes.is_some()
                            && fmt.cfFormat == self.html_format_id))
                {
                    S_OK
                } else {
                    DV_E_FORMATETC
                }
            }
        }

        fn GetCanonicalFormatEtc(
            &self,
            _pformatectin: *const FORMATETC,
            pformatetcout: *mut FORMATETC,
        ) -> HRESULT {
            unsafe {
                if !pformatetcout.is_null() {
                    (*pformatetcout).ptd = std::ptr::null_mut();
                }
            }
            DATA_S_SAMEFORMATETC
        }

        fn SetData(
            &self,
            _pformatetc: *const FORMATETC,
            _pmedium: *const STGMEDIUM,
            _frelease: BOOL,
        ) -> windows::core::Result<()> {
            Err(E_NOTIMPL.into())
        }

        fn EnumFormatEtc(&self, dwdirection: u32) -> windows::core::Result<IEnumFORMATETC> {
            if dwdirection == DATADIR_GET.0 as u32 {
                if self.html_format_id != 0 && self.html_bytes.is_some() {
                    let fmts = [
                        TextDataObject::html_format(self.html_format_id),
                        TextDataObject::text_format(),
                    ];
                    unsafe { SHCreateStdEnumFmtEtc(&fmts) }
                } else {
                    let fmts = [TextDataObject::text_format()];
                    unsafe { SHCreateStdEnumFmtEtc(&fmts) }
                }
            } else {
                Err(E_NOTIMPL.into())
            }
        }

        fn DAdvise(
            &self,
            _pformatetc: *const FORMATETC,
            _advf: u32,
            _padvsink: Option<&IAdviseSink>,
        ) -> windows::core::Result<u32> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }

        fn DUnadvise(&self, _dwconnection: u32) -> windows::core::Result<()> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }

        fn EnumDAdvise(&self) -> windows::core::Result<IEnumSTATDATA> {
            Err(OLE_E_ADVISENOTSUPPORTED.into())
        }
    }

    pub fn start_external_text_drag(
        _window: &WebviewWindow,
        text: &str,
        html: Option<&str>,
    ) -> Result<String, String> {
        if text.trim().is_empty() {
            return Ok("cancel".to_string());
        }
        if !is_left_mouse_down() {
            return Ok("cancel".to_string());
        }
        unsafe {
            let ole_init = OleInitialize(None);
            let _ = ReleaseCapture();
            let html_fmt = RegisterClipboardFormatW(w!("HTML Format")) as u16;
            let html_bytes = html
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(build_cf_html_bytes);
            let data_obj: IDataObject = TextDataObject {
                utf16_bytes: utf16_z_bytes(text),
                html_format_id: html_fmt,
                html_bytes,
            }
            .into();
            let drop_source: IDropSource = NativeDropSource.into();
            let mut effect = DROPEFFECT_NONE;
            let hr = DoDragDrop(&data_obj, &drop_source, DROPEFFECT_COPY, &mut effect);
            if ole_init.is_ok() {
                OleUninitialize();
            }
            if hr == DRAGDROP_S_DROP {
                Ok("copy".to_string())
            } else {
                Ok("cancel".to_string())
            }
        }
    }

    thread_local! {
        static RICH_DROP_TARGETS: RefCell<HashMap<isize, Vec<(isize, IDropTarget)>>> =
            RefCell::new(HashMap::new());
    }

    unsafe fn get_data_hglobal(data_obj: &IDataObject, cf_format: u16) -> Option<Vec<u8>> {
        let fmt = FORMATETC {
            cfFormat: cf_format,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let mut medium = data_obj.GetData(&fmt).ok()?;
        let out = read_hglobal_bytes(medium.u.hGlobal);
        ReleaseStgMedium(&mut medium);
        out
    }

    unsafe fn has_data_format(data_obj: &IDataObject, cf_format: u16) -> bool {
        let fmt = FORMATETC {
            cfFormat: cf_format,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        data_obj.QueryGetData(&fmt) == S_OK
    }

    fn extract_img_src_from_html(html: &str) -> Option<String> {
        let slice = if let Some(start) = html.find("<!--StartFragment-->") {
            let after = &html[start + "<!--StartFragment-->".len()..];
            after.split("<!--EndFragment-->").next().unwrap_or(after)
        } else {
            html
        };
        let lower = slice.to_ascii_lowercase();
        let mut search_from = 0usize;
        while let Some(rel_idx) = lower[search_from..].find("<img") {
            let tag_start = search_from + rel_idx;
            let rest = &slice[tag_start..];
            let lower_rest = &lower[tag_start..];
            let Some(tag_end) = rest.find('>') else {
                break;
            };
            let tag = &rest[..tag_end];
            let lower_tag = &lower_rest[..tag_end];
            if let Some(src_pos) = lower_tag.find("src=") {
                let val_part = tag[src_pos + 4..].trim_start();
                let raw_val = if let Some(q) = val_part.strip_prefix('"') {
                    q.split('"').next()
                } else if let Some(q) = val_part.strip_prefix('\'') {
                    q.split('\'').next()
                } else {
                    val_part.split_whitespace().next()
                };
                if let Some(v) = raw_val {
                    let unescaped = v.replace("&amp;", "&").trim().to_string();
                    if unescaped.starts_with("http://")
                        || unescaped.starts_with("https://")
                        || unescaped.starts_with("data:image/")
                    {
                        return Some(unescaped);
                    }
                }
            }
            search_from = tag_start + tag_end + 1;
        }
        None
    }

    unsafe fn extract_paths_from_data_object(data_obj: &IDataObject) -> Vec<String> {
        let fmt = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        if let Ok(mut medium) = data_obj.GetData(&fmt) {
            let hdrop = HDROP(medium.u.hGlobal.0);
            let count = DragQueryFileW(hdrop, 0xFFFFFFFF, None);
            let mut paths = Vec::with_capacity(count as usize);
            for i in 0..count {
                let len = DragQueryFileW(hdrop, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                DragQueryFileW(hdrop, i, Some(&mut buf));
                let s = OsString::from_wide(&buf[..len])
                    .to_string_lossy()
                    .into_owned();
                if !s.is_empty() {
                    paths.push(s);
                }
            }
            ReleaseStgMedium(&mut medium);
            if !paths.is_empty() {
                return paths;
            }
        }

        if let Ok(items) = SHCreateShellItemArrayFromDataObject::<_, IShellItemArray>(data_obj) {
            let count = items.GetCount().unwrap_or(0);
            let mut paths = Vec::new();
            for i in 0..count {
                if let Ok(item) = items.GetItemAt(i) {
                    if let Ok(name) = item.GetDisplayName(SIGDN_FILESYSPATH) {
                        let s = OsString::from_wide(name.as_wide())
                            .to_string_lossy()
                            .into_owned();
                        CoTaskMemFree(Some(name.0 as _));
                        if !s.is_empty() {
                            paths.push(s);
                        }
                    }
                }
            }
            return paths;
        }
        Vec::new()
    }

    unsafe fn detect_kind_quick(data_obj: &IDataObject) -> String {
        if has_data_format(data_obj, CF_HDROP.0) {
            return "files".to_string();
        }
        let png_fmt = RegisterClipboardFormatW(w!("PNG")) as u16;
        if (png_fmt != 0 && has_data_format(data_obj, png_fmt)) || has_data_format(data_obj, CF_DIB.0) {
            return "image".to_string();
        }
        let html_fmt = RegisterClipboardFormatW(w!("HTML Format")) as u16;
        if html_fmt != 0 {
            if let Some(bytes) = get_data_hglobal(data_obj, html_fmt) {
                let html = String::from_utf8_lossy(&bytes);
                if extract_img_src_from_html(&html).is_some() {
                    return "image".to_string();
                }
            }
        }
        let url_fmt = RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16;
        if has_data_format(data_obj, CF_UNICODETEXT.0)
            || (url_fmt != 0 && has_data_format(data_obj, url_fmt))
        {
            return "text".to_string();
        }
        // 回退尝试 ShellItemArray
        if !extract_paths_from_data_object(data_obj).is_empty() {
            return "files".to_string();
        }
        String::new()
    }

    #[implement(IDropTarget)]
    struct RichDropTarget {
        root_hwnd: HWND,
        app: AppHandle,
        cached_kind: UnsafeCell<String>,
        active: UnsafeCell<bool>,
    }

    impl RichDropTarget {
        fn client_pos(&self, pt: &POINTL) -> RichDropPosition {
            let mut p = POINT { x: pt.x, y: pt.y };
            unsafe {
                let _ = ScreenToClient(self.root_hwnd, &mut p);
            }
            RichDropPosition {
                x: p.x as f64,
                y: p.y as f64,
            }
        }
    }

    impl IDropTarget_Impl for RichDropTarget_Impl {
        fn DragEnter(
            &self,
            pdataobj: Option<&IDataObject>,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            unsafe {
                let kind = pdataobj
                    .map(|d| detect_kind_quick(d))
                    .unwrap_or_default();
                let valid = !kind.is_empty();
                *self.cached_kind.get() = kind.clone();
                *self.active.get() = valid;
                *pdweffect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
                if valid {
                    let _ = self.app.emit(
                        "drawer:rich-drop",
                        RichDropPayload {
                            event_type: "enter".to_string(),
                            position: self.client_pos(pt),
                            kind,
                            paths: Vec::new(),
                            text: None,
                            html: None,
                            url: None,
                            image_src: None,
                            staged_image_path: None,
                        },
                    );
                }
                Ok(())
            }
        }

        fn DragOver(
            &self,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            unsafe {
                let valid = *self.active.get();
                *pdweffect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
                if valid {
                    let kind = (*self.cached_kind.get()).clone();
                    let _ = self.app.emit(
                        "drawer:rich-drop",
                        RichDropPayload {
                            event_type: "over".to_string(),
                            position: self.client_pos(pt),
                            kind,
                            paths: Vec::new(),
                            text: None,
                            html: None,
                            url: None,
                            image_src: None,
                            staged_image_path: None,
                        },
                    );
                }
                Ok(())
            }
        }

        fn DragLeave(&self) -> windows::core::Result<()> {
            unsafe {
                if *self.active.get() {
                    *self.active.get() = false;
                    let kind = std::mem::take(&mut *self.cached_kind.get());
                    let _ = self.app.emit(
                        "drawer:rich-drop",
                        RichDropPayload {
                            event_type: "leave".to_string(),
                            position: RichDropPosition { x: 0.0, y: 0.0 },
                            kind,
                            paths: Vec::new(),
                            text: None,
                            html: None,
                            url: None,
                            image_src: None,
                            staged_image_path: None,
                        },
                    );
                }
                Ok(())
            }
        }

        fn Drop(
            &self,
            pdataobj: Option<&IDataObject>,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            unsafe {
                let was_active = *self.active.get();
                *self.active.get() = false;
                *self.cached_kind.get() = String::new();
                if !was_active {
                    *pdweffect = DROPEFFECT_NONE;
                    return Ok(());
                }
                let Some(data_obj) = pdataobj else {
                    *pdweffect = DROPEFFECT_NONE;
                    return Ok(());
                };

                let paths = extract_paths_from_data_object(data_obj);
                let mut staged_image_path: Option<String> = None;
                let mut image_src: Option<String> = None;
                let mut url: Option<String> = None;
                let mut text: Option<String> = None;
                let mut html: Option<String> = None;

                if paths.is_empty() {
                    let mut raw_png: Option<Vec<u8>> = None;
                    let png_fmt = RegisterClipboardFormatW(w!("PNG")) as u16;
                    if png_fmt != 0 {
                        if let Some(bytes) = get_data_hglobal(data_obj, png_fmt) {
                            if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                                raw_png = Some(bytes);
                            }
                        }
                    }
                    if raw_png.is_none() {
                        if let Some(dib) = get_data_hglobal(data_obj, CF_DIB.0) {
                            raw_png = dib_bytes_to_png_bytes(&dib);
                        }
                    }
                    if let Some(png_bytes) = raw_png {
                        let ts = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis())
                            .unwrap_or(0);
                        let tmp = std::env::temp_dir().join(format!("sidepocket-drop-{ts}.png"));
                        if std::fs::write(&tmp, &png_bytes).is_ok() {
                            staged_image_path = Some(tmp.to_string_lossy().into_owned());
                        }
                    }
                }

                let html_fmt = RegisterClipboardFormatW(w!("HTML Format")) as u16;
                if html_fmt != 0 {
                    if let Some(bytes) = get_data_hglobal(data_obj, html_fmt) {
                        let raw_html = String::from_utf8_lossy(&bytes)
                            .trim_matches('\0')
                            .trim()
                            .to_string();
                        image_src = extract_img_src_from_html(&raw_html);
                        if !raw_html.is_empty() {
                            html = Some(raw_html);
                        }
                    }
                }

                let url_fmt = RegisterClipboardFormatW(w!("UniformResourceLocatorW")) as u16;
                if url_fmt != 0 {
                    if let Some(bytes) = get_data_hglobal(data_obj, url_fmt) {
                        let u = decode_utf16_bytes(&bytes).trim().to_string();
                        if !u.is_empty() {
                            url = Some(u);
                        }
                    }
                }

                if let Some(bytes) = get_data_hglobal(data_obj, CF_UNICODETEXT.0) {
                    let t = decode_utf16_bytes(&bytes);
                    if !t.trim().is_empty() {
                        text = Some(t);
                    }
                }

                let kind = if !paths.is_empty() {
                    "files"
                } else if staged_image_path.is_some() || image_src.is_some() {
                    "image"
                } else if text.is_some() || url.is_some() {
                    "text"
                } else {
                    ""
                }
                .to_string();

                if kind.is_empty() {
                    *pdweffect = DROPEFFECT_NONE;
                    return Ok(());
                }

                *pdweffect = DROPEFFECT_COPY;
                let _ = self.app.emit(
                    "drawer:rich-drop",
                    RichDropPayload {
                        event_type: "drop".to_string(),
                        position: self.client_pos(pt),
                        kind,
                        paths,
                        text,
                        html,
                        url,
                        image_src,
                        staged_image_path,
                    },
                );
                Ok(())
            }
        }
    }

    pub fn install_rich_drop_target(window: &WebviewWindow, app: &AppHandle) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let root_hwnd = HWND(raw_hwnd.0);
        let root_key = root_hwnd.0 as isize;

        RICH_DROP_TARGETS.with(|cell| {
            let mut map = cell.borrow_mut();
            let existing = map.entry(root_key).or_default();
            // 清理已失效子窗口句柄
            existing.retain(|(child_raw, _)| unsafe {
                IsChild(root_hwnd, HWND(*child_raw as *mut c_void)).as_bool()
            });

            let mut candidate_hwnds: Vec<HWND> = Vec::new();
            unsafe extern "system" fn enum_child_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let list = &mut *(lparam.0 as *mut Vec<HWND>);
                list.push(hwnd);
                BOOL(1)
            }
            unsafe {
                let _ = EnumChildWindows(
                    root_hwnd,
                    Some(enum_child_cb),
                    LPARAM((&mut candidate_hwnds as *mut Vec<HWND>) as isize),
                );
            }

            let mut installed_set: HashSet<isize> =
                existing.iter().map(|(h, _)| *h).collect();

            for child in candidate_hwnds {
                let child_key = child.0 as isize;
                if installed_set.contains(&child_key) {
                    continue;
                }
                let target: IDropTarget = RichDropTarget {
                    root_hwnd,
                    app: app.clone(),
                    cached_kind: UnsafeCell::new(String::new()),
                    active: UnsafeCell::new(false),
                }
                .into();
                unsafe {
                    if RevokeDragDrop(child) != Err(DRAGDROP_E_INVALIDHWND.into())
                        && RegisterDragDrop(child, &target).is_ok()
                    {
                        installed_set.insert(child_key);
                        existing.push((child_key, target));
                    }
                }
            }
        });
    }

    #[implement(IDropTarget)]
    struct HandleWakeDropTarget {
        app: AppHandle,
        active: UnsafeCell<bool>,
    }

    impl IDropTarget_Impl for HandleWakeDropTarget_Impl {
        fn DragEnter(
            &self,
            pdataobj: Option<&IDataObject>,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            _pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            unsafe {
                let valid = pdataobj
                    .map(|d| !detect_kind_quick(d).is_empty())
                    .unwrap_or(false);
                *self.active.get() = valid;
                *pdweffect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
                if valid && !crate::windows::manager::is_handle_dragging() {
                    let app_bg = self.app.clone();
                    thread::spawn(move || {
                        if !crate::windows::manager::is_drawer_open(&app_bg) {
                            crate::windows::manager::open_drawer(&app_bg, true);
                        }
                    });
                }
                Ok(())
            }
        }

        fn DragOver(
            &self,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            _pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            unsafe {
                let valid = *self.active.get();
                *pdweffect = if valid { DROPEFFECT_COPY } else { DROPEFFECT_NONE };
                Ok(())
            }
        }

        fn DragLeave(&self) -> windows::core::Result<()> {
            unsafe {
                *self.active.get() = false;
                Ok(())
            }
        }

        fn Drop(
            &self,
            _pdataobj: Option<&IDataObject>,
            _grfkeystate: MODIFIERKEYS_FLAGS,
            _pt: &POINTL,
            pdweffect: *mut DROPEFFECT,
        ) -> windows::core::Result<()> {
            unsafe {
                *self.active.get() = false;
                *pdweffect = DROPEFFECT_NONE;
                Ok(())
            }
        }
    }

    /// 仅当真实 OLE 拖放（文件、图片、网页内容或文本）进入胶囊时唤醒抽屉，避免浏览器滚动条或框选文本误触发
    pub fn install_handle_drop_wake_target(window: &WebviewWindow, app: &AppHandle) {
        let Ok(raw_hwnd) = window.hwnd() else {
            return;
        };
        let root_hwnd = HWND(raw_hwnd.0);
        let root_key = root_hwnd.0 as isize;

        RICH_DROP_TARGETS.with(|cell| {
            let mut map = cell.borrow_mut();
            let existing = map.entry(root_key).or_default();
            existing.retain(|(hwnd_raw, _)| unsafe {
                IsWindow(HWND(*hwnd_raw as *mut c_void)).as_bool()
            });

            let mut candidate_hwnds: Vec<HWND> = vec![root_hwnd];
            unsafe extern "system" fn enum_child_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
                let list = &mut *(lparam.0 as *mut Vec<HWND>);
                list.push(hwnd);
                BOOL(1)
            }
            unsafe {
                let _ = EnumChildWindows(
                    root_hwnd,
                    Some(enum_child_cb),
                    LPARAM((&mut candidate_hwnds as *mut Vec<HWND>) as isize),
                );
            }

            let mut installed_set: HashSet<isize> =
                existing.iter().map(|(h, _)| *h).collect();

            for hwnd in candidate_hwnds {
                let hwnd_key = hwnd.0 as isize;
                if installed_set.contains(&hwnd_key) {
                    continue;
                }
                let target: IDropTarget = HandleWakeDropTarget {
                    app: app.clone(),
                    active: UnsafeCell::new(false),
                }
                .into();
                unsafe {
                    if RevokeDragDrop(hwnd) != Err(DRAGDROP_E_INVALIDHWND.into())
                        && RegisterDragDrop(hwnd, &target).is_ok()
                    {
                        installed_set.insert(hwnd_key);
                        existing.push((hwnd_key, target));
                    }
                }
            }
        });
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::{ClipboardPayload, MonitorInfo, RawClipboardData, RunningWindowInfo};
    use tauri::{AppHandle, WebviewWindow};

    pub fn list_monitors() -> Vec<MonitorInfo> {
        vec![MonitorInfo {
            name: "DISPLAY1".to_string(),
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
            work_left: 0,
            work_top: 0,
            work_right: 1920,
            work_bottom: 1040,
            scale: 1.0,
            is_primary: true,
        }]
    }

    pub fn get_cursor_pos() -> Option<(i32, i32)> {
        None
    }

    pub fn is_left_mouse_down() -> bool {
        false
    }

    pub fn toggle_show_desktop() {}

    pub fn toggle_show_desktop_for_monitor(_monitor_name: Option<&str>) {}

    pub fn get_monitor_at_point(_x: i32, _y: i32) -> MonitorInfo {
        list_monitors().into_iter().next().unwrap()
    }

    pub fn hide_window_immediate(_window: &WebviewWindow) {}

    pub fn set_window_rect_physical(window: &WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
        let _ = window.set_position(tauri::Position::Physical(tauri::PhysicalPosition::new(x, y)));
        let _ = window.set_size(tauri::Size::Physical(tauri::PhysicalSize::new(
            w.max(1) as u32,
            h.max(1) as u32,
        )));
    }

    pub fn is_cursor_inside_window(_window: &WebviewWindow, _padding_px: i32) -> bool {
        false
    }

    pub fn apply_tool_window_style(_window: &WebviewWindow) {}

    pub fn apply_notification_window_style(_window: &WebviewWindow) {}

    pub fn show_window_no_activate(_window: &WebviewWindow) {}

    pub fn send_windows_native_toast(_title: &str, _subtitle: &str, _body: &str) {}

    pub fn apply_dwm_appearance(
        _window: &WebviewWindow,
        _is_dark: bool,
        _enable_acrylic: bool,
        _rounded_corners: bool,
    ) {
    }

    pub fn get_foreground_process_name() -> Option<String> {
        None
    }

    pub fn list_running_windows() -> Vec<RunningWindowInfo> {
        Vec::new()
    }

    pub fn capture_window_by_click(_timeout_ms: u64) -> Option<RunningWindowInfo> {
        None
    }

    pub fn is_fullscreen_active(_target_monitor: &MonitorInfo) -> bool {
        false
    }

    pub fn is_desktop_foreground() -> bool {
        true
    }

    pub fn start_external_file_drag(
        _window: &WebviewWindow,
        _paths: &[String],
    ) -> Result<String, String> {
        Ok("cancel".to_string())
    }

    pub fn copy_text_to_clipboard(_text: &str, _html: Option<&str>) -> Result<(), String> {
        Err("当前平台暂不支持剪贴板写入".to_string())
    }

    pub fn copy_files_to_clipboard(_paths: &[String]) -> Result<(), String> {
        Err("当前平台暂不支持剪贴板写入".to_string())
    }

    pub fn copy_image_to_clipboard(
        _png_bytes: &[u8],
        _file_path: Option<&str>,
    ) -> Result<(), String> {
        Err("当前平台暂不支持图片剪贴板写入".to_string())
    }

    pub fn read_clipboard_binary() -> Result<RawClipboardData, String> {
        Ok(RawClipboardData {
            kind: "empty".to_string(),
            text: None,
            html: None,
            paths: Vec::new(),
            image_png_bytes: None,
        })
    }

    pub fn read_clipboard_payload() -> Result<ClipboardPayload, String> {
        Ok(ClipboardPayload {
            kind: "empty".to_string(),
            text: None,
            html: None,
            paths: Vec::new(),
            image_base64: None,
        })
    }

    pub fn start_external_text_drag(
        _window: &WebviewWindow,
        _text: &str,
        _html: Option<&str>,
    ) -> Result<String, String> {
        Ok("cancel".to_string())
    }

    pub fn install_rich_drop_target(_window: &WebviewWindow, _app: &AppHandle) {}

    pub fn install_handle_drop_wake_target(_window: &WebviewWindow, _app: &AppHandle) {}
}

pub fn list_monitors() -> Vec<MonitorInfo> {
    imp::list_monitors()
}

pub fn resolve_monitor(preferred: Option<&str>) -> MonitorInfo {
    let monitors = list_monitors();
    if let Some(name) = preferred {
        if let Some(found) = monitors.iter().find(|m| m.name == name) {
            return found.clone();
        }
    }
    monitors
        .iter()
        .find(|m| m.is_primary)
        .cloned()
        .unwrap_or_else(|| monitors.into_iter().next().unwrap())
}

pub fn get_cursor_pos() -> Option<(i32, i32)> {
    imp::get_cursor_pos()
}

pub fn is_left_mouse_down() -> bool {
    imp::is_left_mouse_down()
}

pub fn toggle_show_desktop_for_monitor(monitor_name: Option<&str>) {
    imp::toggle_show_desktop_for_monitor(monitor_name)
}

pub fn get_monitor_at_point(x: i32, y: i32) -> MonitorInfo {
    imp::get_monitor_at_point(x, y)
}

pub fn hide_window_immediate(window: &WebviewWindow) {
    imp::hide_window_immediate(window);
}

pub fn set_window_rect_physical(window: &WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
    imp::set_window_rect_physical(window, x, y, w, h);
}

pub fn is_cursor_inside_window(window: &WebviewWindow, padding_px: i32) -> bool {
    imp::is_cursor_inside_window(window, padding_px)
}

pub fn apply_tool_window_style(window: &WebviewWindow) {
    imp::apply_tool_window_style(window);
}

pub fn apply_notification_window_style(window: &WebviewWindow) {
    imp::apply_notification_window_style(window);
}

pub fn show_window_no_activate(window: &WebviewWindow) {
    imp::show_window_no_activate(window);
}

pub fn send_windows_native_toast(title: &str, subtitle: &str, body: &str) {
    imp::send_windows_native_toast(title, subtitle, body);
}

pub fn apply_dwm_appearance(
    window: &WebviewWindow,
    is_dark: bool,
    enable_acrylic: bool,
    rounded_corners: bool,
) {
    imp::apply_dwm_appearance(window, is_dark, enable_acrylic, rounded_corners);
}

pub fn get_foreground_process_name() -> Option<String> {
    imp::get_foreground_process_name()
}

pub fn list_running_windows() -> Vec<RunningWindowInfo> {
    imp::list_running_windows()
}

pub fn capture_window_by_click(timeout_ms: u64) -> Option<RunningWindowInfo> {
    imp::capture_window_by_click(timeout_ms)
}

pub fn is_fullscreen_active(target_monitor: &MonitorInfo) -> bool {
    imp::is_fullscreen_active(target_monitor)
}

pub fn is_desktop_foreground() -> bool {
    imp::is_desktop_foreground()
}

pub fn start_external_file_drag(
    window: &WebviewWindow,
    paths: &[String],
) -> Result<String, String> {
    imp::start_external_file_drag(window, paths)
}

pub fn copy_text_to_clipboard(text: &str, html: Option<&str>) -> Result<(), String> {
    imp::copy_text_to_clipboard(text, html)
}

pub fn copy_files_to_clipboard(paths: &[String]) -> Result<(), String> {
    imp::copy_files_to_clipboard(paths)
}

pub fn copy_image_to_clipboard(png_bytes: &[u8], file_path: Option<&str>) -> Result<(), String> {
    imp::copy_image_to_clipboard(png_bytes, file_path)
}

pub fn read_clipboard_binary() -> Result<RawClipboardData, String> {
    imp::read_clipboard_binary()
}

pub fn read_clipboard_payload() -> Result<ClipboardPayload, String> {
    imp::read_clipboard_payload()
}

pub fn start_external_text_drag(
    window: &WebviewWindow,
    text: &str,
    html: Option<&str>,
) -> Result<String, String> {
    imp::start_external_text_drag(window, text, html)
}

pub fn install_rich_drop_target(window: &WebviewWindow, app: &tauri::AppHandle) {
    imp::install_rich_drop_target(window, app)
}

pub fn install_handle_drop_wake_target(window: &WebviewWindow, app: &tauri::AppHandle) {
    imp::install_handle_drop_wake_target(window, app)
}

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::imp::build_cf_html_bytes;

    #[test]
    fn test_build_cf_html_bytes_offsets() {
        let bytes = build_cf_html_bytes("<b>你好</b>");
        let s = String::from_utf8(bytes).unwrap();
        assert!(s.starts_with("Version:0.9\r\n"));
        assert!(s.ends_with('\0'));
        let no_nul = s.trim_end_matches('\0');
        let parse_off = |key: &str| -> usize {
            no_nul
                .lines()
                .find_map(|l| l.strip_prefix(key))
                .unwrap()
                .trim()
                .parse()
                .unwrap()
        };
        let sh = parse_off("StartHTML:");
        let eh = parse_off("EndHTML:");
        let sf = parse_off("StartFragment:");
        let ef = parse_off("EndFragment:");
        assert_eq!(&no_nul.as_bytes()[sh..sh + 6], b"<html>");
        assert_eq!(eh, no_nul.len());
        assert_eq!(&no_nul.as_bytes()[sf..ef], "<b>你好</b>".as_bytes());
    }
}
