use super::ViewportRect;
use std::process::Child;
use vela_core::models::DockMode;

const GLASS_VEV_ID: &str = "vela-native-glass-vev";

pub fn supports_native_glass() -> bool {
    true
}

pub fn apply_window_material(ns_view_raw: isize, material: &str, dark: bool) -> bool {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSString;

    if ns_view_raw == 0 {
        return false;
    }
    let ns_view = ns_view_raw as *mut AnyObject;
    unsafe {
        let ns_win: *mut AnyObject = msg_send![ns_view, window];
        if ns_win.is_null() {
            return false;
        }
        let content_raw: *mut AnyObject = msg_send![ns_win, contentView];
        let content_view = if content_raw.is_null() { ns_view } else { content_raw };
        if content_view.is_null() {
            return false;
        }

        let app: *mut AnyObject = if let Some(app_cls) = AnyClass::get(c"NSAppearance") {
            let name = NSString::from_str(if dark {
                "NSAppearanceNameDarkAqua"
            } else {
                "NSAppearanceNameAqua"
            });
            let a: *mut AnyObject = msg_send![app_cls, appearanceNamed: &*name];
            if !a.is_null() {
                let _: () = msg_send![ns_win, setAppearance: a];
            }
            a
        } else {
            std::ptr::null_mut()
        };

        let mut vev: *mut AnyObject = std::ptr::null_mut();
        let subviews: *mut AnyObject = msg_send![content_view, subviews];
        if !subviews.is_null() {
            let count: usize = msg_send![subviews, count];
            for i in 0..count {
                let sub: *mut AnyObject = msg_send![subviews, objectAtIndex: i];
                if sub.is_null() {
                    continue;
                }
                let ident: *mut NSString = msg_send![sub, identifier];
                if !ident.is_null() && (&*ident).to_string() == GLASS_VEV_ID {
                    vev = sub;
                    break;
                }
            }
        }

        let style_mask: usize = msg_send![ns_win, styleMask];
        let is_borderless = style_mask == 0;

        if material == "solid" {
            if !vev.is_null() {
                let _: () = msg_send![vev, setHidden: true];
            }
            if !is_borderless {
                let _: () = msg_send![ns_win, setOpaque: true];
                let _: () = msg_send![ns_win, invalidateShadow];
            }
            return false;
        }

        let _: () = msg_send![ns_win, setOpaque: false];
        if let Some(color_cls) = AnyClass::get(c"NSColor") {
            let clear: *mut AnyObject = msg_send![color_cls, clearColor];
            if !clear.is_null() {
                let _: () = msg_send![ns_win, setBackgroundColor: clear];
            }
        }
        let _: () = msg_send![ns_win, invalidateShadow];

        if vev.is_null() {
            let Some(vev_cls) = AnyClass::get(c"NSVisualEffectView") else {
                return false;
            };
            let raw: *mut AnyObject = msg_send![vev_cls, new];
            if raw.is_null() {
                return false;
            }
            let ident_ns = NSString::from_str(GLASS_VEV_ID);
            let _: () = msg_send![raw, setIdentifier: &*ident_ns];
            let _: () = msg_send![raw, setTranslatesAutoresizingMaskIntoConstraints: false];
            let nil_view: *const AnyObject = std::ptr::null();
            let _: () = msg_send![content_view, addSubview: raw, positioned: -1isize, relativeTo: nil_view];

            let l1: *mut AnyObject = msg_send![raw, leadingAnchor];
            let l2: *mut AnyObject = msg_send![content_view, leadingAnchor];
            if !l1.is_null() && !l2.is_null() {
                let c: *mut AnyObject = msg_send![l1, constraintEqualToAnchor: l2];
                if !c.is_null() {
                    let _: () = msg_send![c, setActive: true];
                }
            }
            let r1: *mut AnyObject = msg_send![raw, trailingAnchor];
            let r2: *mut AnyObject = msg_send![content_view, trailingAnchor];
            if !r1.is_null() && !r2.is_null() {
                let c: *mut AnyObject = msg_send![r1, constraintEqualToAnchor: r2];
                if !c.is_null() {
                    let _: () = msg_send![c, setActive: true];
                }
            }
            let t1: *mut AnyObject = msg_send![raw, topAnchor];
            let t2: *mut AnyObject = msg_send![content_view, topAnchor];
            if !t1.is_null() && !t2.is_null() {
                let c: *mut AnyObject = msg_send![t1, constraintEqualToAnchor: t2];
                if !c.is_null() {
                    let _: () = msg_send![c, setActive: true];
                }
            }
            let b1: *mut AnyObject = msg_send![raw, bottomAnchor];
            let b2: *mut AnyObject = msg_send![content_view, bottomAnchor];
            if !b1.is_null() && !b2.is_null() {
                let c: *mut AnyObject = msg_send![b1, constraintEqualToAnchor: b2];
                if !c.is_null() {
                    let _: () = msg_send![c, setActive: true];
                }
            }

            if is_borderless {
                let _: () = msg_send![raw, setWantsLayer: true];
                let layer: *mut AnyObject = msg_send![raw, layer];
                if !layer.is_null() {
                    let _: () = msg_send![layer, setCornerRadius: 12.0_f64];
                    let _: () = msg_send![layer, setMasksToBounds: true];
                }
            }

            vev = raw;
            let _: () = msg_send![raw, release];
        }

        // NSVisualEffectMaterialUnderWindowBackground = 21, Sidebar = 7, HUDWindow = 13, Popover = 6
        let vev_mat: isize = match material {
            "mica" => 21,
            "mica-alt" => 7,
            "acrylic" => {
                if dark {
                    13
                } else {
                    6
                }
            }
            _ => 21,
        };
        let _: () = msg_send![vev, setMaterial: vev_mat];
        let _: () = msg_send![vev, setBlendingMode: 0isize]; // BehindWindow
        let _: () = msg_send![vev, setState: 1isize]; // Active
        if !app.is_null() {
            let _: () = msg_send![vev, setAppearance: app];
        }
        let _: () = msg_send![vev, setHidden: false];
        true
    }
}

pub fn apply_dark_titlebar(_window_handle: isize, _dark: bool) {}
pub fn apply_rounded_corners(_window_handle: isize) {}

pub fn set_window_bg_color(ns_view_raw: isize, r: u8, g: u8, b: u8) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};

    if ns_view_raw == 0 {
        return;
    }
    let ns_view = ns_view_raw as *mut AnyObject;
    unsafe {
        let ns_win: *mut AnyObject = msg_send![ns_view, window];
        if ns_win.is_null() {
            return;
        }
        let style_mask: usize = msg_send![ns_win, styleMask];
        if style_mask != 0 {
            let _: () = msg_send![ns_win, setOpaque: true];
        }
        if let Some(color_cls) = AnyClass::get(c"NSColor") {
            let col: *mut AnyObject = msg_send![
                color_cls,
                colorWithSRGBRed: (r as f64) / 255.0_f64,
                green: (g as f64) / 255.0_f64,
                blue: (b as f64) / 255.0_f64,
                alpha: 1.0_f64
            ];
            if !col.is_null() {
                let _: () = msg_send![ns_win, setBackgroundColor: col];
            }
        }
    }
}

pub fn webview_set_chrome_transparency(webview: &wry::WebView, rgba: (u8, u8, u8, u8)) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSString;
    use wry::WebViewExtMacOS;

    let _ = webview.set_background_color(rgba);
    let wk = webview.webview();
    unsafe {
        if let Some(num_cls) = AnyClass::get(c"NSNumber") {
            let draws_bg = rgba.3 != 0;
            let num: *mut AnyObject = msg_send![num_cls, numberWithBool: draws_bg];
            if !num.is_null() {
                let key = NSString::from_str("drawsBackground");
                let _: () = msg_send![&*wk, setValue: num, forKey: &*key];
            }
        }
        let sel_bg = objc2::sel!(setUnderPageBackgroundColor:);
        let can_set: bool = msg_send![&*wk, respondsToSelector: sel_bg];
        if can_set && let Some(color_cls) = AnyClass::get(c"NSColor") {
            let col: *mut AnyObject = if rgba.3 == 0 {
                msg_send![color_cls, clearColor]
            } else {
                msg_send![
                    color_cls,
                    colorWithSRGBRed: (rgba.0 as f64) / 255.0_f64,
                    green: (rgba.1 as f64) / 255.0_f64,
                    blue: (rgba.2 as f64) / 255.0_f64,
                    alpha: 1.0_f64
                ]
            };
            if !col.is_null() {
                let _: () = msg_send![&*wk, setUnderPageBackgroundColor: col];
            }
        }
    }
}

