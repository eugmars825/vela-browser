use super::ViewportRect;
use std::collections::HashSet;
use std::process::Child;
use vela_core::models::DockMode;
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, RECT};
use windows::Win32::Graphics::Dwm::{
    DWM_WINDOW_CORNER_PREFERENCE, DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::ClientToScreen;
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectBasicProcessIdList,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, OpenProcess,
    PROCESS_INFORMATION, PROCESS_SET_QUOTA, PROCESS_TERMINATE, ResumeThread, STARTF_USESHOWWINDOW,
    STARTUPINFOW, TerminateProcess,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetWindowLongPtrW, GetWindowThreadProcessId,
    IsWindow, SW_HIDE, SW_SHOW, SWP_FRAMECHANGED, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOZORDER,
    SWP_SHOWWINDOW, SetParent, SetWindowLongPtrW, SetWindowPos, ShowWindow, WS_BORDER, WS_CAPTION,
    WS_CHILD, WS_CLIPSIBLINGS, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
    WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE,
};
use windows_core::{BOOL, PCWSTR, PWSTR};

pub fn supports_native_glass() -> bool {
    static SUPPORTS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *SUPPORTS.get_or_init(|| {
        use windows::Win32::System::Registry::{
            HKEY, HKEY_LOCAL_MACHINE, KEY_READ, REG_VALUE_TYPE, RegCloseKey, RegOpenKeyExW,
            RegQueryValueExW,
        };
        use windows_core::HSTRING;
        let mut hkey = HKEY::default();
        let subkey = HSTRING::from(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let open = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, &subkey, None, KEY_READ, &mut hkey) };
        if open.is_err() {
            return false;
        }
        let val_name = HSTRING::from("CurrentBuildNumber");
        let mut buf = [0u16; 32];
        let mut byte_len = (buf.len() * std::mem::size_of::<u16>()) as u32;
        let mut kind = REG_VALUE_TYPE::default();
        let res = unsafe {
            RegQueryValueExW(
                hkey,
                &val_name,
                None,
                Some(&mut kind),
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut byte_len),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if res.is_err() {
            return false;
        }
        let units = (byte_len as usize) / std::mem::size_of::<u16>();
        let s = String::from_utf16_lossy(&buf[..units.min(buf.len())]);
        let build = s.trim_end_matches('\0').trim().parse::<u32>().unwrap_or(0);
        build >= 22621
    })
}

pub fn apply_window_material(hwnd_raw: isize, material: &str, dark: bool) -> bool {
    use windows::Win32::Graphics::Dwm::{
        DWM_SYSTEMBACKDROP_TYPE, DWMSBT_MAINWINDOW, DWMSBT_NONE, DWMSBT_TABBEDWINDOW,
        DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE, DwmExtendFrameIntoClientArea,
    };
    use windows::Win32::UI::Controls::MARGINS;

    apply_dark_titlebar(hwnd_raw, dark);
    let hwnd = HWND(hwnd_raw as *mut _);
    if supports_native_glass() && material != "solid" {
        let margins = MARGINS {
            cxLeftWidth: -1,
            cxRightWidth: -1,
            cyTopHeight: -1,
            cyBottomHeight: -1,
        };
        let backdrop: DWM_SYSTEMBACKDROP_TYPE = match material {
            "mica-alt" => DWMSBT_TABBEDWINDOW,
            "acrylic" => DWMSBT_TRANSIENTWINDOW,
            _ => DWMSBT_MAINWINDOW,
        };
        unsafe {
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const _ as *const _,
                std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
            );
        }
        set_window_bg_color(hwnd_raw, 0, 0, 0);
        true
    } else {
        let backdrop: DWM_SYSTEMBACKDROP_TYPE = DWMSBT_NONE;
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 0,
            cyBottomHeight: 0,
        };
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE,
                &backdrop as *const _ as *const _,
                std::mem::size_of::<DWM_SYSTEMBACKDROP_TYPE>() as u32,
            );
            let _ = DwmExtendFrameIntoClientArea(hwnd, &margins);
        }
        false
    }
}

pub fn apply_dark_titlebar(hwnd_raw: isize, dark: bool) {
    let hwnd = HWND(hwnd_raw as *mut _);
    let val: i32 = if dark { 1 } else { 0 };
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &val as *const _ as *const _,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

pub fn apply_rounded_corners(hwnd_raw: isize) {
    let hwnd = HWND(hwnd_raw as *mut _);
    let pref: DWM_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &pref as *const _ as *const _,
            std::mem::size_of::<DWM_WINDOW_CORNER_PREFERENCE>() as u32,
        );
    }
}

/// Sets the native Win32 window background brush so the 6px inset bezel around
/// web content smoothly reflects the active Space / Light / Dark cardstock palette.
pub fn set_window_bg_color(hwnd_raw: isize, r: u8, g: u8, b: u8) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, InvalidateRect};
    use windows::Win32::UI::WindowsAndMessaging::{GCLP_HBRBACKGROUND, SetClassLongPtrW};
    let hwnd = HWND(hwnd_raw as *mut _);
    let color = COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16));
    unsafe {
        let brush = CreateSolidBrush(color);
        let old = SetClassLongPtrW(hwnd, GCLP_HBRBACKGROUND, brush.0 as isize);
        if old != 0 {
            let _ = DeleteObject(windows::Win32::Graphics::Gdi::HGDIOBJ(old as *mut _));
        }
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

/// Win32 Job Object guaranteeing zero orphan child processes (`firefox.exe`) on close or crash.
pub struct ProcessGuard {
    job: HANDLE,
}

unsafe impl Send for ProcessGuard {}
unsafe impl Sync for ProcessGuard {}

impl ProcessGuard {
    pub fn new() -> Option<Self> {
        unsafe {
            let job = CreateJobObjectW(None, None).ok()?;
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let _ = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const _,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            Some(Self { job })
        }
    }

    #[allow(dead_code)]
    pub fn attach(&self, child: &Child) {
        self.attach_pid(child.id());
    }

    #[allow(dead_code)]
    pub fn attach_pid(&self, pid: u32) {
        unsafe {
            if let Ok(proc_h) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) {
                let _ = AssignProcessToJobObject(self.job, proc_h);
                let _ = CloseHandle(proc_h);
            }
        }
    }

    /// Spawns a process suspended with `SW_HIDE`, assigns it to the Job Object before its first
    /// instruction runs, and resumes it. Prevents any unowned child window from popping up.
    pub fn spawn_hidden_in_job(
        &self,
        exe: &std::path::Path,
        args: &[String],
        extra_env: &[(&str, &str)],
    ) -> Result<u32, String> {
        use std::collections::BTreeMap;
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStrExt;

        let mut env_map: BTreeMap<String, (OsString, OsString)> = BTreeMap::new();
        for (k, v) in std::env::vars_os() {
            let key_upper = k.to_string_lossy().to_ascii_uppercase();
            env_map.insert(key_upper, (k, v));
        }
        for &(k, v) in extra_env {
            env_map.insert(
                k.to_ascii_uppercase(),
                (OsString::from(k), OsString::from(v)),
            );
        }
        let mut env_block: Vec<u16> = Vec::new();
        for (_, (k, v)) in env_map {
            env_block.extend(k.encode_wide());
            env_block.push(b'=' as u16);
            env_block.extend(v.encode_wide());
            env_block.push(0);
        }
        env_block.push(0);

        let app_w: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut cmd_parts = Vec::with_capacity(args.len() + 1);
        cmd_parts.push(quote_windows_arg(&exe.to_string_lossy()));
        for a in args {
            cmd_parts.push(quote_windows_arg(a));
        }
        let cmd_str = cmd_parts.join(" ");
        let mut cmd_w: Vec<u16> = cmd_str.encode_utf16().chain(Some(0)).collect();

        let mut si = STARTUPINFOW::default();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        si.dwFlags = STARTF_USESHOWWINDOW;
        si.wShowWindow = SW_HIDE.0 as u16;
        let mut pi = PROCESS_INFORMATION::default();

        unsafe {
            CreateProcessW(
                PCWSTR(app_w.as_ptr()),
                Some(PWSTR(cmd_w.as_mut_ptr())),
                None,
                None,
                false,
                CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT,
                Some(env_block.as_ptr() as *const _),
                PCWSTR::null(),
                &si,
                &mut pi,
            )
            .map_err(|e| format!("CreateProcessW failed: {e}"))?;

            if let Err(e) = AssignProcessToJobObject(self.job, pi.hProcess) {
                let _ = TerminateProcess(pi.hProcess, 1);
                let _ = CloseHandle(pi.hThread);
                let _ = CloseHandle(pi.hProcess);
                return Err(format!("AssignProcessToJobObject failed: {e}"));
            }
            let _ = ResumeThread(pi.hThread);
            let _ = CloseHandle(pi.hThread);
            let _ = CloseHandle(pi.hProcess);
            Ok(pi.dwProcessId)
        }
    }

    pub fn pids(&self) -> Vec<u32> {
        #[repr(C)]
        struct JobPidList {
            number_of_assigned_processes: u32,
            number_of_process_ids_in_list: u32,
            process_id_list: [usize; 128],
        }
        let mut buf = JobPidList {
            number_of_assigned_processes: 0,
            number_of_process_ids_in_list: 0,
            process_id_list: [0; 128],
        };
        let mut ret_len = 0u32;
        let ok = unsafe {
            QueryInformationJobObject(
                Some(self.job),
                JobObjectBasicProcessIdList,
                &mut buf as *mut _ as *mut _,
                std::mem::size_of::<JobPidList>() as u32,
                Some(&mut ret_len),
            )
            .is_ok()
        };
        if !ok {
            return Vec::new();
        }
        let count = (buf.number_of_process_ids_in_list as usize).min(buf.process_id_list.len());
        buf.process_id_list[..count]
            .iter()
            .copied()
            .filter(|&id| id != 0)
            .map(|id| id as u32)
            .collect()
    }
}

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.job);
        }
    }
}

