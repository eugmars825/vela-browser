use crate::models::DetectedBrowserProfile;
use std::path::{Path, PathBuf};

pub struct BrowserDetector;

impl BrowserDetector {
    pub fn detect_all() -> Vec<DetectedBrowserProfile> {
        let mut out = Vec::new();

        for (browser, root, family) in chromium_roots() {
            if !root.is_dir() {
                continue;
            }
            // Arc stores StorableSidebar.json directly in User Data root
            let arc_sidebar = root.join("StorableSidebar.json");
            let has_arc_sidebar = arc_sidebar.is_file();

            for prof_name in find_chromium_profiles(&root) {
                let p = root.join(&prof_name);
                if let Some(d) = inspect_chromium_profile(&browser, family, &root, &prof_name, &p, has_arc_sidebar) {
                    out.push(d);
                }
            }
            // Handle Arc root-only StorableSidebar.json if no Default subdir
            if has_arc_sidebar && find_chromium_profiles(&root).is_empty() {
                out.push(DetectedBrowserProfile {
                    id: format!("arc-root"),
                    browser_name: browser,
                    engine_family: "arc".to_string(),
                    profile_name: "Default".to_string(),
                    profile_path: root.to_string_lossy().to_string(),
                    user_data_root: root.to_string_lossy().to_string(),
                    is_running: root.join("lockfile").exists(),
                    has_bookmarks: true,
                    has_history: false,
                    has_cookies: false,
                    has_passwords: false,
                    has_open_tabs: true,
                    has_extensions: false,
                    has_autofill: false,
                    has_search_engines: false,
                    has_permissions: false,
                    has_arc_sidebar: true,
                });
            }
        }

        for (browser, root) in firefox_roots() {
            if !root.is_dir() {
                continue;
            }
            for (name, p) in find_firefox_profiles(&root) {
                if let Some(d) = inspect_firefox_profile(&browser, &root, &name, &p) {
                    out.push(d);
                }
            }
        }

        #[cfg(target_os = "macos")]
        if let Some(home) = dirs::home_dir() {
            let safari = home.join("Library/Safari");
            if safari.join("Bookmarks.plist").is_file() || safari.join("History.db").is_file() {
                out.push(DetectedBrowserProfile {
                    id: "safari-default".to_string(),
                    browser_name: "Safari".to_string(),
                    engine_family: "safari".to_string(),
                    profile_name: "Default".to_string(),
                    profile_path: safari.to_string_lossy().to_string(),
                    user_data_root: safari.to_string_lossy().to_string(),
                    is_running: false,
                    has_bookmarks: safari.join("Bookmarks.plist").is_file(),
                    has_history: safari.join("History.db").is_file(),
                    has_cookies: false,
                    has_passwords: false,
                    has_open_tabs: false,
                    has_extensions: false,
                    has_autofill: false,
                    has_search_engines: false,
                    has_permissions: false,
                    has_arc_sidebar: false,
                });
            }
        }

        out
    }

    pub fn detect_custom(path: &Path) -> Option<DetectedBrowserProfile> {
        if !path.is_dir() {
            return None;
        }
        let name = path
            .file_name()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Custom".to_string());
        if path.join("places.sqlite").is_file() || path.join("cookies.sqlite").is_file() {
            return inspect_firefox_profile("Custom Firefox", path, &name, path);
        }
        if path.join("Bookmarks.plist").is_file() {
            return Some(DetectedBrowserProfile {
                id: format!("custom-safari-{name}"),
                browser_name: "Custom Safari".to_string(),
                engine_family: "safari".to_string(),
                profile_name: name,
                profile_path: path.to_string_lossy().to_string(),
                user_data_root: path.to_string_lossy().to_string(),
                is_running: false,
                has_bookmarks: true,
                has_history: path.join("History.db").is_file(),
                has_cookies: false,
                has_passwords: false,
                has_open_tabs: false,
                has_extensions: false,
                has_autofill: false,
                has_search_engines: false,
                has_permissions: false,
                has_arc_sidebar: false,
            });
        }
        let root = path.parent().unwrap_or(path);
        let has_arc = path.join("StorableSidebar.json").is_file() || root.join("StorableSidebar.json").is_file();
        inspect_chromium_profile(
            if has_arc { "Arc" } else { "Custom Chromium" },
            if has_arc { "arc" } else { "chromium" },
            root,
            &name,
            path,
            has_arc,
        )
    }
}

fn find_chromium_profiles(root: &Path) -> Vec<String> {
    let mut list = Vec::new();
    let Ok(rd) = std::fs::read_dir(root) else {
        return list;
    };
    for e in rd.flatten() {
        let p = e.path();
        if !p.is_dir() {
            continue;
        }
        let name = e.file_name().to_string_lossy().to_string();
        if name == "Default" || name.starts_with("Profile ") {
            list.push(name);
        }
    }
    list.sort();
    list
}