pub struct ProcessGuard {
    pids: std::sync::Mutex<Vec<u32>>,
}

impl ProcessGuard {
    pub fn new() -> Option<Self> {
        Some(Self {
            pids: std::sync::Mutex::new(Vec::new()),
        })
    }

    pub fn attach(&self, child: &Child) {
        if let Ok(mut g) = self.pids.lock() {
            g.push(child.id());
        }
    }

    pub fn pids(&self) -> Vec<u32> {
        self.pids.lock().map(|g| g.clone()).unwrap_or_default()
    }
}

impl Drop for ProcessGuard {
    fn drop(&mut self) {
        if let Ok(g) = self.pids.lock() {
            for &pid in g.iter() {
                unsafe {
                    let _ = libc::kill(-(pid as i32), libc::SIGTERM);
                    let _ = libc::kill(pid as i32, libc::SIGTERM);
                }
            }
        }
    }
}

#[derive(Default)]
pub struct FirefoxDock {
    attached: bool,
}

impl FirefoxDock {
    pub fn hwnd(&self) -> Option<isize> {
        None
    }

    pub fn is_embedded(&self) -> bool {
        false
    }

    pub fn reset(&mut self) {
        self.attached = false;
    }

    pub fn try_find_and_attach(
        &mut self,
        _root_pids: &[u32],
        _parent_handle: isize,
        rect: ViewportRect,
        _mode: DockMode,
        visible: bool,
    ) -> bool {
        self.attached = true;
        self.sync_bounds(_parent_handle, rect, visible);
        true
    }

    pub fn sync_bounds(&self, _parent_handle: isize, rect: ViewportRect, visible: bool) {
        if !visible {
            return;
        }
        // Best-effort macOS window bounds sync via System Events when Gecko is active
        let script = format!(
            "tell application \"System Events\" to if exists process \"firefox\" then set bounds of window 1 of process \"firefox\" to {{{}, {}, {}, {}}}",
            rect.x,
            rect.y,
            rect.x + rect.width,
            rect.y + rect.height
        );
        let _ = std::process::Command::new("osascript").args(["-e", &script]).spawn();
    }

    pub fn set_visible(&self, _visible: bool) {}
}

pub fn webview_try_suspend(_webview: &wry::WebView) {}
pub fn webview_resume(_webview: &wry::WebView) {}
pub fn webview_set_low_memory(_webview: &wry::WebView, _low: bool) {}
pub fn webview_browser_pid(_webview: &wry::WebView) -> Option<u32> {
    None
}

pub fn webview_add_extension(_webview: &wry::WebView, _folder_path: &str) -> Result<(), String> {
    Err("Unpacked Chrome extensions are not yet supported on macOS (WKWebView).".to_string())
}

pub fn webview_add_extension_with_cb(
    webview: &wry::WebView,
    folder_path: &str,
    on_done: impl FnOnce(Result<(), String>) + 'static,
) {
    on_done(webview_add_extension(webview, folder_path));
}

static WK_RULE_LISTS: std::sync::OnceLock<std::sync::Mutex<Vec<usize>>> = std::sync::OnceLock::new();
static WK_COMPILED_RULES: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static WK_RULES_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn wk_rule_lists() -> &'static std::sync::Mutex<Vec<usize>> {
    WK_RULE_LISTS.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

pub fn active_network_adblock_rule_count(blocker: &vela_core::TrackerBlocker) -> usize {
    if !blocker.is_enabled() {
        return 0;
    }
    WK_COMPILED_RULES.load(std::sync::atomic::Ordering::Relaxed)
}

fn clear_wk_rule_lists() {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    if let Ok(mut g) = wk_rule_lists().lock() {
        for addr in g.drain(..) {
            if addr != 0 {
                unsafe {
                    let _: () = msg_send![addr as *mut AnyObject, release];
                }
            }
        }
    }
    WK_COMPILED_RULES.store(0, std::sync::atomic::Ordering::Relaxed);
}

/// Compiles active pure-domain filter lists into native WebKit `WKContentRuleList` objects.
/// Updates `active_network_adblock_rule_count` strictly with rules actually accepted by WebKit.
pub fn sync_network_adblock_rules(
    blocker: &vela_core::TrackerBlocker,
    on_ready: impl Fn(usize) + Send + Sync + 'static,
) {
    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::{NSError, NSString};
    use std::sync::atomic::Ordering;
    use std::sync::{Arc, Mutex};

    if !blocker.is_enabled() {
        clear_wk_rule_lists();
        on_ready(0);
        return;
    }
    let Some(store_cls) = AnyClass::get(c"WKContentRuleListStore") else {
        clear_wk_rule_lists();
        on_ready(0);
        return;
    };
    let chunks = blocker.export_wk_content_rule_list_chunks(35_000, blocker.is_strict());
    if chunks.is_empty() {
        clear_wk_rule_lists();
        on_ready(0);
        return;
    }

    let rules_gen = WK_RULES_GENERATION.fetch_add(1, Ordering::Relaxed) + 1;
    let total_chunks = chunks.len();
    let results: Arc<Mutex<Vec<(usize, usize, usize)>>> = Arc::new(Mutex::new(Vec::new()));
    let cb = Arc::new(on_ready);

    let store: *mut AnyObject = unsafe { msg_send![store_cls, defaultStore] };
    if store.is_null() {
        clear_wk_rule_lists();
        cb(0);
        return;
    }

    for (idx, (json_str, rule_count)) in chunks.into_iter().enumerate() {
        let ident = NSString::from_str(&format!("vela-adblock-v2-g{rules_gen}-c{idx}"));
        let rules_ns = NSString::from_str(&json_str);
        let results_cb = Arc::clone(&results);
        let cb_done = Arc::clone(&cb);
        let block = RcBlock::new(move |list: *mut AnyObject, err: *mut NSError| {
            let mut ptr_addr = 0usize;
            let mut accepted_count = 0usize;
            if err.is_null() && !list.is_null() {
                unsafe {
                    let _: () = msg_send![list, retain];
                }
                ptr_addr = list as usize;
                accepted_count = rule_count;
            } else if !err.is_null() {
                let desc = unsafe { (&*err).localizedDescription().to_string() };
                eprintln!("WKContentRuleList chunk {idx} compile failed: {desc}");
            }
            let finished = {
                let Ok(mut g) = results_cb.lock() else {
                    return;
                };
                g.push((idx, ptr_addr, accepted_count));
                if g.len() < total_chunks {
                    None
                } else {
                    g.sort_by_key(|x| x.0);
                    Some(g.clone())
                }
            };
            if let Some(done_list) = finished {
                if WK_RULES_GENERATION.load(Ordering::Relaxed) != rules_gen {
                    for (_, addr, _) in done_list {
                        if addr != 0 {
                            unsafe {
                                let _: () = msg_send![addr as *mut AnyObject, release];
                            }
                        }
                    }
                    return;
                }
                let mut total_rules = 0usize;
                let mut new_ptrs = Vec::new();
                for (_, addr, cnt) in done_list {
                    if addr != 0 {
                        new_ptrs.push(addr);
                        total_rules += cnt;
                    }
                }
                if let Ok(mut slot) = wk_rule_lists().lock() {
                    for old in slot.drain(..) {
                        if old != 0 {
                            unsafe {
                                let _: () = msg_send![old as *mut AnyObject, release];
                            }
                        }
                    }
                    *slot = new_ptrs;
                }
                WK_COMPILED_RULES.store(total_rules, Ordering::Relaxed);
                cb_done(total_rules);
            }
        });
        unsafe {
            let _: () = msg_send![
                store,
                compileContentRuleListForIdentifier: &*ident,
                encodedContentRuleList: &*rules_ns,
                completionHandler: &*block
            ];
        }
    }
}