/// Platform handle for docking a Firefox `MozillaWindowClass` HWND inside Vela's viewport.
#[derive(Default)]
pub struct FirefoxDock {
    hwnd: Option<isize>,
    embedded: bool,
    mode: DockMode,
}

impl FirefoxDock {
    pub fn hwnd(&self) -> Option<isize> {
        self.hwnd
    }

    pub fn is_embedded(&self) -> bool {
        self.embedded
    }

    pub fn reset(&mut self) {
        self.hwnd = None;
        self.embedded = false;
    }

    pub fn try_find_and_attach(
        &mut self,
        root_pids: &[u32],
        parent_hwnd_raw: isize,
        rect: ViewportRect,
        mode: DockMode,
        visible: bool,
    ) -> bool {
        self.mode = mode;
        if let Some(h) = self.hwnd
            && unsafe { IsWindow(Some(HWND(h as *mut _))).as_bool() }
        {
            self.sync_bounds(parent_hwnd_raw, rect, visible);
            return true;
        }
        let all_pids: HashSet<u32> = vela_core::ProcessMemoryInspector::collect_descendants(root_pids)
            .into_iter()
            .collect();
        if all_pids.is_empty() {
            return false;
        }
        let found = find_mozilla_hwnd(&all_pids);
        let Some(ff_hwnd_raw) = found else {
            return false;
        };
        let ff_hwnd = HWND(ff_hwnd_raw as *mut _);
        let parent_hwnd = HWND(parent_hwnd_raw as *mut _);

        unsafe {
            let mut style = GetWindowLongPtrW(ff_hwnd, GWL_STYLE);
            let mut ex = GetWindowLongPtrW(ff_hwnd, GWL_EXSTYLE);
            style &= !(WS_CAPTION.0 as isize
                | WS_THICKFRAME.0 as isize
                | WS_MINIMIZEBOX.0 as isize
                | WS_MAXIMIZEBOX.0 as isize
                | WS_SYSMENU.0 as isize
                | WS_BORDER.0 as isize
                | WS_POPUP.0 as isize
                | WS_VISIBLE.0 as isize);
            ex &= !(WS_EX_APPWINDOW.0 as isize);
            ex |= WS_EX_TOOLWINDOW.0 as isize;

            if mode == DockMode::Embed {
                style |= (WS_CHILD.0 | WS_CLIPSIBLINGS.0) as isize;
                let _ = SetWindowLongPtrW(ff_hwnd, GWL_STYLE, style);
                let _ = SetWindowLongPtrW(ff_hwnd, GWL_EXSTYLE, ex);
                let _ = SetParent(ff_hwnd, Some(parent_hwnd));
                self.embedded = true;
            } else {
                style |= WS_POPUP.0 as isize;
                let _ = SetWindowLongPtrW(ff_hwnd, GWL_STYLE, style);
                let _ = SetWindowLongPtrW(ff_hwnd, GWL_EXSTYLE, ex);
                self.embedded = false;
            }
        }

        self.hwnd = Some(ff_hwnd_raw);
        self.sync_bounds(parent_hwnd_raw, rect, visible);
        true
    }

    pub fn sync_bounds(&self, parent_hwnd_raw: isize, rect: ViewportRect, visible: bool) {
        let Some(ff_hwnd_raw) = self.hwnd else {
            return;
        };
        let ff_hwnd = HWND(ff_hwnd_raw as *mut _);
        unsafe {
            if !IsWindow(Some(ff_hwnd)).as_bool() {
                return;
            }
            let (x, y) = if self.embedded {
                (rect.x, rect.y)
            } else {
                let mut pt = windows::Win32::Foundation::POINT {
                    x: rect.x,
                    y: rect.y,
                };
                let _ = ClientToScreen(HWND(parent_hwnd_raw as *mut _), &mut pt);
                (pt.x, pt.y)
            };
            let w = rect.width.max(50);
            let h = rect.height.max(50);
            let should_show = visible && rect.width > 0 && rect.height > 0;
            let show_flag = if should_show {
                SWP_SHOWWINDOW
            } else {
                SWP_HIDEWINDOW
            };
            let _ = SetWindowPos(
                ff_hwnd,
                None,
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | show_flag,
            );
            let _ = ShowWindow(ff_hwnd, if should_show { SW_SHOW } else { SW_HIDE });
        }
    }

    #[allow(dead_code)]
    pub fn set_visible(&self, visible: bool) {
        if let Some(h) = self.hwnd {
            unsafe {
                let ff_hwnd = HWND(h as *mut _);
                if IsWindow(Some(ff_hwnd)).as_bool() {
                    let _ = ShowWindow(ff_hwnd, if visible { SW_SHOW } else { SW_HIDE });
                }
            }
        }
    }
}

struct EnumCtx {
    pids: HashSet<u32>,
    found: Option<isize>,
}

fn find_mozilla_hwnd(pids: &HashSet<u32>) -> Option<isize> {
    let mut ctx = EnumCtx {
        pids: pids.clone(),
        found: None,
    };
    unsafe extern "system" fn cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let ctx = &mut *(lparam.0 as *mut EnumCtx);
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if !ctx.pids.contains(&pid) {
                return BOOL(1);
            }
            let mut buf = [0u16; 64];
            let len = GetClassNameW(hwnd, &mut buf);
            let cls = String::from_utf16_lossy(&buf[..len as usize]);
            if cls == "MozillaWindowClass" {
                let mut rc = RECT::default();
                if windows::Win32::UI::WindowsAndMessaging::GetWindowRect(hwnd, &mut rc).is_ok()
                    && (rc.right - rc.left) > 50
                {
                    ctx.found = Some(hwnd.0 as isize);
                    return BOOL(0);
                }
            }
            BOOL(1)
        }
    }
    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(&mut ctx as *mut _ as isize));
    }
    ctx.found
}

fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| c == ' ' || c == '\t' || c == '"') {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        match ch {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                backslashes = 0;
                out.push(ch);
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Calls WebView2 `ICoreWebView2_3::TrySuspend` for silent soft-sleeping tabs.
/// Must NOT be called simultaneously with `MemoryUsageLevel::Low` on the same tab.
pub fn webview_try_suspend(webview: &wry::WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use webview2_com::TrySuspendCompletedHandler;
    use windows_core::Interface;
    use wry::WebViewExtWindows;
    let core = webview.webview();
    unsafe {
        if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
            let handler = TrySuspendCompletedHandler::create(Box::new(|_hr, _succeeded| Ok(())));
            let _ = wv3.TrySuspend(&handler);
        }
    }
}

pub fn webview_resume(webview: &wry::WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_3;
    use windows_core::Interface;
    use wry::WebViewExtWindows;
    let core = webview.webview();
    unsafe {
        if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
            let _ = wv3.Resume();
        }
    }
}

pub fn webview_set_low_memory(webview: &wry::WebView, low: bool) {
    use wry::{MemoryUsageLevel, WebViewExtWindows};
    let lvl = if low {
        MemoryUsageLevel::Low
    } else {
        MemoryUsageLevel::Normal
    };
    let _ = webview.set_memory_usage_level(lvl);
}

pub fn webview_browser_pid(webview: &wry::WebView) -> Option<u32> {
    use wry::WebViewExtWindows;
    let core = webview.webview();
    let mut pid = 0u32;
    unsafe {
        if core.BrowserProcessId(&mut pid).is_ok() && pid != 0 {
            Some(pid)
        } else {
            None
        }
    }
}

