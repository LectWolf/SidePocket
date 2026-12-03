use tauri::WebviewWindow;

use crate::storage::models::{MonitorDescriptor, RunningWindowInfo};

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
    use super::{MonitorInfo, RunningWindowInfo};
    use std::collections::{HashMap, HashSet};
    use std::ffi::c_void;
    use std::path::Path;
    use std::sync::{Mutex, OnceLock};
    use std::thread;
    use std::time::{Duration, Instant};
    use tauri::WebviewWindow;
    use windows::core::{implement, HRESULT, HSTRING, PCWSTR, PWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, BOOL, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS,
        HWND, LPARAM, POINT, RECT, S_OK, WPARAM,
    };
    use windows::Win32::Graphics::Dwm::{
        DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAKED,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
        DWMWCP_ROUND,
    };
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, HDC, HMONITOR,
        MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize, OleUninitialize, DROPEFFECT,
        DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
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
        IShellFolder, SHBindToParent, SHParseDisplayName, SHQueryUserNotificationState, QUNS_BUSY,
        QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowW, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow,
        GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
        GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, PostMessageW,
        SetWindowLongPtrW, SetWindowPos, ShowWindow, WindowFromPoint, GA_ROOT, GWL_EXSTYLE,
        MONITORINFOF_PRIMARY, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_NOZORDER, SW_HIDE, SW_MINIMIZE, SW_RESTORE, WM_COMMAND, WS_EX_APPWINDOW,
        WS_EX_TOOLWINDOW,
    };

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
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use super::{MonitorInfo, RunningWindowInfo};
    use tauri::WebviewWindow;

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