/// Applies or removes compiled `WKContentRuleList` objects on a `WKWebView`'s user content controller.
pub fn apply_wk_content_rules_to_webview(webview: &wry::WebView, enabled: bool) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use wry::WebViewExtMacOS;

    let mgr = webview.manager();
    unsafe {
        let _: () = msg_send![&*mgr, removeAllContentRuleLists];
    }
    if !enabled {
        return;
    }
    if let Ok(g) = wk_rule_lists().lock() {
        for &addr in g.iter() {
            if addr != 0 {
                unsafe {
                    let _: () = msg_send![&*mgr, addContentRuleList: addr as *mut AnyObject];
                }
            }
        }
    }
}

type NavFailCallback = Box<dyn Fn(String, String) + Send + 'static>;

/// Replaces the tab's document-start shield script on its `WKUserContentController`.
/// Every existing `WKUserScript` whose source does not start with the shield marker
/// (wry's `window.ipc` bridge, Vela's site prefs, cookie and login scripts) is kept
/// verbatim; only the previous shield script is dropped. With `reload_after`, the page
/// reloads so the new state applies at once.
pub fn webview_set_shield_script(webview: &wry::WebView, tab_id: &str, script: &str, reload_after: bool) {
    use objc2::msg_send;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSString;
    use vela_core::adblock::SHIELD_SCRIPT_MARKER;
    use wry::WebViewExtMacOS;

    if super::shield_script_needs_update(tab_id, script) {
        let mgr = webview.manager();
        unsafe {
            let existing: *mut AnyObject = msg_send![&*mgr, userScripts];
            let mut keep: Vec<Retained<AnyObject>> = Vec::new();
            if !existing.is_null() {
                let count: usize = msg_send![existing, count];
                for i in 0..count {
                    let us: *mut AnyObject = msg_send![existing, objectAtIndex: i];
                    if us.is_null() {
                        continue;
                    }
                    let src: *mut NSString = msg_send![us, source];
                    let is_shield = !src.is_null() && (&*src).to_string().starts_with(SHIELD_SCRIPT_MARKER);
                    if !is_shield && let Some(kept) = Retained::retain(us) {
                        keep.push(kept);
                    }
                }
            }
            let _: () = msg_send![&*mgr, removeAllUserScripts];
            for us in &keep {
                let _: () = msg_send![&*mgr, addUserScript: &**us];
            }
            if let Some(cls) = AnyClass::get(c"WKUserScript") {
                let source = NSString::from_str(script);
                let raw: *mut AnyObject = msg_send![cls, alloc];
                if !raw.is_null() {
                    // injectionTime 0 = WKUserScriptInjectionTimeAtDocumentStart; all frames.
                    let us: *mut AnyObject = msg_send![
                        raw,
                        initWithSource: &*source,
                        injectionTime: 0isize,
                        forMainFrameOnly: false
                    ];
                    if !us.is_null() {
                        let _: () = msg_send![&*mgr, addUserScript: us];
                        let _: () = msg_send![us, release];
                    }
                }
            }
        }
    }
    if reload_after {
        let _ = webview.reload();
    }
}

/// Forgets a tab's shield registration (tab closed, hibernated or rebuilt). The scripts
/// themselves die with the tab's `WKUserContentController`.
pub fn unregister_shield_script(tab_id: &str) {
    super::forget_shield_script(tab_id);
}

// ---- Download response metadata (expected Content-Length) ----
//
// wry's `download:decideDestinationUsingResponse:suggestedFilename:completionHandler:` calls
// Vela's download-started handler synchronously. Swizzling it lets Vela record the response's
// uncompressed Content-Length first, with no race and no extra request. The download delegate
// class is discovered at runtime from `[download delegate]` inside the swizzled
// `didBecomeDownload` callbacks of wry's navigation delegate, so no class name is hardcoded.

static DL_NAV_HOOKED: std::sync::Once = std::sync::Once::new();
static DL_DELEGATE_HOOKED: std::sync::Once = std::sync::Once::new();
static ORIG_NAV_RESPONSE_DL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
static ORIG_NAV_ACTION_DL: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
static ORIG_DECIDE_DESTINATION: std::sync::OnceLock<usize> = std::sync::OnceLock::new();

type DidBecomeDownloadFn = extern "C-unwind" fn(
    *mut objc2::runtime::AnyObject,
    objc2::runtime::Sel,
    *mut objc2::runtime::AnyObject,
    *mut objc2::runtime::AnyObject,
    *mut objc2::runtime::AnyObject,
);
type DecideDestinationFn = extern "C-unwind" fn(
    *mut objc2::runtime::AnyObject,
    objc2::runtime::Sel,
    *mut objc2::runtime::AnyObject,
    *mut objc2::runtime::AnyObject,
    *mut objc2::runtime::AnyObject,
    *mut objc2::runtime::AnyObject,
);

/// Reads one HTTP response header (`nil` when absent or not an HTTP response).
unsafe fn ns_http_header(response: *mut objc2::runtime::AnyObject, name: &str) -> Option<String> {
    use objc2::msg_send;
    use objc2::runtime::AnyClass;
    use objc2_foundation::NSString;
    if response.is_null() {
        return None;
    }
    let http_cls = AnyClass::get(c"NSHTTPURLResponse")?;
    let is_http: bool = unsafe { msg_send![response, isKindOfClass: http_cls] };
    if !is_http {
        return None;
    }
    let key = NSString::from_str(name);
    let value: *mut NSString = unsafe { msg_send![response, valueForHTTPHeaderField: &*key] };
    if value.is_null() { None } else { Some(unsafe { (&*value).to_string() }) }
}

/// `[download originalRequest].URL.absoluteString`, the same URL wry hands to Vela.
unsafe fn wk_download_url(download: *mut objc2::runtime::AnyObject) -> Option<String> {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSString;
    if download.is_null() {
        return None;
    }
    let request: *mut AnyObject = unsafe { msg_send![download, originalRequest] };
    if request.is_null() {
        return None;
    }
    let url: *mut AnyObject = unsafe { msg_send![request, URL] };
    if url.is_null() {
        return None;
    }
    let s: *mut NSString = unsafe { msg_send![url, absoluteString] };
    if s.is_null() { None } else { Some(unsafe { (&*s).to_string() }) }
}

extern "C-unwind" fn vela_decide_destination(
    this: *mut objc2::runtime::AnyObject,
    cmd: objc2::runtime::Sel,
    download: *mut objc2::runtime::AnyObject,
    response: *mut objc2::runtime::AnyObject,
    suggested: *mut objc2::runtime::AnyObject,
    completion: *mut objc2::runtime::AnyObject,
) {
    unsafe {
        if let Some(url) = wk_download_url(download) {
            let expected = vela_core::downloads::parse_expected_content_length(
                ns_http_header(response, "Content-Length").as_deref(),
                ns_http_header(response, "Content-Encoding").as_deref(),
            );
            super::record_expected_download_bytes(&url, expected);
        }
        if let Some(&orig) = ORIG_DECIDE_DESTINATION.get() {
            let f: DecideDestinationFn = std::mem::transmute::<usize, DecideDestinationFn>(orig);
            f(this, cmd, download, response, suggested, completion);
        }
    }
}