/// Hot-loads an unpacked Chrome extension folder into the active WebView2 profile
/// and invokes `on_done` only after WebView2 reports completion.
pub fn webview_add_extension_with_cb(
    webview: &wry::WebView,
    folder_path: &str,
    on_done: impl FnOnce(Result<(), String>) + 'static,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::Microsoft::Web::WebView2::Win32::{ICoreWebView2_13, ICoreWebView2Profile7};
    use webview2_com::ProfileAddBrowserExtensionCompletedHandler;
    use windows_core::{HSTRING, Interface};
    use wry::WebViewExtWindows;

    let core = webview.webview();
    let path_log = folder_path.to_string();
    let cb_slot = Rc::new(RefCell::new(Some(on_done)));
    let cb_slot_err = Rc::clone(&cb_slot);
    let sync_res: Result<(), String> = unsafe {
        let res: Result<(), String> = (|| {
            let wv13 = core.cast::<ICoreWebView2_13>().map_err(|e| e.to_string())?;
            let profile = wv13.Profile().map_err(|e| e.to_string())?;
            let p7 = profile
                .cast::<ICoreWebView2Profile7>()
                .map_err(|e| e.to_string())?;
            let hs = HSTRING::from(folder_path);
            let handler =
                ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |hr, _ext| {
                    if let Some(cb) = cb_slot.borrow_mut().take() {
                        match hr {
                            Ok(()) => cb(Ok(())),
                            Err(e) => {
                                eprintln!(
                                    "WebView2 AddBrowserExtension failed for '{path_log}': {e}"
                                );
                                cb(Err(format!("WebView2 rejected extension: {e}")));
                            }
                        }
                    }
                    Ok(())
                }));
            p7.AddBrowserExtension(&hs, &handler)
                .map_err(|e| e.to_string())
        })();
        res
    };
    if let Err(err) = sync_res
        && let Some(cb) = cb_slot_err.borrow_mut().take()
    {
        cb(Err(err));
    }
}

/// Hot-loads an unpacked Chrome extension folder into the active WebView2 profile.
pub fn webview_add_extension(webview: &wry::WebView, folder_path: &str) -> Result<(), String> {
    let path_log = folder_path.to_string();
    webview_add_extension_with_cb(webview, folder_path, move |res| {
        if let Err(e) = res {
            eprintln!("Startup extension load failed for '{path_log}': {e}");
        }
    });
    Ok(())
}

pub fn active_network_adblock_rule_count(blocker: &vela_core::TrackerBlocker) -> usize {
    if blocker.is_enabled() {
        blocker.domain_count()
    } else {
        0
    }
}

pub fn sync_network_adblock_rules(
    blocker: &vela_core::TrackerBlocker,
    on_ready: impl Fn(usize) + Send + Sync + 'static,
) {
    on_ready(active_network_adblock_rule_count(blocker));
}

pub fn apply_wk_content_rules_to_webview(_webview: &wry::WebView, _enabled: bool) {}

/// Registered shield script per tab. `generation` is drawn from a global counter so a
/// completion that arrives after the tab re-registered (or was unregistered and rebuilt)
/// is recognised as stale and its script removed instead of being kept alongside the new one.
struct ShieldRegistration {
    generation: u64,
    script_id: Option<String>,
}

static SHIELD_REGISTRATIONS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, ShieldRegistration>>> =
    std::sync::OnceLock::new();
static SHIELD_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn shield_registrations() -> &'static std::sync::Mutex<std::collections::HashMap<String, ShieldRegistration>> {
    SHIELD_REGISTRATIONS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Replaces the tab's document-start shield script via WebView2
/// `RemoveScriptToExecuteOnDocumentCreated` + `AddScriptToExecuteOnDocumentCreated`.
/// With `reload_after`, the page reloads once the new script is registered.
pub fn webview_set_shield_script(webview: &wry::WebView, tab_id: &str, script: &str, reload_after: bool) {
    use webview2_com::AddScriptToExecuteOnDocumentCreatedCompletedHandler;
    use windows_core::HSTRING;
    use wry::WebViewExtWindows;

    if !super::shield_script_needs_update(tab_id, script) {
        if reload_after {
            let _ = webview.reload();
        }
        return;
    }
    let core = webview.webview();
    let generation = SHIELD_GENERATION.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    let previous = shield_registrations().lock().ok().and_then(|mut g| {
        let reg = g
            .entry(tab_id.to_string())
            .or_insert(ShieldRegistration { generation, script_id: None });
        reg.generation = generation;
        reg.script_id.take()
    });
    if let Some(prev) = previous {
        unsafe {
            let _ = core.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(prev));
        }
    }
    let tab = tab_id.to_string();
    let core_cb = core.clone();
    let handler = AddScriptToExecuteOnDocumentCreatedCompletedHandler::create(Box::new(move |result, id: String| {
        if result.is_ok() && !id.is_empty() {
            // Decide under the lock, call into WebView2 after releasing it.
            let to_remove: Option<String> = match shield_registrations().lock() {
                Ok(mut g) => match g.get_mut(&tab) {
                    Some(reg) if reg.generation == generation => reg.script_id.replace(id),
                    _ => Some(id),
                },
                Err(_) => None,
            };
            if let Some(stale) = to_remove {
                unsafe {
                    let _ = core_cb.RemoveScriptToExecuteOnDocumentCreated(&HSTRING::from(stale));
                }
            }
        }
        if reload_after {
            unsafe {
                let _ = core_cb.Reload();
            }
        }
        Ok(())
    }));
    let js = HSTRING::from(script);
    let added = unsafe { core.AddScriptToExecuteOnDocumentCreated(&js, &handler) };
    if added.is_err() && reload_after {
        let _ = webview.reload();
    }
}

/// Forgets a tab's shield registration (tab closed, hibernated or rebuilt).
pub fn unregister_shield_script(tab_id: &str) {
    super::forget_shield_script(tab_id);
    if let Ok(mut g) = shield_registrations().lock() {
        g.remove(tab_id);
    }
}

/// Captures `Content-Length` / `Content-Encoding` of download-like responses through
/// WebView2 CDP `Network.responseReceived` (no extra requests) because
/// `ICoreWebView2_2::add_WebResourceResponseReceived` does not fire for
/// `Content-Disposition: attachment` download navigations. Only an uncompressed length
/// is trusted; `DownloadOperation.TotalBytesToReceive` is not used because it reflects
/// encoded bytes when the body is compressed.
pub fn webview_attach_download_metadata_handler(webview: &wry::WebView) {
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
        take_pwstr,
    };
    use windows_core::{HSTRING, PWSTR};
    use wry::WebViewExtWindows;

    fn json_header<'a>(headers: &'a serde_json::Map<String, serde_json::Value>, name: &str) -> Option<&'a str> {
        headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .and_then(|(_, v)| v.as_str())
    }

    let core = webview.webview();

    if let Ok(recv) = unsafe { core.GetDevToolsProtocolEventReceiver(&HSTRING::from("Network.responseReceived")) } {
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(|_sender, args| {
            let Some(args) = args else {
                return Ok(());
            };
            let mut json_ptr = PWSTR::null();
            if unsafe { args.ParameterObjectAsJson(&mut json_ptr) }.is_err() || json_ptr.is_null() {
                return Ok(());
            }
            let raw = take_pwstr(json_ptr);
            let Ok(v) = serde_json::from_str::<serde_json::Value>(&raw) else {
                return Ok(());
            };
            let Some(resp) = v.get("response") else {
                return Ok(());
            };
            let Some(url) = resp.get("url").and_then(|u| u.as_str()) else {
                return Ok(());
            };
            if !url.starts_with("http://") && !url.starts_with("https://") {
                return Ok(());
            }
            let Some(headers) = resp.get("headers").and_then(|h| h.as_object()) else {
                return Ok(());
            };
            let ct = json_header(headers, "content-type").unwrap_or("").to_ascii_lowercase();
            let attachment = json_header(headers, "content-disposition")
                .is_some_and(|d| d.to_ascii_lowercase().contains("attachment"));
            let renderable = ["text/", "image/", "font/"].iter().any(|p| ct.starts_with(p))
                || ["javascript", "json", "css", "wasm"].iter().any(|k| ct.contains(k));
            if renderable && !attachment {
                return Ok(());
            }
            let expected = vela_core::downloads::parse_expected_content_length(
                json_header(headers, "content-length"),
                json_header(headers, "content-encoding"),
            );
            super::record_expected_download_bytes(url, expected);
            Ok(())
        }));
        let mut token = 0i64;
        unsafe {
            let _ = recv.add_DevToolsProtocolEventReceived(&handler, &mut token);
        }
    }

    let cdp_done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(|_, _| Ok(())));
    unsafe {
        let _ = core.CallDevToolsProtocolMethod(
            &HSTRING::from("Network.enable"),
            &HSTRING::from("{}"),
            &cdp_done,
        );
    }
}

