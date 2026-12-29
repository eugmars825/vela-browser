use std::net::TcpListener;
use std::path::{Path, PathBuf};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum GeckoError {
    #[error("firefox binary not found")]
    NotFound,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}

pub struct GeckoProfileManager;

impl GeckoProfileManager {
    pub const USER_JS: &'static str = r#"// Vela Browser: Low-RAM Chromeless Gecko Profile
user_pref("toolkit.legacyUserProfileCustomizations.stylesheets", true);
user_pref("browser.tabs.inTitlebar", 0);
user_pref("browser.tabs.drawInTitlebar", false);
user_pref("widget.windows.mica", false);
user_pref("browser.compactmode.show", true);

// Disable browser self-updater inside Vela's profile (Vela manages its own copy)
user_pref("app.update.auto", false);
user_pref("app.update.enabled", false);

// Low-RAM process & cache caps
user_pref("dom.ipc.processCount", 2);
user_pref("dom.ipc.processCount.webIsolated", 1);
user_pref("browser.sessionhistory.max_total_viewers", 0);
user_pref("browser.sessionhistory.max_entries", 12);
user_pref("browser.cache.memory.capacity", 16384);
user_pref("browser.cache.disk.capacity", 102400);
user_pref("image.mem.surfacecache.max_size_kb", 32768);
user_pref("image.mem.decode_bytes_at_a_time", 16384);
user_pref("media.memory_cache_max_size", 8192);
user_pref("browser.tabs.unloadOnLowMemory", true);
user_pref("javascript.options.mem.high_water_mark", 64);

// Built-in strict tracker blocking
user_pref("privacy.trackingprotection.enabled", true);
user_pref("privacy.trackingprotection.socialtracking.enabled", true);
user_pref("browser.contentblocking.category", "strict");

// Zero background bloat / popups / telemetry
user_pref("browser.launcherProcess.enabled", false);
user_pref("toolkit.winRegisterApplicationRestart", false);
user_pref("browser.shell.checkDefaultBrowser", false);
user_pref("browser.startup.homepage_override.mstone", "ignore");
user_pref("browser.startup.page", 0);
user_pref("browser.startup.homepage", "about:blank");
user_pref("browser.aboutwelcome.enabled", false);
user_pref("browser.newtabpage.enabled", false);
user_pref("browser.newtabpage.activity-stream.feeds.telemetry", false);
user_pref("browser.newtabpage.activity-stream.telemetry", false);
user_pref("extensions.pocket.enabled", false);
user_pref("datareporting.healthreport.uploadEnabled", false);
user_pref("datareporting.policy.dataSubmissionEnabled", false);
user_pref("toolkit.telemetry.enabled", false);
user_pref("toolkit.telemetry.unified", false);
user_pref("toolkit.telemetry.archive.enabled", false);
user_pref("browser.sessionstore.resume_from_crash", false);
user_pref("browser.sessionstore.max_resumed_crashes", 0);
user_pref("toolkit.startup.max_resumed_crashes", -1);
user_pref("browser.warnOnQuit", false);
user_pref("browser.tabs.warnOnClose", false);
user_pref("browser.tabs.warnOnCloseOtherTabs", false);
user_pref("browser.sessionstore.max_tabs_undo", 0);
user_pref("remote.active-protocols", 1);
user_pref("browser.download.useDownloadDir", true);
// BiDi is local UI IPC for human browsing, not test automation.
user_pref("dom.webdriver.enabled", false);
"#;

    pub const USER_CHROME_CSS: &'static str = r#"/* Vela Browser: Collapse all Firefox chrome so Vela owns the UI */
#titlebar,
#TabsToolbar,
#nav-bar,
#PersonalToolbar,
#navigator-toolbox,
#sidebar-box,
#sidebar-splitter,
#statuspanel,
#notification-popup-box,
#toolbar-menubar,
.titlebar-buttonbox-container {
  visibility: collapse !important;
  min-height: 0 !important;
  max-height: 0 !important;
  height: 0 !important;
  padding: 0 !important;
  margin: 0 !important;
  border: 0 !important;
  overflow: hidden !important;
}

:root {
  --tab-min-height: 0px !important;
  --toolbarbutton-outer-padding: 0px !important;
}

#appcontent,
#browser,
#tabbrowser-tabbox,
#tabbrowser-tabpanels {
  margin: 0 !important;
  padding: 0 !important;
  border: 0 !important;
}
"#;

    pub fn prepare_profile(data_dir: &Path) -> Result<PathBuf, GeckoError> {
        let profile_dir = data_dir.join("profiles").join("firefox-core");
        let chrome_dir = profile_dir.join("chrome");
        std::fs::create_dir_all(&chrome_dir)?;
        std::fs::write(profile_dir.join("user.js"), Self::USER_JS)?;
        std::fs::write(chrome_dir.join("userChrome.css"), Self::USER_CHROME_CSS)?;
        // Remove stale sessionstore and crash markers so Firefox always opens clean without dialogs.
        for stale in [
            "sessionstore.jsonlz4",
            "sessionstore-backups/recovery.jsonlz4",
            ".startup-incomplete",
        ] {
            let p = profile_dir.join(stale);
            if p.is_file() {
                let _ = std::fs::remove_file(p);
            }
        }
        Ok(profile_dir)
    }

    pub fn pick_free_port() -> Result<u16, GeckoError> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        Ok(listener.local_addr()?.port())
    }
}