/// Swizzles `decideDestination` on the runtime class of wry's download delegate, once.
unsafe fn hook_download_delegate(download: *mut objc2::runtime::AnyObject) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    if download.is_null() {
        return;
    }
    let delegate: *mut AnyObject = unsafe { msg_send![download, delegate] };
    if delegate.is_null() {
        return;
    }
    DL_DELEGATE_HOOKED.call_once(|| unsafe {
        let cls: *const AnyClass = msg_send![delegate, class];
        if cls.is_null() {
            return;
        }
        let sel = objc2::sel!(download:decideDestinationUsingResponse:suggestedFilename:completionHandler:);
        if let Some(method) = (&*cls).instance_method(sel) {
            let imp: objc2::runtime::Imp =
                std::mem::transmute::<DecideDestinationFn, objc2::runtime::Imp>(vela_decide_destination);
            let orig = method.set_implementation(imp);
            let _ = ORIG_DECIDE_DESTINATION.set(orig as usize);
        }
    });
}

extern "C-unwind" fn vela_nav_response_did_become_download(
    this: *mut objc2::runtime::AnyObject,
    cmd: objc2::runtime::Sel,
    webview: *mut objc2::runtime::AnyObject,
    nav: *mut objc2::runtime::AnyObject,
    download: *mut objc2::runtime::AnyObject,
) {
    unsafe {
        if let Some(&orig) = ORIG_NAV_RESPONSE_DL.get() {
            let f: DidBecomeDownloadFn = std::mem::transmute::<usize, DidBecomeDownloadFn>(orig);
            f(this, cmd, webview, nav, download);
        }
        // The original sets `download.delegate`, so the class is known from here on.
        hook_download_delegate(download);
    }
}

extern "C-unwind" fn vela_nav_action_did_become_download(
    this: *mut objc2::runtime::AnyObject,
    cmd: objc2::runtime::Sel,
    webview: *mut objc2::runtime::AnyObject,
    nav: *mut objc2::runtime::AnyObject,
    download: *mut objc2::runtime::AnyObject,
) {
    unsafe {
        if let Some(&orig) = ORIG_NAV_ACTION_DL.get() {
            let f: DidBecomeDownloadFn = std::mem::transmute::<usize, DidBecomeDownloadFn>(orig);
            f(this, cmd, webview, nav, download);
        }
        hook_download_delegate(download);
    }
}

/// Installs (once) the hooks that capture each download's uncompressed Content-Length.
pub fn webview_attach_download_metadata_handler(webview: &wry::WebView) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use wry::WebViewExtMacOS;

    let wk = webview.webview();
    DL_NAV_HOOKED.call_once(|| unsafe {
        let delegate: *mut AnyObject = msg_send![&*wk, navigationDelegate];
        if delegate.is_null() {
            return;
        }
        let cls: *const AnyClass = msg_send![delegate, class];
        if cls.is_null() {
            return;
        }
        let cls = &*cls;
        if let Some(method) = cls.instance_method(objc2::sel!(webView:navigationResponse:didBecomeDownload:)) {
            let imp = std::mem::transmute::<DidBecomeDownloadFn, objc2::runtime::Imp>(
                vela_nav_response_did_become_download,
            );
            let orig = method.set_implementation(imp);
            let _ = ORIG_NAV_RESPONSE_DL.set(orig as usize);
        }
        if let Some(method) = cls.instance_method(objc2::sel!(webView:navigationAction:didBecomeDownload:)) {
            let imp = std::mem::transmute::<DidBecomeDownloadFn, objc2::runtime::Imp>(
                vela_nav_action_did_become_download,
            );
            let orig = method.set_implementation(imp);
            let _ = ORIG_NAV_ACTION_DL.set(orig as usize);
        }
    });
}
static NAV_FAIL_MAP: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<usize, NavFailCallback>>> =
    std::sync::OnceLock::new();
static NAV_FAIL_HOOKED: std::sync::Once = std::sync::Once::new();

fn nav_fail_map() -> &'static std::sync::Mutex<std::collections::HashMap<usize, NavFailCallback>> {
    NAV_FAIL_MAP.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

unsafe fn handle_wk_nav_failure(
    webview: *mut objc2::runtime::AnyObject,
    error: *mut objc2_foundation::NSError,
) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::NSString;

    if webview.is_null() || error.is_null() {
        return;
    }
    let code: isize = unsafe { msg_send![error, code] };
    // -999 = NSURLErrorCancelled; 102 = WebKitErrorFrameLoadInterruptedByPolicyChange (downloads).
    if code == -999 || code == 102 {
        return;
    }
    let desc = unsafe { (&*error).localizedDescription().to_string() };
    let failing_url = unsafe {
        let info: *mut AnyObject = msg_send![error, userInfo];
        let key = NSString::from_str("NSErrorFailingURLStringErrorKey");
        let val: *mut AnyObject = if !info.is_null() {
            msg_send![info, objectForKey: &*key]
        } else {
            std::ptr::null_mut()
        };
        if !val.is_null() {
            (&*(val as *mut NSString)).to_string()
        } else {
            String::new()
        }
    };
    let html = super::build_nav_error_html(
        &failing_url,
        &desc,
        "-apple-system,BlinkMacSystemFont,system-ui,sans-serif",
    );
    let html_ns = NSString::from_str(&html);
    let nil_url: *const AnyObject = std::ptr::null();
    unsafe {
        if let Some(color_cls) = objc2::runtime::AnyClass::get(c"NSColor") {
            let sel_bg = objc2::sel!(setUnderPageBackgroundColor:);
            let can_set: bool = msg_send![webview, respondsToSelector: sel_bg];
            if can_set {
                let bg: *mut AnyObject = msg_send![
                    color_cls,
                    colorWithSRGBRed: 10.0_f64 / 255.0_f64,
                    green: 10.0_f64 / 255.0_f64,
                    blue: 10.0_f64 / 255.0_f64,
                    alpha: 1.0_f64
                ];
                if !bg.is_null() {
                    let _: () = msg_send![webview, setUnderPageBackgroundColor: bg];
                }
            }
        }
        let _: *mut AnyObject = msg_send![webview, loadHTMLString: &*html_ns, baseURL: nil_url];
    }
    if let Ok(g) = nav_fail_map().lock()
        && let Some(cb) = g.get(&(webview as usize))
    {
        cb(failing_url, desc);
    }
}

extern "C-unwind" fn wk_did_fail_provisional(
    _this: *mut objc2::runtime::AnyObject,
    _cmd: objc2::runtime::Sel,
    webview: *mut objc2::runtime::AnyObject,
    _navigation: *mut objc2::runtime::AnyObject,
    error: *mut objc2_foundation::NSError,
) {
    unsafe {
        handle_wk_nav_failure(webview, error);
    }
}

extern "C-unwind" fn wk_did_fail_nav(
    _this: *mut objc2::runtime::AnyObject,
    _cmd: objc2::runtime::Sel,
    webview: *mut objc2::runtime::AnyObject,
    _navigation: *mut objc2::runtime::AnyObject,
    error: *mut objc2_foundation::NSError,
) {
    unsafe {
        handle_wk_nav_failure(webview, error);
    }
}