/// Calls CDP `Network.enable` and invokes `core.Navigate(url)` only after it completes,
/// so fast local HTTP downloads never race response-header capture on a newly built tab.
pub fn webview_enable_network_then_navigate(webview: &wry::WebView, url: &str) {
    use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
    use windows_core::HSTRING;
    use wry::WebViewExtWindows;

    let core = webview.webview();
    let core_nav = core.clone();
    let nav_url = HSTRING::from(url);
    let done = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |_, _| {
        unsafe {
            let _ = core_nav.Navigate(&nav_url);
        }
        Ok(())
    }));
    let started = unsafe {
        core.CallDevToolsProtocolMethod(&HSTRING::from("Network.enable"), &HSTRING::from("{}"), &done)
    };
    if started.is_err() {
        let _ = webview.load_url(url);
    }
}

/// Detects WebView2's silent retry loop on interrupted downloads (for example
/// `SERVER_CONTENT_LENGTH_MISMATCH` after an early TCP close), where WebView2 re-fires
/// `DownloadStarting` with `State == IN_PROGRESS` and a non-zero `InterruptReason`
/// without calling `StateChanged`. Cancels the retry and notifies `on_interrupted`.
pub fn webview_attach_download_interrupt_handler(
    webview: &wry::WebView,
    on_interrupted: impl Fn(String) + 'static,
) {
    use webview2_com::DownloadStartingEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE,
        ICoreWebView2_4,
    };
    use webview2_com::take_pwstr;
    use windows_core::{Interface, PWSTR};
    use wry::WebViewExtWindows;

    let core = webview.webview();
    let Ok(core4) = core.cast::<ICoreWebView2_4>() else {
        return;
    };
    let handler = DownloadStartingEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let Ok(op) = (unsafe { args.DownloadOperation() }) else {
            return Ok(());
        };
        let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
        if unsafe { op.InterruptReason(&mut reason) }.is_err()
            || reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NONE
        {
            return Ok(());
        }
        let mut uri_ptr = PWSTR::null();
        let uri = if unsafe { op.Uri(&mut uri_ptr) }.is_ok() && !uri_ptr.is_null() {
            take_pwstr(uri_ptr)
        } else {
            String::new()
        };
        unsafe {
            let _ = args.SetCancel(true);
            let _ = op.Cancel();
        }
        if !uri.is_empty() {
            on_interrupted(uri);
        }
        Ok(())
    }));
    let mut token = 0i64;
    unsafe {
        let _ = core4.add_DownloadStarting(&handler, &mut token);
    }
}

/// Attaches a navigation error listener on WebView2 `NavigationCompleted`.
/// Ignores benign cancellations (`OPERATION_CANCELED`, `CONNECTION_ABORTED`), HTTP error pages (`UNKNOWN`),
/// and internal schemes (`about:`, `data:`, `vela:`, `blob:`).
pub fn webview_attach_navigation_error_handler(
    webview: &wry::WebView,
    on_fail: impl Fn(String, String) + 'static,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID,
        COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET,
        COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED,
        COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE,
        COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED,
        COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED,
        COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED,
        COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE,
        COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT,
        COREWEBVIEW2_WEB_ERROR_STATUS_UNEXPECTED_ERROR,
        COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN,
        COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED,
        COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED,
    };
    use webview2_com::{NavigationCompletedEventHandler, take_pwstr};
    use windows_core::PWSTR;
    use wry::WebViewExtWindows;

    let core = webview.webview();
    let handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
        let (Some(wv), Some(args)) = (sender, args) else {
            return Ok(());
        };
        let mut ok = BOOL(1);
        let _ = unsafe { args.IsSuccess(&mut ok) };
        if ok.as_bool() {
            return Ok(());
        }
        let mut status = COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED;
        let _ = unsafe { args.WebErrorStatus(&mut status) };
        if status == COREWEBVIEW2_WEB_ERROR_STATUS_UNKNOWN
            || status == COREWEBVIEW2_WEB_ERROR_STATUS_OPERATION_CANCELED
            || status == COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_ABORTED
        {
            return Ok(());
        }
        let mut src_ptr = PWSTR::null();
        let src = if unsafe { wv.Source(&mut src_ptr) }.is_ok() && !src_ptr.is_null() {
            take_pwstr(src_ptr)
        } else {
            String::new()
        };
        let lower = src.trim().to_ascii_lowercase();
        if lower.is_empty()
            || lower.starts_with("about:")
            || lower.starts_with("data:")
            || lower.starts_with("vela:")
            || lower.starts_with("blob:")
        {
            return Ok(());
        }
        let reason = match status {
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_COMMON_NAME_IS_INCORRECT => "SSL certificate common name is invalid.",
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_EXPIRED => "SSL certificate has expired.",
            COREWEBVIEW2_WEB_ERROR_STATUS_CLIENT_CERTIFICATE_CONTAINS_ERRORS => "SSL client certificate contains errors.",
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_REVOKED => "SSL certificate has been revoked.",
            COREWEBVIEW2_WEB_ERROR_STATUS_CERTIFICATE_IS_INVALID => "SSL certificate is invalid.",
            COREWEBVIEW2_WEB_ERROR_STATUS_SERVER_UNREACHABLE => "The server could not be reached.",
            COREWEBVIEW2_WEB_ERROR_STATUS_TIMEOUT => "Request timed out.",
            COREWEBVIEW2_WEB_ERROR_STATUS_ERROR_HTTP_INVALID_SERVER_RESPONSE => "The server returned an invalid response.",
            COREWEBVIEW2_WEB_ERROR_STATUS_CONNECTION_RESET => "The connection was reset.",
            COREWEBVIEW2_WEB_ERROR_STATUS_DISCONNECTED => "No internet connection.",
            COREWEBVIEW2_WEB_ERROR_STATUS_CANNOT_CONNECT => "Could not connect to the server.",
            COREWEBVIEW2_WEB_ERROR_STATUS_HOST_NAME_NOT_RESOLVED => "The server address could not be found (DNS).",
            COREWEBVIEW2_WEB_ERROR_STATUS_REDIRECT_FAILED => "Too many redirects occurred.",
            COREWEBVIEW2_WEB_ERROR_STATUS_UNEXPECTED_ERROR => "Unexpected network error.",
            COREWEBVIEW2_WEB_ERROR_STATUS_VALID_AUTHENTICATION_CREDENTIALS_REQUIRED => "Authentication is required.",
            COREWEBVIEW2_WEB_ERROR_STATUS_VALID_PROXY_AUTHENTICATION_REQUIRED => "Proxy authentication is required.",
            _ => "The page could not be loaded.",
        };
        let html = super::build_nav_error_html(
            &src,
            &format!("{reason} (code {})", status.0),
            "-apple-system,BlinkMacSystemFont,'Segoe UI',sans-serif",
        );
        let html_hs = windows_core::HSTRING::from(html);
        let _ = unsafe { wv.NavigateToString(&html_hs) };
        on_fail(src, format!("WebView2 navigation error ({})", status.0));
        Ok(())
    }));
    unsafe {
        let mut token = 0i64;
        let _ = core.add_NavigationCompleted(&handler, &mut token);
    }
}

pub fn unregister_navigation_error_handler(_webview: &wry::WebView) {}

/// Attaches a native WebView2 `WebResourceRequested` tracker/ad blocker.
pub fn webview_attach_adblock_handler(
    webview: &wry::WebView,
    blocker: std::sync::Arc<vela_core::TrackerBlocker>,
    page_url: std::sync::Arc<std::sync::Mutex<String>>,
    on_blocked: impl Fn() + 'static,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
    use webview2_com::{WebResourceRequestedEventHandler, take_pwstr};
    use windows_core::{HSTRING, PWSTR};
    use wry::WebViewExtWindows;

    let core = webview.webview();
    let env = webview.environment();
    let filter_all = HSTRING::from("*");
    let status_phrase = HSTRING::from("No Content");
    let headers = HSTRING::from("Content-Type: text/plain");

    let handler = WebResourceRequestedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let Ok(req) = (unsafe { args.Request() }) else {
            return Ok(());
        };
        let mut uri_ptr = PWSTR::null();
        if unsafe { req.Uri(&mut uri_ptr) }.is_err() || uri_ptr.is_null() {
            return Ok(());
        }
        let uri = take_pwstr(uri_ptr);
        if !uri.starts_with("http://") && !uri.starts_with("https://") {
            return Ok(());
        }
        let cur_page = page_url.lock().ok().map(|g| g.clone());
        if cur_page.as_deref().is_some_and(|p| p.eq_ignore_ascii_case(&uri)) {
            return Ok(());
        }
        if blocker.should_block(&uri, cur_page.as_deref()) {
            if let Ok(resp) = unsafe {
                env.CreateWebResourceResponse(None, 204, &status_phrase, &headers)
            } {
                unsafe {
                    let _ = args.SetResponse(&resp);
                }
                on_blocked();
            }
        }
        Ok(())
    }));

    unsafe {
        if core
            .AddWebResourceRequestedFilter(&filter_all, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)
            .is_ok()
        {
            let mut token = 0i64;
            let _ = core.add_WebResourceRequested(&handler, &mut token);
        }
    }
}