fn inspect_chromium_profile(
    browser: &str,
    family: &str,
    root: &Path,
    prof_name: &str,
    p: &Path,
    has_arc_sidebar: bool,
) -> Option<DetectedBrowserProfile> {
    let has_bookmarks = p.join("Bookmarks").is_file() || has_arc_sidebar;
    let has_history = p.join("History").is_file();
    let has_cookies = p.join("Network/Cookies").is_file() || p.join("Cookies").is_file();
    let has_passwords = p.join("Login Data").is_file();
    let has_open_tabs = p.join("Sessions").is_dir() || has_arc_sidebar;
    let has_extensions = p.join("Extensions").is_dir();
    let has_autofill = p.join("Web Data").is_file();
    let has_search_engines = p.join("Web Data").is_file();
    let has_permissions = p.join("Preferences").is_file();
    if !(has_bookmarks || has_history || has_cookies || has_passwords || has_open_tabs) {
        return None;
    }
    Some(DetectedBrowserProfile {
        id: format!("{}-{prof_name}", browser.to_ascii_lowercase().replace(' ', "-")),
        browser_name: browser.to_string(),
        engine_family: family.to_string(),
        profile_name: prof_name.to_string(),
        profile_path: p.to_string_lossy().to_string(),
        user_data_root: root.to_string_lossy().to_string(),
        is_running: root.join("lockfile").exists() || p.join("LOCK").exists(),
        has_bookmarks,
        has_history,
        has_cookies,
        has_passwords,
        has_open_tabs,
        has_extensions,
        has_autofill,
        has_search_engines,
        has_permissions,
        has_arc_sidebar,
    })
}

pub fn find_firefox_profiles(root: &Path) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let ini = root.join("profiles.ini");
    if ini.is_file()
        && let Ok(text) = std::fs::read_to_string(&ini)
    {
        let mut cur_name: Option<String> = None;
        let mut cur_path: Option<String> = None;
        let mut cur_rel = true;
        let flush = |n: &mut Option<String>, p: &mut Option<String>, rel: bool, list: &mut Vec<(String, PathBuf)>| {
            if let Some(path_str) = p.take() {
                let full = if rel {
                    root.join(&path_str)
                } else {
                    PathBuf::from(&path_str)
                };
                if full.is_dir() {
                    let label = n.take().unwrap_or_else(|| {
                        full.file_name()
                            .map(|s| s.to_string_lossy().to_string())
                            .unwrap_or_else(|| "default".to_string())
                    });
                    list.push((label, full));
                }
            }
            *n = None;
        };
        for line in text.lines() {
            let t = line.trim();
            if t.starts_with('[') {
                flush(&mut cur_name, &mut cur_path, cur_rel, &mut out);
                cur_rel = true;
            } else if let Some(v) = t.strip_prefix("Name=") {
                cur_name = Some(v.to_string());
            } else if let Some(v) = t.strip_prefix("Path=") {
                cur_path = Some(v.to_string());
            } else if let Some(v) = t.strip_prefix("IsRelative=") {
                cur_rel = v.trim() != "0";
            }
        }
        flush(&mut cur_name, &mut cur_path, cur_rel, &mut out);
    }
    if out.is_empty() && root.join("Profiles").is_dir()
        && let Ok(rd) = std::fs::read_dir(root.join("Profiles"))
    {
        for e in rd.flatten() {
            if e.path().is_dir() {
                out.push((e.file_name().to_string_lossy().to_string(), e.path()));
            }
        }
    }
    out
}

fn inspect_firefox_profile(
    browser: &str,
    root: &Path,
    prof_name: &str,
    p: &Path,
) -> Option<DetectedBrowserProfile> {
    let has_places = p.join("places.sqlite").is_file();
    let has_cookies = p.join("cookies.sqlite").is_file();
    let has_passwords = p.join("logins.json").is_file();
    let has_open_tabs = p.join("sessionstore-backups/recovery.jsonlz4").is_file()
        || p.join("sessionstore.jsonlz4").is_file();
    let has_extensions = p.join("extensions.json").is_file() || p.join("extensions").is_dir();
    let has_autofill = p.join("formhistory.sqlite").is_file();
    let has_search_engines = p.join("search.json.mozlz4").is_file();
    let has_permissions = p.join("permissions.sqlite").is_file();
    if !(has_places || has_cookies || has_passwords || has_open_tabs) {
        return None;
    }
    Some(DetectedBrowserProfile {
        id: format!("{}-{prof_name}", browser.to_ascii_lowercase().replace(' ', "-")),
        browser_name: browser.to_string(),
        engine_family: "firefox".to_string(),
        profile_name: prof_name.to_string(),
        profile_path: p.to_string_lossy().to_string(),
        user_data_root: root.to_string_lossy().to_string(),
        is_running: p.join("parent.lock").exists() || p.join(".parentlock").exists(),
        has_bookmarks: has_places,
        has_history: has_places,
        has_cookies,
        has_passwords,
        has_open_tabs,
        has_extensions,
        has_autofill,
        has_search_engines,
        has_permissions,
        has_arc_sidebar: false,
    })
}