/// Hooks `WKNavigationDelegate` failure callbacks (`didFailProvisionalNavigation` / `didFailNavigation`)
/// on wry's delegate class so failed loads show a real error page instead of spoofing the old page.
pub fn webview_attach_navigation_error_handler(
    webview: &wry::WebView,
    on_fail: impl Fn(String, String) + Send + 'static,
) {
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use wry::WebViewExtMacOS;

    let wk = webview.webview();
    let wk_addr = (&*wk) as *const _ as usize;
    if let Ok(mut g) = nav_fail_map().lock() {
        g.insert(wk_addr, Box::new(on_fail));
    }
    NAV_FAIL_HOOKED.call_once(|| unsafe {
        let delegate: *mut AnyObject = msg_send![&*wk, navigationDelegate];
        if delegate.is_null() {
            return;
        }
        let cls: *const objc2::runtime::AnyClass = msg_send![delegate, class];
        if cls.is_null() {
            return;
        }
        let raw_cls = cls as *mut objc2::ffi::objc_class;
        let types = c"v@:@@@".as_ptr();
        let sel1 = objc2::sel!(webView:didFailProvisionalNavigation:withError:);
        let imp1: unsafe extern "C-unwind" fn() = std::mem::transmute::<
            extern "C-unwind" fn(
                *mut AnyObject,
                objc2::runtime::Sel,
                *mut AnyObject,
                *mut AnyObject,
                *mut objc2_foundation::NSError,
            ),
            unsafe extern "C-unwind" fn(),
        >(wk_did_fail_provisional);
        let _ = objc2::ffi::class_addMethod(raw_cls, sel1, imp1, types);

        let sel2 = objc2::sel!(webView:didFailNavigation:withError:);
        let imp2: unsafe extern "C-unwind" fn() = std::mem::transmute::<
            extern "C-unwind" fn(
                *mut AnyObject,
                objc2::runtime::Sel,
                *mut AnyObject,
                *mut AnyObject,
                *mut objc2_foundation::NSError,
            ),
            unsafe extern "C-unwind" fn(),
        >(wk_did_fail_nav);
        let _ = objc2::ffi::class_addMethod(raw_cls, sel2, imp2, types);
    });
}

pub fn unregister_navigation_error_handler(webview: &wry::WebView) {
    use wry::WebViewExtMacOS;
    let wk = webview.webview();
    let wk_addr = (&*wk) as *const _ as usize;
    if let Ok(mut g) = nav_fail_map().lock() {
        g.remove(&wk_addr);
    }
}

pub fn webview_attach_adblock_handler(
    _webview: &wry::WebView,
    _blocker: std::sync::Arc<vela_core::TrackerBlocker>,
    _page_url: std::sync::Arc<std::sync::Mutex<String>>,
    _on_blocked: impl Fn() + 'static,
) {
}

pub fn webview_export_pdf(
    webview: &wry::WebView,
    dest_path: std::path::PathBuf,
    on_done: impl FnOnce(Result<std::path::PathBuf, String>) + 'static,
) {
    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSData, NSError};
    use std::cell::RefCell;
    use std::rc::Rc;
    use wry::WebViewExtMacOS;

    let wk = webview.webview();
    let cb_slot = Rc::new(RefCell::new(Some(on_done)));
    let dest_for_cb = dest_path;
    let block = RcBlock::new(move |data: *mut NSData, err: *mut NSError| {
        let Some(cb) = cb_slot.borrow_mut().take() else {
            return;
        };
        if !err.is_null() {
            let desc = unsafe { (&*err).localizedDescription().to_string() };
            cb(Err(format!("WKWebView createPDF failed: {desc}")));
            return;
        }
        if data.is_null() {
            cb(Err("WKWebView createPDF returned empty data".to_string()));
            return;
        }
        let bytes = unsafe { (&*data).to_vec() };
        if let Some(parent) = dest_for_cb.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::write(&dest_for_cb, &bytes) {
            Ok(()) => cb(Ok(dest_for_cb.clone())),
            Err(e) => cb(Err(format!("Failed writing PDF: {e}"))),
        }
    });
    let nil_cfg: *const AnyObject = std::ptr::null();
    unsafe {
        let _: () = msg_send![&*wk, createPDFWithConfiguration: nil_cfg, completionHandler: &*block];
    }
}

pub fn copy_text_native(text: &str) -> bool {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let Ok(mut child) = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    else {
        return false;
    };
    if let Some(mut stdin) = child.stdin.take()
        && stdin.write_all(text.as_bytes()).is_err()
    {
        let _ = child.wait();
        return false;
    }
    child.wait().is_ok_and(|s| s.success())
}