/// Exports the active WebView2 page directly to a PDF file via `ICoreWebView2_7::PrintToPdf`.
pub fn webview_export_pdf(
    webview: &wry::WebView,
    dest_path: std::path::PathBuf,
    on_done: impl FnOnce(Result<std::path::PathBuf, String>) + 'static,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_7;
    use webview2_com::PrintToPdfCompletedHandler;
    use windows_core::{HSTRING, Interface};
    use wry::WebViewExtWindows;

    let core = webview.webview();
    let Ok(wv7) = core.cast::<ICoreWebView2_7>() else {
        on_done(Err("WebView2 PrintToPdf interface unavailable".to_string()));
        return;
    };
    let cb_slot = Rc::new(RefCell::new(Some(on_done)));
    let cb_slot_err = Rc::clone(&cb_slot);
    let dest_for_cb = dest_path.clone();
    let dest_hs = HSTRING::from(dest_path.to_string_lossy().as_ref());
    let handler = PrintToPdfCompletedHandler::create(Box::new(move |hr, ok| {
        if let Some(cb) = cb_slot.borrow_mut().take() {
            if let Err(e) = hr {
                cb(Err(format!("PrintToPdf failed: {e}")));
            } else if ok {
                cb(Ok(dest_for_cb));
            } else {
                cb(Err("WebView2 PrintToPdf reported failure".to_string()));
            }
        }
        Ok(())
    }));
    if let Err(e) = unsafe { wv7.PrintToPdf(&dest_hs, None, &handler) } {
        if let Some(cb) = cb_slot_err.borrow_mut().take() {
            cb(Err(format!("PrintToPdf invocation failed: {e}")));
        }
    }
}

/// Instant native Win32 UTF-16 clipboard write (zero PowerShell spawn or flash).
pub fn copy_text_native(text: &str) -> bool {
    use windows::Win32::Foundation::GlobalFree;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    let utf16: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let bytes = utf16.len() * std::mem::size_of::<u16>();
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(hmem) as *mut u16;
        if ptr.is_null() {
            let _ = GlobalFree(Some(hmem));
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(utf16.as_ptr(), ptr, utf16.len());
        let _ = GlobalUnlock(hmem);
        let ok = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(hmem.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(hmem));
        }
        let _ = CloseClipboard();
        ok
    }
}

pub fn read_text_native() -> Option<String> {
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    unsafe {
        if OpenClipboard(None).is_err() {
            return None;
        }
        let mut out = None;
        if let Ok(handle) = GetClipboardData(CF_UNICODETEXT) {
            let hmem = windows::Win32::Foundation::HGLOBAL(handle.0);
            let ptr = GlobalLock(hmem) as *const u16;
            if !ptr.is_null() {
                let mut len = 0usize;
                while *ptr.add(len) != 0 && len < 65536 {
                    len += 1;
                }
                let slice = std::slice::from_raw_parts(ptr, len);
                let s = String::from_utf16_lossy(slice);
                if !s.is_empty() {
                    out = Some(s);
                }
                let _ = GlobalUnlock(hmem);
            }
        }
        let _ = CloseClipboard();
        out
    }
}

/// Reads `(is_playing_audio, is_muted)` from WebView2 `ICoreWebView2_8`.
pub fn webview_audio_state(webview: &wry::WebView) -> (bool, bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::Interface;
    use wry::WebViewExtWindows;
    let core = webview.webview();
    unsafe {
        if let Ok(wv8) = core.cast::<ICoreWebView2_8>() {
            let mut playing = BOOL(0);
            let mut muted = BOOL(0);
            let _ = wv8.IsDocumentPlayingAudio(&mut playing);
            let _ = wv8.IsMuted(&mut muted);
            return (playing.as_bool(), muted.as_bool());
        }
    }
    (false, false)
}

/// Sets mute state via WebView2 `ICoreWebView2_8::SetIsMuted`.
pub fn webview_set_muted(webview: &wry::WebView, muted: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use windows_core::Interface;
    use wry::WebViewExtWindows;
    let core = webview.webview();
    unsafe {
        if let Ok(wv8) = core.cast::<ICoreWebView2_8>() {
            let _ = wv8.SetIsMuted(muted);
        }
    }
}

fn format_combo(ctrl: bool, shift: bool, alt: bool, vk: u32) -> Option<String> {
    let key = match vk {
        0x70..=0x7B => format!("F{}", vk - 0x6F),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x25 => "Left".to_string(),
        0x27 => "Right".to_string(),
        0xDC => "\\".to_string(),
        0xBB | 0x6B => "+".to_string(),
        0xBD | 0x6D => "-".to_string(),
        _ => return None,
    };
    let mut parts = Vec::with_capacity(4);
    if ctrl {
        parts.push("Ctrl".to_string());
    }
    if alt {
        parts.push("Alt".to_string());
    }
    if shift {
        parts.push("Shift".to_string());
    }
    parts.push(key);
    Some(parts.join("+"))
}

/// Intercepts keyboard shortcuts even when focus is inside a WebView2 webpage or chrome UI.
pub fn webview_attach_accelerators(
    webview: &wry::WebView,
    fullscreen_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    custom_shortcuts: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    on_shortcut: impl Fn(&str) + 'static,
) {
    use std::sync::atomic::Ordering;
    use webview2_com::AcceleratorKeyPressedEventHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    use wry::WebViewExtWindows;

    let ctrl = webview.controller();
    let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut kind = COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN;
        let mut vk = 0u32;
        unsafe {
            let _ = args.KeyEventKind(&mut kind);
            let _ = args.VirtualKey(&mut vk);
        }
        if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
            && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
        {
            return Ok(());
        }
        let (is_ctrl, is_shift, is_alt) = unsafe {
            (
                (GetKeyState(VK_CONTROL.0 as i32) as u16 & 0x8000) != 0,
                (GetKeyState(VK_SHIFT.0 as i32) as u16 & 0x8000) != 0,
                (GetKeyState(VK_MENU.0 as i32) as u16 & 0x8000) != 0,
            )
        };

        // Esc exits manual/F11 fullscreen only when fullscreen is active.
        if vk == 0x1B && !is_ctrl && !is_alt && !is_shift {
            if fullscreen_flag.load(Ordering::Relaxed) {
                unsafe {
                    let _ = args.SetHandled(true);
                }
                on_shortcut("exit_fullscreen");
            }
            return Ok(());
        }

        // User-remapped shortcuts take precedence over built-in defaults.
        if let Some(combo) = format_combo(is_ctrl, is_shift, is_alt, vk)
            && let Ok(map) = custom_shortcuts.lock()
            && let Some((action, _)) = map
                .iter()
                .find(|(_, v)| v.trim().eq_ignore_ascii_case(&combo))
        {
            let act = action.clone();
            drop(map);
            unsafe {
                let _ = args.SetHandled(true);
            }
            on_shortcut(&act);
            return Ok(());
        }

        let mapped: Option<&str> = if vk == 0x74 && is_ctrl {
            Some("hard_reload") // Ctrl+F5
        } else if vk == 0x74 && !is_alt {
            Some("reload") // F5
        } else if vk == 0x7A && !is_alt {
            Some("toggle_fullscreen") // F11
        } else if vk == 0x7B && !is_alt {
            Some("devtools") // F12
        } else if is_alt && !is_ctrl {
            match vk {
                0x25 => Some("nav_back"),    // Alt+Left
                0x27 => Some("nav_forward"), // Alt+Right
                0x44 => Some("focus_url"),   // Alt+D
                0x4E => Some("open_mini"),   // Alt+N
                _ => None,
            }
        } else if is_ctrl && is_alt {
            match (is_shift, vk) {
                (true, 0x43) => Some("copy_clean_url"),
                (false, 0x43) => Some("copy_url_markdown"),
                (false, 0x4D) => Some("mute_tab"),
                (false, 0x52) => Some("hard_reload"),
                (false, 0x54) => Some("toggle_always_on_top"),
                (_, 0xBB) | (_, 0x6B) => Some("ui_zoom_in"),
                (_, 0xBD) | (_, 0x6D) => Some("ui_zoom_out"),
                (false, 0x30) | (false, 0x60) => Some("ui_zoom_reset"),
                _ => None,
            }
        } else if is_ctrl && !is_alt {
            match (is_shift, vk) {
                (false, 0x4C) => Some("focus_url"),            // Ctrl+L
                (false, 0x4F) => Some("open_file"),            // Ctrl+O
                (false, 0x53) => Some("save_page_as"),         // Ctrl+S
                (false, 0x4E) => Some("new_window"),           // Ctrl+N
                (false, 0x54) => Some("new_tab"),              // Ctrl+T
                (true, 0x54) => Some("reopen_closed"),         // Ctrl+Shift+T
                (true, 0x56) => Some("paste_and_go"),          // Ctrl+Shift+V
                (false, 0x57) => Some("close_tab"),            // Ctrl+W
                (false, 0x4B) => Some("command_bar"),          // Ctrl+K
                (false, 0x46) => Some("open_find"),            // Ctrl+F
                (true, 0x46) => Some("focus_mode"),            // Ctrl+Shift+F
                (false, 0x44) => Some("toggle_bookmark"),      // Ctrl+D
                (false, 0x42) => Some("toggle_sidebar"),       // Ctrl+B
                (false, 0x50) => Some("print_page"),           // Ctrl+P
                (false, 0x52) => Some("reload"),               // Ctrl+R
                (true, 0x52) => Some("reader_mode"),           // Ctrl+Shift+R
                (true, 0x53) => Some("capture_page"),          // Ctrl+Shift+S
                (true, 0x45) => Some("switch_engine"),         // Ctrl+Shift+E
                (true, 0x49) => Some("devtools"),              // Ctrl+Shift+I
                (true, 0x4A) => Some("open_console"),          // Ctrl+Shift+J
                (true, 0x4E) => Some("toggle_notes"),          // Ctrl+Shift+N
                (true, 0x50) => Some("toggle_private_space"),  // Ctrl+Shift+P
                (true, 0x43) => Some("copy_url"),              // Ctrl+Shift+C
                (true, 0xDC) => Some("all_tabs"),              // Ctrl+Shift+\
                (false, 0x09) => Some("tab_next"),             // Ctrl+Tab
                (true, 0x09) => Some("tab_prev"),              // Ctrl+Shift+Tab
                (false, 0x31) => Some("tab_1"),
                (false, 0x32) => Some("tab_2"),
                (false, 0x33) => Some("tab_3"),
                (false, 0x34) => Some("tab_4"),
                (false, 0x35) => Some("tab_5"),
                (false, 0x36) => Some("tab_6"),
                (false, 0x37) => Some("tab_7"),
                (false, 0x38) => Some("tab_8"),
                (false, 0x39) => Some("tab_9"),
                (_, 0xBB) | (_, 0x6B) => Some("zoom_in"),      // Ctrl++ / Numpad+
                (_, 0xBD) | (_, 0x6D) => Some("zoom_out"),     // Ctrl+- / Numpad-
                (false, 0x30) | (false, 0x60) => Some("zoom_reset"), // Ctrl+0
                _ => None,
            }
        } else {
            None
        };

        if let Some(cmd) = mapped {
            unsafe {
                let _ = args.SetHandled(true);
            }
            on_shortcut(cmd);
        }
        Ok(())
    }));
    unsafe {
        let mut token = 0i64;
        let _ = ctrl.add_AcceleratorKeyPressed(&handler, &mut token);
    }
}