pub fn detect_managed_firefox_binary(data_dir: &Path) -> Option<PathBuf> {
    let base = data_dir.join("engines").join("firefox");
    #[cfg(target_os = "windows")]
    let candidates = [base.join("core").join("firefox.exe"), base.join("firefox.exe")];
    #[cfg(target_os = "macos")]
    let candidates = [
        base.join("Firefox.app")
            .join("Contents")
            .join("MacOS")
            .join("firefox"),
    ];
    #[cfg(target_os = "linux")]
    let candidates = [base.join("firefox").join("firefox"), base.join("firefox")];
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    let candidates: [PathBuf; 0] = [];
    candidates.into_iter().find(|p| p.is_file())
}

pub fn detect_system_firefox_binary() -> Option<PathBuf> {
    if std::env::var("VELA_GECKO_SKIP_SYSTEM").ok().as_deref() == Some("1") {
        return None;
    }
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        candidates.push(PathBuf::from(r"C:\Program Files\Mozilla Firefox\firefox.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Mozilla Firefox\firefox.exe"));
        if let Some(local) = dirs::data_local_dir() {
            candidates.push(local.join("Mozilla Firefox").join("firefox.exe"));
        }
        if let Some(path_env) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_env) {
                candidates.push(dir.join("firefox.exe"));
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        candidates.push(PathBuf::from("/Applications/Firefox.app/Contents/MacOS/firefox"));
        if let Some(home) = dirs::home_dir() {
            candidates.push(home.join("Applications/Firefox.app/Contents/MacOS/firefox"));
        }
        candidates.push(PathBuf::from("/Applications/Firefox Developer Edition.app/Contents/MacOS/firefox"));
        candidates.push(PathBuf::from("/Applications/LibreWolf.app/Contents/MacOS/librewolf"));
    }

    #[cfg(target_os = "linux")]
    {
        for p in [
            "/usr/bin/firefox",
            "/usr/lib/firefox/firefox",
            "/usr/bin/firefox-esr",
            "/snap/bin/firefox",
            "/usr/bin/librewolf",
        ] {
            candidates.push(PathBuf::from(p));
        }
        if let Some(path_env) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_env) {
                candidates.push(dir.join("firefox"));
            }
        }
    }

    candidates.into_iter().find(|p| p.is_file())
}

pub fn detect_firefox_binary() -> Option<PathBuf> {
    detect_system_firefox_binary()
}

pub fn parse_firefox_version_from_ini(text: &str) -> Option<String> {
    let mut in_app = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_app = trimmed.eq_ignore_ascii_case("[App]");
            continue;
        }
        if in_app
            && let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("Version")
        {
            let ver = v.trim();
            if !ver.is_empty() {
                return Some(ver.to_string());
            }
        }
    }
    // Fallback if file omits section headers
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some((k, v)) = trimmed.split_once('=')
            && k.trim().eq_ignore_ascii_case("Version")
        {
            let ver = v.trim();
            if !ver.is_empty() && ver.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                return Some(ver.to_string());
            }
        }
    }
    None
}

pub fn read_firefox_version(bin: &Path) -> Option<String> {
    let mut ini_candidates: Vec<PathBuf> = Vec::new();
    if let Some(parent) = bin.parent() {
        ini_candidates.push(parent.join("application.ini"));
        // macOS bundle: Firefox.app/Contents/MacOS/firefox -> Contents/Resources/application.ini
        if let Some(contents) = parent.parent() {
            ini_candidates.push(contents.join("Resources").join("application.ini"));
        }
    }
    for ini in ini_candidates {
        if ini.is_file()
            && let Ok(text) = std::fs::read_to_string(&ini)
            && let Some(ver) = parse_firefox_version_from_ini(&text)
        {
            return Some(ver);
        }
    }
    // Fallback: invoke `<bin> --version`
    let mut cmd = std::process::Command::new(bin);
    cmd.arg("--version");
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    let stdout = String::from_utf8_lossy(&out.stdout);
    let combined = if stdout.trim().is_empty() {
        String::from_utf8_lossy(&out.stderr).to_string()
    } else {
        stdout.to_string()
    };
    for tok in combined.split_whitespace() {
        let clean = tok.trim_matches(|c: char| !c.is_ascii_alphanumeric() && c != '.');
        if clean.chars().next().is_some_and(|c| c.is_ascii_digit()) && clean.contains('.') {
            return Some(clean.to_string());
        }
    }
    None
}

pub fn detect_chromium_binary() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();

    #[cfg(target_os = "windows")]
    {
        candidates.push(PathBuf::from(r"C:\Program Files\Google\Chrome\Application\chrome.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe"));
        candidates.push(PathBuf::from(r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe"));
    }

    #[cfg(target_os = "macos")]
    {
        for p in [
            "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
            "/Applications/Chromium.app/Contents/MacOS/Chromium",
            "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser",
            "/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge",
        ] {
            candidates.push(PathBuf::from(p));
        }
    }

    #[cfg(target_os = "linux")]
    {
        for p in [
            "/usr/bin/google-chrome",
            "/usr/bin/google-chrome-stable",
            "/usr/bin/chromium",
            "/usr/bin/chromium-browser",
            "/usr/bin/brave-browser",
            "/usr/bin/microsoft-edge",
            "/snap/bin/chromium",
        ] {
            candidates.push(PathBuf::from(p));
        }
        if let Some(path_env) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_env) {
                for bin in ["google-chrome", "chromium", "chromium-browser", "brave-browser"] {
                    candidates.push(dir.join(bin));
                }
            }
        }
    }

    candidates.into_iter().find(|p| p.is_file())
}