pub fn read_text_native() -> Option<String> {
    let out = std::process::Command::new("/usr/bin/pbpaste")
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn webview_audio_state(_webview: &wry::WebView) -> (bool, bool) {
    (false, false)
}

pub fn webview_set_muted(webview: &wry::WebView, muted: bool) {
    let flag = if muted { "true" } else { "false" };
    let script = format!("document.querySelectorAll('audio,video').forEach(m=>{{m.muted={flag};}});");
    let _ = webview.evaluate_script(&script);
}
pub fn webview_attach_accelerators(
    _webview: &wry::WebView,
    _fullscreen_flag: std::sync::Arc<std::sync::atomic::AtomicBool>,
    _custom_shortcuts: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<String, String>>>,
    _on_shortcut: impl Fn(&str) + 'static,
) {
}
pub fn webview_open_devtools(webview: &wry::WebView) {
    webview.open_devtools();
}
pub fn webview_attach_fullscreen_handler(_webview: &wry::WebView, _on_change: impl Fn(bool) + 'static) {}
pub fn webview_print(webview: &wry::WebView) {
    if webview.print().is_err() {
        let _ = webview.evaluate_script("window.print()");
    }
}
pub fn webview_attach_context_menu(
    _webview: &wry::WebView,
    _spaces: Vec<(String, String)>,
    _firefox_available: bool,
    _on_action: impl Fn(super::ContextMenuAction) + Clone + 'static,
) {
}
pub fn register_default_browser(_exe_path: &std::path::Path, open_os_settings: bool) -> Result<String, String> {
    if open_os_settings {
        std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.Desktop-Settings.extension")
            .spawn()
            .map_err(|e| format!("Failed to open System Settings: {e}"))?;
        return Ok("Opened System Settings > Desktop & Dock to set Vela Browser as default.".to_string());
    }
    Ok("Set Vela Browser as default in System Settings > Desktop & Dock.".to_string())
}
pub fn is_default_browser_registered() -> bool {
    false
}
pub fn focus_window_native(_hwnd_raw: isize) {}
pub fn show_window_no_activate(_hwnd_raw: isize, _x: i32, _y: i32, _w: i32, _h: i32) {}
pub fn hide_window_native(_hwnd_raw: isize) {}
pub fn set_window_owner(_child_hwnd_raw: isize, _owner_hwnd_raw: isize) {}
pub fn is_window_foreground(_hwnd_raw: isize) -> bool {
    false
}
pub fn webview_attach_permission_handler(
    _webview: &wry::WebView,
    _perms: std::sync::Arc<std::sync::Mutex<std::collections::HashMap<(String, String), String>>>,
) {
}
pub fn webview_capture_png(
    _webview: &wry::WebView,
    _dest_path: std::path::PathBuf,
    on_done: impl FnOnce(Result<std::path::PathBuf, String>) + 'static,
) {
    on_done(Err("Native WKWebView PNG capture is unavailable on macOS; Gecko supports cross-platform BiDi PNG capture.".to_string()));
}

pub fn init_macos_menu(
    proxy: tao::event_loop::EventLoopProxy<crate::cli::UserEvent>,
) -> muda::Menu {
    use muda::accelerator::{Accelerator, Code, Modifiers};
    use muda::{Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu};

    let accel = |mods: Modifiers, code: Code| Some(Accelerator::new(mods, code));
    let cmd = Modifiers::META;
    let cmd_shift = Modifiers::META | Modifiers::SHIFT;
    let cmd_alt = Modifiers::META | Modifiers::ALT;

    let app_menu = Submenu::with_items(
        "Vela",
        true,
        &[
            &PredefinedMenuItem::about(Some("About Vela Browser"), None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("open_settings", "Settings...", true, accel(cmd, Code::Comma)),
            &MenuItem::with_id("open_themes", "Themes...", true, None),
            &MenuItem::with_id("check_updates", "Check for Updates...", true, None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::services(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::hide(Some("Hide Vela")),
            &PredefinedMenuItem::hide_others(None),
            &PredefinedMenuItem::show_all(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::quit(Some("Quit Vela")),
        ],
    )
    .expect("app menu");

    let file_menu = Submenu::with_items(
        "File",
        true,
        &[
            &MenuItem::with_id("new_tab", "New Tab", true, accel(cmd, Code::KeyT)),
            &MenuItem::with_id("new_window", "New Window", true, accel(cmd, Code::KeyN)),
            &MenuItem::with_id("toggle_private_space", "Toggle Private Space", true, accel(cmd_shift, Code::KeyP)),
            &MenuItem::with_id("focus_url", "Open Location...", true, accel(cmd, Code::KeyL)),
            &MenuItem::with_id("open_file", "Open File...", true, accel(cmd, Code::KeyO)),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("close_tab", "Close Tab", true, accel(cmd, Code::KeyW)),
            &PredefinedMenuItem::close_window(Some("Close Window")),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("save_page_as", "Save Page As...", true, accel(cmd, Code::KeyS)),
            &MenuItem::with_id("export_pdf", "Export as PDF...", true, None),
            &Submenu::with_items(
                "Share",
                true,
                &[
                    &MenuItem::with_id("copy_clean_url", "Copy Clean Link", true, None),
                    &MenuItem::with_id("copy_url_markdown", "Copy Link as Markdown", true, None),
                    &MenuItem::with_id("share_email", "Email This Page", true, None),
                ],
            )
            .expect("share menu"),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("export_bookmarks", "Export Bookmarks...", true, None),
            &MenuItem::with_id("export_history", "Export History...", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("print_page", "Print...", true, accel(cmd, Code::KeyP)),
        ],
    )
    .expect("file menu");

    let edit_menu = Submenu::with_items(
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(None),
            &PredefinedMenuItem::redo(None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::cut(None),
            &PredefinedMenuItem::copy(None),
            &PredefinedMenuItem::paste(None),
            &PredefinedMenuItem::paste_and_match_style(None),
            &PredefinedMenuItem::delete(None),
            &PredefinedMenuItem::select_all(None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("open_find", "Find on Page...", true, accel(cmd, Code::KeyF)),
            &MenuItem::with_id("copy_url", "Copy Active URL", true, accel(cmd_shift, Code::KeyC)),
            &MenuItem::with_id("copy_clean_url", "Copy Clean Link", true, accel(cmd_alt | Modifiers::SHIFT, Code::KeyC)),
            &MenuItem::with_id("copy_url_markdown", "Copy Link as Markdown", true, accel(cmd_alt, Code::KeyC)),
            &MenuItem::with_id("paste_and_go", "Paste and Go", true, accel(cmd_shift, Code::KeyV)),
        ],
    )
    .expect("edit menu");

    let view_menu = Submenu::with_items(
        "View",
        true,
        &[
            &MenuItem::with_id("toggle_sidebar", "Toggle Sidebar", true, accel(cmd, Code::KeyB)),
            &MenuItem::with_id("reload", "Reload Page", true, accel(cmd, Code::KeyR)),
            &MenuItem::with_id("hard_reload", "Reload From Origin", true, accel(cmd_alt, Code::KeyR)),
            &MenuItem::with_id("reader_mode", "Reader Mode", true, accel(cmd_shift, Code::KeyR)),
            &MenuItem::with_id("focus_mode", "Focus Curtain", true, accel(cmd_shift, Code::KeyF)),
            &MenuItem::with_id("mute_tab", "Mute / Unmute Tab", true, accel(cmd_alt, Code::KeyM)),
            &MenuItem::with_id("toggle_pip", "Picture-in-Picture", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("tab_next", "Next Tab", true, None),
            &MenuItem::with_id("tab_prev", "Previous Tab", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("zoom_in", "Zoom Page In", true, accel(cmd, Code::Equal)),
            &MenuItem::with_id("zoom_out", "Zoom Page Out", true, accel(cmd, Code::Minus)),
            &MenuItem::with_id("zoom_reset", "Actual Page Size", true, accel(cmd, Code::Digit0)),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("ui_zoom_in", "Zoom Interface In", true, accel(cmd_alt, Code::Equal)),
            &MenuItem::with_id("ui_zoom_out", "Zoom Interface Out", true, accel(cmd_alt, Code::Minus)),
            &MenuItem::with_id("ui_zoom_reset", "Reset Interface Zoom", true, accel(cmd_alt, Code::Digit0)),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("open_console", "JavaScript Console", true, accel(cmd_alt, Code::KeyJ)),
            &MenuItem::with_id("inspect_element", "Inspect Element", true, accel(cmd_shift, Code::KeyI)),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::fullscreen(None),
        ],
    )
    .expect("view menu");

    let history_menu = Submenu::with_items(
        "History",
        true,
        &[
            &MenuItem::with_id("nav_back", "Back", true, accel(cmd, Code::BracketLeft)),
            &MenuItem::with_id("nav_forward", "Forward", true, accel(cmd, Code::BracketRight)),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("reopen_closed", "Reopen Closed Tab", true, accel(cmd_shift, Code::KeyT)),
            &MenuItem::with_id("open_history", "Show All History", true, accel(cmd, Code::KeyY)),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("open_clear_data", "Clear Browsing Data...", true, None),
        ],
    )
    .expect("history menu");

    let bookmarks_menu = Submenu::with_items(
        "Bookmarks",
        true,
        &[
            &MenuItem::with_id("toggle_bookmark", "Bookmark This Page", true, accel(cmd, Code::KeyD)),
            &MenuItem::with_id("open_home", "Home & Bookmarks", true, None),
            &MenuItem::with_id("open_migrate", "Import from Another Browser...", true, accel(cmd_shift, Code::KeyM)),
        ],
    )
    .expect("bookmarks menu");

    let spaces_menu = Submenu::with_items(
        "Spaces",
        true,
        &[
            &MenuItem::with_id("all_tabs", "All Tabs Across Spaces", true, accel(cmd_shift, Code::Backslash)),
            &MenuItem::with_id("duplicate_tab", "Duplicate Current Tab", true, None),
            &MenuItem::with_id("toggle_pin_tab", "Pin / Unpin Current Tab", true, None),
            &MenuItem::with_id("rename_active_tab", "Rename Current Tab", true, None),
            &MenuItem::with_id("sleep_active_tab", "Sleep Current Tab (0 MB)", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("close_other_tabs", "Close Other Tabs", true, None),
            &MenuItem::with_id("close_tabs_below", "Close Tabs Below", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("toggle_split", "Split View", true, None),
            &MenuItem::with_id("toggle_notes", "Encrypted Notes", true, accel(cmd_shift, Code::KeyN)),
            &MenuItem::with_id("open_peek", "Peek Preview", true, None),
            &MenuItem::with_id("open_mini", "Mini Window", true, accel(Modifiers::ALT, Code::KeyN)),
        ],
    )
    .expect("spaces menu");

    let tools_menu = Submenu::with_items(
        "Tools",
        true,
        &[
            &MenuItem::with_id("command_bar", "Command Bar...", true, accel(cmd, Code::KeyK)),
            &MenuItem::with_id("switch_engine", "Switch Active Tab Core", true, accel(cmd_shift, Code::KeyE)),
            &MenuItem::with_id("open_extensions", "Extensions", true, None),
            &MenuItem::with_id("open_ram", "RAM Monitor", true, None),
            &MenuItem::with_id("open_downloads", "Downloads", true, accel(cmd_alt, Code::KeyL)),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("devtools", "Developer Tools", true, accel(cmd_alt, Code::KeyI)),
        ],
    )
    .expect("tools menu");

    let window_menu = Submenu::with_items(
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(None),
            &PredefinedMenuItem::zoom(None),
            &MenuItem::with_id("toggle_always_on_top", "Keep on Top", true, None),
            &PredefinedMenuItem::separator(),
            &PredefinedMenuItem::bring_all_to_front(None),
        ],
    )
    .expect("window menu");

    let help_menu = Submenu::with_items(
        "Help",
        true,
        &[
            &MenuItem::with_id("open_welcome", "Welcome Tutorial", true, None),
            &MenuItem::with_id("open_shortcuts", "Keyboard Shortcuts", true, None),
            &MenuItem::with_id("open_whats_new", "What's New", true, None),
            &MenuItem::with_id("open_home", "Vela Home", true, None),
            &PredefinedMenuItem::separator(),
            &MenuItem::with_id("check_updates", "Check for Updates...", true, None),
            &MenuItem::with_id("report_problem", "Report a Problem on GitHub...", true, None),
        ],
    )
    .expect("help menu");

    let menu = Menu::new();
    let _ = menu.append_items(&[
        &app_menu,
        &file_menu,
        &edit_menu,
        &view_menu,
        &history_menu,
        &bookmarks_menu,
        &spaces_menu,
        &tools_menu,
        &window_menu,
        &help_menu,
    ]);
    menu.init_for_nsapp();
    window_menu.set_as_windows_menu_for_nsapp();
    help_menu.set_as_help_menu_for_nsapp();

    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |ev: MenuEvent| {
        let _ = proxy.send_event(crate::cli::UserEvent::Shortcut(ev.id().0.clone()));
    })));
    menu
}

pub fn pick_path_native(folder: bool, title: &str) -> Option<String> {
    let escaped = title.replace('\\', "\\\\").replace('"', "\\\"");
    let script = if folder {
        format!("POSIX path of (choose folder with prompt \"{escaped}\")")
    } else {
        format!("POSIX path of (choose file with prompt \"{escaped}\")")
    };
    let out = std::process::Command::new("osascript")
        .args(["-e", &script])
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
    let esc_title = title.replace('\\', "\\\\").replace('"', "\\\"");
    let esc_name = default_name.replace('\\', "\\\\").replace('"', "\\\"");
    let loc_clause = if let Some(dir) = default_dir {
        let esc_dir = dir.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
        format!(" default location (POSIX file \"{esc_dir}\")")
    } else {
        String::new()
    };
    let script = format!(
        "POSIX path of (choose file name with prompt \"{esc_title}\" default name \"{esc_name}\"{loc_clause})"
    );
    let out = std::process::Command::new("osascript")
        .args(["-e", &script])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(s) }
}

pub fn copy_image_file_native(path: &std::path::Path) -> bool {
    let esc = path.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(
        "try\nset the clipboard to (read (POSIX file \"{esc}\") as «class PNGf»)\non error\nset the clipboard to (read (POSIX file \"{esc}\") as TIFF picture)\nend try"
    );
    std::process::Command::new("osascript")
        .args(["-e", &script])
        .status()
        .is_ok_and(|s| s.success())
}

pub fn open_external_url(url: &str) -> bool {
    std::process::Command::new("open")
        .arg(url)
        .spawn()
        .is_ok()
}

pub fn ensure_healthy_webview2_runtime() -> Result<Option<std::path::PathBuf>, String> {
    Ok(None)
}

pub fn show_webview2_fatal_error(detail: &str) {
    eprintln!("Vela startup error: {detail}");
}

#[link(name = "LocalAuthentication", kind = "framework")]
unsafe extern "C" {}

#[link(name = "WebKit", kind = "framework")]
unsafe extern "C" {}

/// Queries macOS `LocalAuthentication` (`LAContext`) availability for unlocking the local Vault.
/// Returns `(available, mode)` where `mode` is `"touch_id"`, `"password_fallback"`, or `"unavailable"`.
pub fn vault_os_auth_capability() -> (bool, &'static str) {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSError;

    let Some(cls) = AnyClass::get(c"LAContext") else {
        return (false, "unavailable");
    };
    unsafe {
        let raw: *mut AnyObject = msg_send![cls, new];
        if raw.is_null() {
            return (false, "unavailable");
        }
        let mut err_bio: *mut NSError = std::ptr::null_mut();
        let can_bio: bool = msg_send![raw, canEvaluatePolicy: 1isize, error: &mut err_bio];
        if can_bio {
            let _: () = msg_send![raw, release];
            return (true, "touch_id");
        }
        let mut err_owner: *mut NSError = std::ptr::null_mut();
        let can_owner: bool = msg_send![raw, canEvaluatePolicy: 2isize, error: &mut err_owner];
        let _: () = msg_send![raw, release];
        if can_owner {
            (true, "password_fallback")
        } else {
            (false, "unavailable")
        }
    }
}

/// Prompts the user with macOS Touch ID / password via `LAContext` (`LAPolicyDeviceOwnerAuthentication`).
pub fn prompt_vault_os_auth(
    reason: &str,
    on_done: impl FnOnce(Result<(), String>) + Send + 'static,
) {
    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject, Bool};
    use objc2_foundation::{NSError, NSString};
    use std::sync::{Arc, Mutex};

    let Some(cls) = AnyClass::get(c"LAContext") else {
        on_done(Err("LocalAuthentication LAContext unavailable".to_string()));
        return;
    };
    let cb_slot: Arc<Mutex<Option<Box<dyn FnOnce(Result<(), String>) + Send>>>> =
        Arc::new(Mutex::new(Some(Box::new(on_done))));
    let reason_ns = NSString::from_str(reason);
    let block = RcBlock::new(move |success: Bool, err: *mut NSError| {
        let Some(cb) = cb_slot.lock().ok().and_then(|mut g| g.take()) else {
            return;
        };
        if success.as_bool() {
            cb(Ok(()));
        } else if !err.is_null() {
            let desc = unsafe { (&*err).localizedDescription().to_string() };
            cb(Err(desc));
        } else {
            cb(Err("Authentication cancelled".to_string()));
        }
    });
    unsafe {
        let raw: *mut AnyObject = msg_send![cls, new];
        if raw.is_null() {
            return;
        }
        let _: () = msg_send![
            raw,
            evaluatePolicy: 2isize,
            localizedReason: &*reason_ns,
            reply: &*block
        ];
        let _: () = msg_send![raw, release];
    }
}

/// Runs an empirical diagnostic probe for macOS `LAContext` (P2 #15) and `WKWebExtension` (P2 #14).
/// Prints JSON to stdout and exits without starting the browser GUI.
pub fn run_macos_api_probe() {
    use block2::RcBlock;
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::{NSDate, NSError, NSProcessInfo, NSRunLoop, NSString, NSURL};
    use serde_json::json;
    use std::sync::{Arc, Mutex};

    let os_version = {
        let info = NSProcessInfo::processInfo();
        info.operatingSystemVersionString().to_string()
    };

    // --- LAContext probe (P2 #15) ---
    let lacontext_report = unsafe {
        if let Some(cls) = AnyClass::get(c"LAContext") {
            let raw: *mut AnyObject = msg_send![cls, new];
            if raw.is_null() {
                json!({ "class_present": true, "alloc_ok": false })
            } else {
                let mut e1: *mut NSError = std::ptr::null_mut();
                let bio_ok: bool = msg_send![raw, canEvaluatePolicy: 1isize, error: &mut e1];
                let bio_err = if !e1.is_null() {
                    Some((&*e1).localizedDescription().to_string())
                } else {
                    None
                };
                let mut e2: *mut NSError = std::ptr::null_mut();
                let owner_ok: bool = msg_send![raw, canEvaluatePolicy: 2isize, error: &mut e2];
                let owner_err = if !e2.is_null() {
                    Some((&*e2).localizedDescription().to_string())
                } else {
                    None
                };
                let biometry_type: isize = msg_send![raw, biometryType];
                let _: () = msg_send![raw, release];
                json!({
                    "class_present": true,
                    "biometrics_policy_ok": bio_ok,
                    "biometrics_error": bio_err,
                    "device_owner_policy_ok": owner_ok,
                    "device_owner_error": owner_err,
                    "biometry_type": biometry_type
                })
            }
        } else {
            json!({ "class_present": false })
        }
    };

    // --- WKWebExtension probe (P2 #14) ---
    let cls_ext = AnyClass::get(c"WKWebExtension");
    let cls_ctx = AnyClass::get(c"WKWebExtensionContext");
    let cls_ctrl = AnyClass::get(c"WKWebExtensionController");
    let cls_ctrl_cfg = AnyClass::get(c"WKWebExtensionControllerConfiguration");
    let cls_wv_cfg = AnyClass::get(c"WKWebViewConfiguration");

    let mut wkext_load_ok = false;
    let mut wkext_load_error: Option<String> = None;
    let mut wkext_context_created = false;
    let mut wkext_controller_created = false;
    let mut wkext_controller_load_ok = false;
    let mut wkext_controller_load_error: Option<String> = None;
    let mut cfg_has_setter = false;

    if let (Some(c_ext), Some(c_ctx), Some(c_ctrl), Some(c_ctrl_cfg)) =
        (cls_ext, cls_ctx, cls_ctrl, cls_ctrl_cfg)
    {
        if let Some(c_cfg) = cls_wv_cfg {
            cfg_has_setter = unsafe {
                let raw_cfg: *mut AnyObject = msg_send![c_cfg, new];
                let sel = objc2::sel!(setWebExtensionController:);
                let ok: bool = msg_send![raw_cfg, respondsToSelector: sel];
                let _: () = msg_send![raw_cfg, release];
                ok
            };
        }

        let probe_dir = std::path::PathBuf::from("/tmp/vela-wkwebext-probe");
        let _ = std::fs::remove_dir_all(&probe_dir);
        let _ = std::fs::create_dir_all(&probe_dir);
        let manifest = r#"{"manifest_version":3,"name":"Vela Probe","version":"1.0.0","content_scripts":[{"matches":["<all_urls>"],"js":["content.js"]}]}"#;
        let _ = std::fs::write(probe_dir.join("manifest.json"), manifest);
        let _ = std::fs::write(probe_dir.join("content.js"), "console.log('vela probe');");

        let dir_ns = NSString::from_str(&probe_dir.to_string_lossy());
        let base_url = NSURL::fileURLWithPath_isDirectory(&dir_ns, true);
        let result_slot: Arc<Mutex<Option<(usize, Option<String>)>>> = Arc::new(Mutex::new(None));
        let slot_cb = Arc::clone(&result_slot);
        let block = RcBlock::new(move |ext: *mut AnyObject, err: *mut NSError| {
            let err_s = if !err.is_null() {
                Some(unsafe { (&*err).localizedDescription().to_string() })
            } else {
                None
            };
            if !ext.is_null() {
                unsafe {
                    let _: () = msg_send![ext, retain];
                }
            }
            if let Ok(mut g) = slot_cb.lock() {
                *g = Some((ext as usize, err_s));
            }
        });
        unsafe {
            let _: () = msg_send![
                c_ext,
                extensionWithResourceBaseURL: &*base_url,
                completionHandler: &*block
            ];
            let rl = NSRunLoop::currentRunLoop();
            let start = std::time::Instant::now();
            while start.elapsed() < std::time::Duration::from_secs(5) {
                if result_slot.lock().ok().is_some_and(|g| g.is_some()) {
                    break;
                }
                let next = NSDate::dateWithTimeIntervalSinceNow(0.05);
                rl.runUntilDate(&next);
            }
            let got = result_slot.lock().ok().and_then(|mut g| g.take());
            if let Some((ext_addr, err_s)) = got {
                wkext_load_error = err_s;
                if ext_addr != 0 {
                    wkext_load_ok = true;
                    let ext_ptr = ext_addr as *mut AnyObject;
                    let ctx_ptr: *mut AnyObject = msg_send![c_ctx, contextForExtension: ext_ptr];
                    if !ctx_ptr.is_null() {
                        wkext_context_created = true;
                        let ctrl_cfg: *mut AnyObject = msg_send![c_ctrl_cfg, defaultConfiguration];
                        let ctrl_alloc: *mut AnyObject = msg_send![c_ctrl, alloc];
                        let ctrl_ptr: *mut AnyObject =
                            msg_send![ctrl_alloc, initWithConfiguration: ctrl_cfg];
                        if !ctrl_ptr.is_null() {
                            wkext_controller_created = true;
                            let mut load_err: *mut NSError = std::ptr::null_mut();
                            let ok: bool = msg_send![
                                ctrl_ptr,
                                loadExtensionContext: ctx_ptr,
                                error: &mut load_err
                            ];
                            wkext_controller_load_ok = ok;
                            if !load_err.is_null() {
                                wkext_controller_load_error =
                                    Some((&*load_err).localizedDescription().to_string());
                            }
                            let _: () = msg_send![ctrl_ptr, release];
                        }
                    }
                    let _: () = msg_send![ext_ptr, release];
                }
            } else {
                wkext_load_error = Some("Timed out waiting for extensionWithResourceBaseURL".to_string());
            }
        }
        let _ = std::fs::remove_dir_all(&probe_dir);
    }

    // --- WKContentRuleListStore compile probe (P0 #5) ---
    let wk_rulelist_report = unsafe {
        if let Some(store_cls) = AnyClass::get(c"WKContentRuleListStore") {
            let store: *mut AnyObject = msg_send![store_cls, defaultStore];
            if store.is_null() {
                json!({ "class_present": true, "default_store": false })
            } else {
                let ident = NSString::from_str("vela-probe-rulelist-v1");
                let sample = NSString::from_str(
                    r#"[{"trigger":{"url-filter":"^https?://([^/]+\\.)?doubleclick\\.net[:/]","load-type":["third-party"]},"action":{"type":"block"}}]"#,
                );
                let slot: Arc<Mutex<Option<(bool, Option<String>)>>> = Arc::new(Mutex::new(None));
                let slot_cb = Arc::clone(&slot);
                let block = RcBlock::new(move |list: *mut AnyObject, err: *mut NSError| {
                    let err_s = if !err.is_null() {
                        Some((&*err).localizedDescription().to_string())
                    } else {
                        None
                    };
                    if let Ok(mut g) = slot_cb.lock() {
                        *g = Some((!list.is_null() && err.is_null(), err_s));
                    }
                });
                let start = std::time::Instant::now();
                let _: () = msg_send![
                    store,
                    compileContentRuleListForIdentifier: &*ident,
                    encodedContentRuleList: &*sample,
                    completionHandler: &*block
                ];
                let rl = NSRunLoop::currentRunLoop();
                while start.elapsed() < std::time::Duration::from_secs(5) {
                    if slot.lock().ok().is_some_and(|g| g.is_some()) {
                        break;
                    }
                    let next = NSDate::dateWithTimeIntervalSinceNow(0.05);
                    rl.runUntilDate(&next);
                }
                let elapsed_ms = start.elapsed().as_millis() as u64;
                let (ok, err_s) = slot
                    .lock()
                    .ok()
                    .and_then(|mut g| g.take())
                    .unwrap_or((false, Some("Timed out compiling WKContentRuleList".to_string())));
                json!({
                    "class_present": true,
                    "compile_ok": ok,
                    "compile_ms": elapsed_ms,
                    "compile_error": err_s
                })
            }
        } else {
            json!({ "class_present": false })
        }
    };

    let report = json!({
        "platform": "macos",
        "os_version": os_version,
        "lacontext": lacontext_report,
        "wkcontentrulelist": wk_rulelist_report,
        "wkwebextension": {
            "WKWebExtension_class": cls_ext.is_some(),
            "WKWebExtensionContext_class": cls_ctx.is_some(),
            "WKWebExtensionController_class": cls_ctrl.is_some(),
            "WKWebExtensionControllerConfiguration_class": cls_ctrl_cfg.is_some(),
            "WKWebViewConfiguration_setWebExtensionController": cfg_has_setter,
            "extension_loaded_from_unpacked_mv3": wkext_load_ok,
            "extension_load_error": wkext_load_error,
            "context_created": wkext_context_created,
            "controller_created": wkext_controller_created,
            "controller_load_context_ok": wkext_controller_load_ok,
            "controller_load_context_error": wkext_controller_load_error,
            "wry_0_58_2_blocker": "wry 0.58.2 creates WKWebViewConfiguration internally inside WebViewBuilder::build_as_child and does not expose a hook to set webExtensionController before WKWebView initWithFrame:configuration:."
        }
    });
    println!("{}", serde_json::to_string_pretty(&report).unwrap_or_else(|_| report.to_string()));
}