/// Opens native Chromium DevTools window for the given WebView2 instance.
pub fn webview_open_devtools(webview: &wry::WebView) {
    use wry::WebViewExtWindows;
    unsafe {
        let _ = webview.webview().OpenDevToolsWindow();
    }
}

/// Tracks HTML5 fullscreen transitions (`video`, `document.documentElement.requestFullscreen`).
pub fn webview_attach_fullscreen_handler(
    webview: &wry::WebView,
    on_change: impl Fn(bool) + 'static,
) {
    use webview2_com::ContainsFullScreenElementChangedEventHandler;
    use wry::WebViewExtWindows;
    let core = webview.webview();
    let handler = ContainsFullScreenElementChangedEventHandler::create(Box::new(
        move |sender, _args| {
            if let Some(wv) = sender {
                let mut fs = BOOL(0);
                unsafe {
                    let _ = wv.ContainsFullScreenElement(&mut fs);
                }
                on_change(fs.as_bool());
            }
            Ok(())
        },
    ));
    unsafe {
        let mut token = 0i64;
        let _ = core.add_ContainsFullScreenElementChanged(&handler, &mut token);
    }
}

/// Opens WebView2's native Print / Save as PDF dialog (`Ctrl+P`).
pub fn webview_print(webview: &wry::WebView) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER, ICoreWebView2_16,
    };
    use windows_core::Interface;
    use wry::WebViewExtWindows;
    let core = webview.webview();
    let shown = unsafe {
        if let Ok(wv16) = core.cast::<ICoreWebView2_16>() {
            wv16.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER)
                .is_ok()
        } else {
            false
        }
    };
    if !shown {
        let _ = webview.evaluate_script("window.print()");
    }
}

/// Adds Vela-native items to WebView2's right-click webpage context menu.
pub fn webview_attach_context_menu(
    webview: &wry::WebView,
    spaces: Vec<(String, String)>,
    firefox_available: bool,
    on_action: impl Fn(super::ContextMenuAction) + Clone + 'static,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
        COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR, ICoreWebView2_11,
        ICoreWebView2Environment9,
    };
    use webview2_com::{ContextMenuRequestedEventHandler, CustomItemSelectedEventHandler, take_pwstr};
    use windows_core::{HSTRING, Interface, PWSTR};
    use wry::WebViewExtWindows;

    let core = webview.webview();
    let Ok(wv11) = core.cast::<ICoreWebView2_11>() else {
        return;
    };
    let Ok(env9) = webview.environment().cast::<ICoreWebView2Environment9>() else {
        return;
    };

    let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let (target, items) = unsafe {
            let Ok(t) = args.ContextMenuTarget() else {
                return Ok(());
            };
            let Ok(m) = args.MenuItems() else {
                return Ok(());
            };
            (t, m)
        };

        let mut has_link = BOOL(0);
        let mut has_sel = BOOL(0);
        let mut link_ptr = PWSTR::null();
        let mut sel_ptr = PWSTR::null();
        let mut page_ptr = PWSTR::null();
        unsafe {
            let _ = target.HasLinkUri(&mut has_link);
            let _ = target.HasSelection(&mut has_sel);
            if has_link.as_bool() {
                let _ = target.LinkUri(&mut link_ptr);
            }
            if has_sel.as_bool() {
                let _ = target.SelectionText(&mut sel_ptr);
            }
            let _ = target.PageUri(&mut page_ptr);
        }
        let link_uri = if !link_ptr.is_null() {
            take_pwstr(link_ptr)
        } else {
            String::new()
        };
        let sel_text = if !sel_ptr.is_null() {
            take_pwstr(sel_ptr)
        } else {
            String::new()
        };
        let page_uri = if !page_ptr.is_null() {
            take_pwstr(page_ptr)
        } else {
            String::new()
        };

        let mut insert_idx = 0u32;
        let is_http_link = has_link.as_bool()
            && (link_uri.starts_with("http://") || link_uri.starts_with("https://"));

        let push_cmd = |idx: &mut u32,
                        label: &str,
                        action: super::ContextMenuAction,
                        cb: &(dyn Fn(super::ContextMenuAction) + 'static)| {
            let _ = cb;
            unsafe {
                if let Ok(item) = env9.CreateContextMenuItem(
                    &HSTRING::from(label),
                    None::<&windows::Win32::System::Com::IStream>,
                    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                ) {
                    let on_act = on_action.clone();
                    let act = action;
                    let sel_h = CustomItemSelectedEventHandler::create(Box::new(move |_, _| {
                        on_act(act.clone());
                        Ok(())
                    }));
                    let mut tk = 0i64;
                    let _ = item.add_CustomItemSelected(&sel_h, &mut tk);
                    if items.InsertValueAtIndex(*idx, &item).is_ok() {
                        *idx += 1;
                    }
                }
            }
        };

        if is_http_link {
            let noop = |_a: super::ContextMenuAction| {};
            if firefox_available {
                push_cmd(
                    &mut insert_idx,
                    "Vela: Open Link in Firefox Core",
                    super::ContextMenuAction::OpenLinkInFirefox(link_uri.clone()),
                    &noop,
                );
            }
            push_cmd(
                &mut insert_idx,
                "Vela: Open Link in Split View",
                super::ContextMenuAction::OpenLinkInSplit(link_uri.clone()),
                &noop,
            );
            push_cmd(
                &mut insert_idx,
                "Vela: Peek Preview",
                super::ContextMenuAction::OpenLinkInPeek(link_uri.clone()),
                &noop,
            );
            push_cmd(
                &mut insert_idx,
                "Vela: Copy Clean Link",
                super::ContextMenuAction::CopyCleanLink(link_uri.clone()),
                &noop,
            );
            for (sp_id, sp_name) in spaces.iter().take(2) {
                push_cmd(
                    &mut insert_idx,
                    &format!("Vela: Open in {sp_name}"),
                    super::ContextMenuAction::OpenLinkInSpace {
                        url: link_uri.clone(),
                        space_id: sp_id.clone(),
                    },
                    &noop,
                );
            }
        }

        if has_sel.as_bool() && !sel_text.trim().is_empty() {
            let noop = |_a: super::ContextMenuAction| {};
            push_cmd(
                &mut insert_idx,
                "Vela: Clip Selection to Encrypted Note",
                super::ContextMenuAction::ClipSelectionToNote {
                    selection: sel_text.chars().take(3000).collect(),
                    page_url: page_uri,
                },
                &noop,
            );
        }

        if insert_idx > 0 {
            unsafe {
                if let Ok(sep) = env9.CreateContextMenuItem(
                    &HSTRING::from(""),
                    None::<&windows::Win32::System::Com::IStream>,
                    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR,
                ) {
                    let _ = items.InsertValueAtIndex(insert_idx, &sep);
                }
            }
        }
        Ok(())
    }));

    unsafe {
        let mut token = 0i64;
        let _ = wv11.add_ContextMenuRequested(&handler, &mut token);
    }
}