fn chromium_roots() -> Vec<(String, PathBuf, &'static str)> {
    let mut v = Vec::new();
    #[cfg(target_os = "windows")]
    if let Some(local) = dirs::data_local_dir() {
        v.push(("Chrome".into(), local.join(r"Google\Chrome\User Data"), "chromium"));
        v.push(("Edge".into(), local.join(r"Microsoft\Edge\User Data"), "chromium"));
        v.push(("Brave".into(), local.join(r"BraveSoftware\Brave-Browser\User Data"), "chromium"));
        v.push(("Vivaldi".into(), local.join(r"Vivaldi\User Data"), "chromium"));
        v.push(("Chromium".into(), local.join(r"Chromium\User Data"), "chromium"));
        // Arc for Windows (MSIX package path)
        let pkgs = local.join("Packages");
        if let Ok(rd) = std::fs::read_dir(&pkgs) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with("TheBrowserCompany.Arc_") {
                    v.push(("Arc".into(), e.path().join(r"LocalCache\Local\Arc\User Data"), "arc"));
                }
            }
        }
        if let Some(roam) = dirs::config_dir() {
            v.push(("Opera".into(), roam.join(r"Opera Software\Opera Stable"), "chromium"));
            v.push(("Opera GX".into(), roam.join(r"Opera Software\Opera GX Stable"), "chromium"));
        }
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        let sup = home.join("Library/Application Support");
        v.push(("Chrome".into(), sup.join("Google/Chrome"), "chromium"));
        v.push(("Edge".into(), sup.join("Microsoft Edge"), "chromium"));
        v.push(("Brave".into(), sup.join("BraveSoftware/Brave-Browser"), "chromium"));
        v.push(("Arc".into(), sup.join("Arc/User Data"), "arc"));
        v.push(("Vivaldi".into(), sup.join("Vivaldi"), "chromium"));
        v.push(("Chromium".into(), sup.join("Chromium"), "chromium"));
        v.push(("Opera".into(), sup.join("com.operasoftware.Opera"), "chromium"));
    }
    #[cfg(target_os = "linux")]
    if let Some(cfg) = dirs::config_dir() {
        v.push(("Chrome".into(), cfg.join("google-chrome"), "chromium"));
        v.push(("Chromium".into(), cfg.join("chromium"), "chromium"));
        v.push(("Brave".into(), cfg.join("BraveSoftware/Brave-Browser"), "chromium"));
        v.push(("Edge".into(), cfg.join("microsoft-edge"), "chromium"));
        v.push(("Vivaldi".into(), cfg.join("vivaldi"), "chromium"));
        v.push(("Opera".into(), cfg.join("opera"), "chromium"));
    }
    v
}

fn firefox_roots() -> Vec<(String, PathBuf)> {
    let mut v = Vec::new();
    #[cfg(target_os = "windows")]
    if let Some(roam) = dirs::config_dir() {
        v.push(("Firefox".into(), roam.join(r"Mozilla\Firefox")));
        v.push(("Zen".into(), roam.join(r"zen")));
        v.push(("LibreWolf".into(), roam.join(r"librewolf")));
        v.push(("Floorp".into(), roam.join(r"Floorp")));
    }
    #[cfg(target_os = "macos")]
    if let Some(home) = dirs::home_dir() {
        let sup = home.join("Library/Application Support");
        v.push(("Firefox".into(), sup.join("Firefox")));
        v.push(("Zen".into(), sup.join("zen")));
        v.push(("LibreWolf".into(), sup.join("LibreWolf")));
        v.push(("Floorp".into(), sup.join("Floorp")));
    }
    #[cfg(target_os = "linux")]
    if let Some(home) = dirs::home_dir() {
        v.push(("Firefox".into(), home.join(".mozilla/firefox")));
        v.push(("Zen".into(), home.join(".zen")));
        v.push(("LibreWolf".into(), home.join(".librewolf")));
        v.push(("Floorp".into(), home.join(".floorp")));
    }
    v
}