fn reg_set_sz(subkey: &str, name: Option<&str>, value: &str) -> Result<(), String> {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ, RegCloseKey,
        RegCreateKeyExW, RegSetValueExW,
    };
    use windows_core::HSTRING;
    let sk = HSTRING::from(subkey);
    let mut hkey = HKEY::default();
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &sk,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
    };
    if status.is_err() {
        return Err(format!("RegCreateKeyExW failed for {subkey}: {status:?}"));
    }
    let val_w: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    let bytes = unsafe {
        std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * std::mem::size_of::<u16>())
    };
    let name_hs = name.map(HSTRING::from);
    let res = unsafe {
        RegSetValueExW(
            hkey,
            name_hs.as_ref().map(|h| PCWSTR(h.as_ptr())).unwrap_or(PCWSTR::null()),
            None,
            REG_SZ,
            Some(bytes),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if res.is_err() {
        return Err(format!("RegSetValueExW failed for {subkey}: {res:?}"));
    }
    Ok(())
}

/// Registers Vela Browser under HKCU (zero UAC admin prompt) so Windows lists it
/// in Default Apps for http, https, .html, and .htm links.
pub fn register_default_browser(
    exe_path: &std::path::Path,
    open_os_settings: bool,
) -> Result<String, String> {
    let exe_str = exe_path.to_string_lossy();
    let cmd = format!("\"{exe_str}\" \"%1\"");
    let cap_key = r"Software\Clients\StartMenuInternet\VelaBrowser\Capabilities";
    reg_set_sz(r"Software\Clients\StartMenuInternet\VelaBrowser", None, "Vela Browser")?;
    reg_set_sz(cap_key, Some("ApplicationName"), "Vela Browser")?;
    reg_set_sz(
        cap_key,
        Some("ApplicationDescription"),
        "Dual-core Chrome + Firefox desktop browser with low RAM governor.",
    )?;
    reg_set_sz(&format!(r"{cap_key}\URLAssociations"), Some("http"), "VelaBrowserURL")?;
    reg_set_sz(&format!(r"{cap_key}\URLAssociations"), Some("https"), "VelaBrowserURL")?;
    reg_set_sz(&format!(r"{cap_key}\FileAssociations"), Some(".html"), "VelaBrowserHTML")?;
    reg_set_sz(&format!(r"{cap_key}\FileAssociations"), Some(".htm"), "VelaBrowserHTML")?;
    reg_set_sz(r"Software\RegisteredApplications", Some("VelaBrowser"), cap_key)?;
    reg_set_sz(r"Software\Classes\VelaBrowserURL\shell\open\command", None, &cmd)?;
    reg_set_sz(r"Software\Classes\VelaBrowserHTML\shell\open\command", None, &cmd)?;

    if open_os_settings {
        let _ = std::process::Command::new("explorer.exe")
            .arg("ms-settings:defaultapps")
            .spawn();
    }
    Ok("Registered Vela Browser in Windows Default Apps".to_string())
}

pub fn is_default_browser_registered() -> bool {
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW,
        RegOpenKeyExW,
    };
    use windows_core::HSTRING;
    let mut hkey = HKEY::default();
    let sk = HSTRING::from(r"Software\RegisteredApplications");
    let open = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &sk, None, KEY_READ, &mut hkey) };
    if open.is_err() {
        return false;
    }
    let val_name = HSTRING::from("VelaBrowser");
    let mut size = 0u32;
    let st = unsafe { RegGetValueW(hkey, None, &val_name, RRF_RT_REG_SZ, None, None, Some(&mut size)) };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    st.is_ok() && size > 0
}

pub fn focus_window_native(hwnd_raw: isize) {
    use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_RESTORE, SetForegroundWindow};
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

/// Shows an owned popup window without stealing keyboard focus or floating above other apps.
pub fn show_window_no_activate(hwnd_raw: isize, x: i32, y: i32, w: i32, h: i32) {
    use windows::Win32::UI::WindowsAndMessaging::{HWND_TOP, SW_SHOWNOACTIVATE};
    let hwnd = HWND(hwnd_raw as *mut _);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOP),
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

pub fn hide_window_native(hwnd_raw: isize) {
    if hwnd_raw == 0 {
        return;
    }
    unsafe {
        let _ = ShowWindow(HWND(hwnd_raw as *mut _), SW_HIDE);
    }
}

/// Assigns an owner HWND so an unactivated popup stays above Vela without covering other apps.
pub fn set_window_owner(child_hwnd_raw: isize, owner_hwnd_raw: isize) {
    use windows::Win32::UI::WindowsAndMessaging::GWLP_HWNDPARENT;
    if child_hwnd_raw == 0 || owner_hwnd_raw == 0 {
        return;
    }
    unsafe {
        let _ = SetWindowLongPtrW(HWND(child_hwnd_raw as *mut _), GWLP_HWNDPARENT, owner_hwnd_raw);
    }
}

pub fn is_window_foreground(hwnd_raw: isize) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    if hwnd_raw == 0 {
        return false;
    }
    unsafe { GetForegroundWindow() == HWND(hwnd_raw as *mut _) }
}

/// Enforces saved per-origin site permissions (`camera`, `microphone`, `geolocation`, `notifications`, `clipboard`).
pub fn webview_attach_permission_handler(
    webview: &wry::WebView,
    perms: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<(String, String), String>>>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_PERMISSION_KIND_CAMERA, COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ,
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION, COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
        COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION, COREWEBVIEW2_PERMISSION_STATE_ALLOW,
        COREWEBVIEW2_PERMISSION_STATE_DEFAULT, COREWEBVIEW2_PERMISSION_STATE_DENY,
    };
    use webview2_com::{PermissionRequestedEventHandler, take_pwstr};
    use windows_core::PWSTR;
    use wry::WebViewExtWindows;

    let core = webview.webview();
    let handler = PermissionRequestedEventHandler::create(Box::new(move |_sender, args| {
        let Some(args) = args else {
            return Ok(());
        };
        let mut uri_ptr = PWSTR::null();
        let mut kind = COREWEBVIEW2_PERMISSION_KIND_UNKNOWN_PERMISSION;
        unsafe {
            let _ = args.Uri(&mut uri_ptr);
            let _ = args.PermissionKind(&mut kind);
        }
        let uri = if !uri_ptr.is_null() {
            take_pwstr(uri_ptr)
        } else {
            String::new()
        };
        let perm_name = match kind {
            COREWEBVIEW2_PERMISSION_KIND_CAMERA => "camera",
            COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => "microphone",
            COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => "geolocation",
            COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => "notifications",
            COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => "clipboard",
            _ => return Ok(()),
        };
        let host = vela_core::adblock::normalize_host(&uri);
        if let Ok(map) = perms.lock()
            && let Some(setting) = map.get(&(host, perm_name.to_string()))
        {
            let state = match setting.as_str() {
                "allow" => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                "deny" => COREWEBVIEW2_PERMISSION_STATE_DENY,
                _ => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
            };
            unsafe {
                let _ = args.SetState(state);
            }
        }
        Ok(())
    }));
    unsafe {
        let mut token = 0i64;
        let _ = core.add_PermissionRequested(&handler, &mut token);
    }
}

/// Captures a PNG screenshot of a WebView2 page into `dest_path` using `CapturePreview` + `IStream`.
pub fn webview_capture_png(
    webview: &wry::WebView,
    dest_path: std::path::PathBuf,
    on_done: impl FnOnce(Result<std::path::PathBuf, String>) + 'static,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::Com::StructuredStorage::{
        CreateStreamOnHGlobal, GetHGlobalFromStream,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use wry::WebViewExtWindows;

    let stream = match unsafe { CreateStreamOnHGlobal(HGLOBAL::default(), true) } {
        Ok(s) => s,
        Err(e) => {
            on_done(Err(format!("CreateStreamOnHGlobal failed: {e}")));
            return;
        }
    };
    let stream_cb = stream.clone();
    let cb_slot = Rc::new(RefCell::new(Some(on_done)));
    let cb_slot_err = Rc::clone(&cb_slot);
    let handler = CapturePreviewCompletedHandler::create(Box::new(move |hr| {
        let Some(cb) = cb_slot.borrow_mut().take() else {
            return Ok(());
        };
        if let Err(e) = hr {
            cb(Err(format!("CapturePreview failed: {e}")));
            return Ok(());
        }
        let result: Result<std::path::PathBuf, String> = (|| {
            let hglobal = unsafe { GetHGlobalFromStream(&stream_cb) }
                .map_err(|e| format!("GetHGlobalFromStream failed: {e}"))?;
            let sz = unsafe { GlobalSize(hglobal) };
            if sz == 0 {
                return Err("Captured PNG buffer was empty".to_string());
            }
            let ptr = unsafe { GlobalLock(hglobal) } as *const u8;
            if ptr.is_null() {
                return Err("GlobalLock failed".to_string());
            }
            let bytes = unsafe { std::slice::from_raw_parts(ptr, sz) }.to_vec();
            let _ = unsafe { GlobalUnlock(hglobal) };
            if let Some(parent) = dest_path.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::write(&dest_path, &bytes)
                .map_err(|e| format!("Failed writing capture PNG: {e}"))?;
            Ok(dest_path)
        })();
        cb(result);
        Ok(())
    }));

    let core = webview.webview();
    if let Err(e) = unsafe {
        core.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
            &stream,
            &handler,
        )
    } {
        // Handler won't fire if synchronous invocation fails.
        if let Some(cb) = cb_slot_err.borrow_mut().take() {
            cb(Err(format!("CapturePreview invocation failed: {e}")));
        }
    }
}

pub fn pick_path_native(folder: bool, title: &str) -> Option<String> {
    let esc = title.replace('\'', "''");
    let script = if folder {
        format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; $d.Description = '{esc}'; if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.SelectedPath }}"
        )
    } else {
        format!(
            "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = '{esc}'; if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.FileName }}"
        )
    };
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn save_path_native(
    default_name: &str,
    default_dir: Option<&std::path::Path>,
    title: &str,
) -> Option<String> {
    let esc_title = title.replace('\'', "''");
    let esc_name = default_name.replace('\'', "''");
    let dir_clause = if let Some(d) = default_dir {
        let esc_dir = d.to_string_lossy().replace('\'', "''");
        format!("$d.InitialDirectory = '{esc_dir}'; ")
    } else {
        String::new()
    };
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.SaveFileDialog; $d.Title = '{esc_title}'; $d.FileName = '{esc_name}'; {dir_clause}if ($d.ShowDialog() -eq 'OK') {{ Write-Output $d.FileName }}"
    );
    let out = std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn copy_image_file_native(path: &std::path::Path) -> bool {
    let esc = path.to_string_lossy().replace('\'', "''");
    let script = format!(
        "Add-Type -AssemblyName System.Windows.Forms,System.Drawing; $img = [System.Drawing.Image]::FromFile('{esc}'); [System.Windows.Forms.Clipboard]::SetImage($img); $img.Dispose()"
    );
    std::process::Command::new("powershell")
        .args(["-NoProfile", "-STA", "-Command", &script])
        .status()
        .is_ok_and(|s| s.success())
}

pub fn open_external_url(url: &str) -> bool {
    std::process::Command::new("rundll32")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn()
        .is_ok()
}

fn reg_read_sz(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    use windows::Win32::System::Registry::{
        HKEY, KEY_READ, RRF_RT_REG_SZ, RegCloseKey, RegGetValueW, RegOpenKeyExW,
    };
    use windows_core::HSTRING;
    let mut hkey = HKEY::default();
    let sk = HSTRING::from(subkey);
    let open = unsafe { RegOpenKeyExW(root, &sk, None, KEY_READ, &mut hkey) };
    if open.is_err() {
        return None;
    }
    let vn = HSTRING::from(value_name);
    let mut buf = [0u16; 512];
    let mut size = (buf.len() * std::mem::size_of::<u16>()) as u32;
    let st = unsafe {
        RegGetValueW(
            hkey,
            None,
            &vn,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        )
    };
    unsafe {
        let _ = RegCloseKey(hkey);
    }
    if st.is_err() || size == 0 {
        return None;
    }
    let units = (size as usize / std::mem::size_of::<u16>()).min(buf.len());
    let s = String::from_utf16_lossy(&buf[..units]);
    let trimmed = s.trim_end_matches('\0').trim().to_string();
    if trimmed.is_empty() { None } else { Some(trimmed) }
}

/// Probes the registered EdgeWebView2 runtime before creating any WebView.
/// If the registered version folder is missing or damaged (e.g. interrupted Edge auto-update),
/// automatically falls back to the highest healthy sibling folder via
/// `WEBVIEW2_BROWSER_EXECUTABLE_FOLDER` (must be called single-threaded at startup).
pub fn ensure_healthy_webview2_runtime() -> Result<Option<std::path::PathBuf>, String> {
    use std::path::{Path, PathBuf};
    use vela_core::{is_healthy_webview2_dir, select_healthy_webview2_folder};
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    if let Ok(explicit) = std::env::var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER") {
        let p = PathBuf::from(explicit.trim());
        if !p.as_os_str().is_empty() && is_healthy_webview2_dir(&p) {
            return Ok(Some(p));
        }
    }

    const CLIENT_SUBKEY_WOW64: &str =
        r"SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    const CLIENT_SUBKEY_USER: &str =
        r"SOFTWARE\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

    let pv = reg_read_sz(HKEY_LOCAL_MACHINE, CLIENT_SUBKEY_WOW64, "pv")
        .or_else(|| reg_read_sz(HKEY_CURRENT_USER, CLIENT_SUBKEY_USER, "pv"));
    let reg_loc = reg_read_sz(HKEY_LOCAL_MACHINE, CLIENT_SUBKEY_WOW64, "location")
        .or_else(|| reg_read_sz(HKEY_CURRENT_USER, CLIENT_SUBKEY_USER, "location"));

    let mut base_dirs: Vec<PathBuf> = Vec::new();
    if let Some(loc) = reg_loc {
        base_dirs.push(PathBuf::from(loc));
    }
    base_dirs.push(PathBuf::from(r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application"));
    base_dirs.push(PathBuf::from(r"C:\Program Files\Microsoft\EdgeWebView\Application"));
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        base_dirs.push(Path::new(&local).join(r"Microsoft\EdgeWebView\Application"));
    }

    // Deduplicate while preserving priority order.
    let mut seen = std::collections::HashSet::new();
    base_dirs.retain(|d| seen.insert(d.to_string_lossy().to_ascii_lowercase()));

    if let Some(ref ver) = pv {
        if base_dirs.iter().any(|d| is_healthy_webview2_dir(&d.join(ver))) {
            return Ok(None);
        }
    }

    for base in &base_dirs {
        if let Some(healthy) = select_healthy_webview2_folder(base, pv.as_deref()) {
            eprintln!(
                "WebView2 registered version {:?} is missing or incomplete; using healthy sibling: {}",
                pv,
                healthy.display()
            );
            unsafe {
                std::env::set_var("WEBVIEW2_BROWSER_EXECUTABLE_FOLDER", &healthy);
            }
            return Ok(Some(healthy));
        }
    }

    Err(format!(
        "Microsoft Edge WebView2 Runtime is missing or damaged (registered version: {}).",
        pv.unwrap_or_else(|| "not found".to_string())
    ))
}

/// Shows a native Win32 error dialog offering to open the official WebView2 download/repair page.
pub fn show_webview2_fatal_error(detail: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONERROR, MB_YESNO, MessageBoxW};
    use windows_core::HSTRING;
    const DOWNLOAD_URL: &str =
        "https://developer.microsoft.com/en-us/microsoft-edge/webview2/#download-section";
    let body = format!(
        "Vela Browser could not start its Windows WebView2 engine.\n\n\
         Details: {detail}\n\n\
         Repair or install Microsoft Edge WebView2 Runtime from:\n{DOWNLOAD_URL}\n\n\
         Open the download page in your browser now?"
    );
    let title = HSTRING::from("Vela Browser - WebView2 Runtime Error");
    let text = HSTRING::from(body);
    let res = unsafe { MessageBoxW(None, &text, &title, MB_YESNO | MB_ICONERROR) };
    if res == IDYES {
        let _ = open_external_url(DOWNLOAD_URL);
    }
}

pub fn vault_os_auth_capability() -> (bool, &'static str) {
    (false, "unavailable")
}

pub fn prompt_vault_os_auth(
    _reason: &str,
    on_done: impl FnOnce(Result<(), String>) + Send + 'static,
) {
    on_done(Err("OS biometric prompt is not configured on Windows.".to_string()));
}

pub fn run_macos_api_probe() {
    println!("{{\"platform\":\"windows\",\"note\":\"macOS API probe only runs on macOS\"}}");
}
