use crate::migration::crypto::{DecryptOutcome, decrypt_chromium_value, load_chromium_master_key};
use crate::migration::shadow_copy::ShadowCopy;
use crate::models::*;
use chrono::Utc;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use uuid::Uuid;

/// Converts Chromium WebKit timestamp (microseconds since 1601-01-01) to Unix milliseconds.
pub fn webkit_to_unix_ms(webkit_us: i64) -> i64 {
    if webkit_us <= 0 {
        return Utc::now().timestamp_millis();
    }
    const EPOCH_DIFF_US: i64 = 11_644_473_600_000_000;
    (webkit_us.saturating_sub(EPOCH_DIFF_US)) / 1000
}

pub fn webkit_to_unix_sec(webkit_us: i64) -> Option<i64> {
    if webkit_us <= 0 {
        return None;
    }
    const EPOCH_DIFF_US: i64 = 11_644_473_600_000_000;
    let sec = (webkit_us.saturating_sub(EPOCH_DIFF_US)) / 1_000_000;
    if sec > 0 { Some(sec) } else { None }
}

pub struct ChromiumExtracted {
    pub spaces: Vec<Space>,
    pub folders: Vec<Folder>,
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    pub open_tabs: Vec<Tab>,
    pub cookies: Vec<PortableCookie>,
    pub cookies_app_bound_skipped: usize,
    pub passwords: Vec<VaultLoginSecret>,
    pub passwords_app_bound_skipped: usize,
    pub autofill: Vec<AutofillEntry>,
    pub search_engines: Vec<SearchEngine>,
    pub extensions: Vec<ExtensionEntry>,
    pub permissions: Vec<SitePermission>,
    pub warnings: Vec<String>,
}

pub fn extract_chromium(
    profile_path: &Path,
    user_data_root: &Path,
    browser_name: &str,
    opts: &MigrationOptions,
) -> ChromiumExtracted {
    let mut out = ChromiumExtracted {
        spaces: Vec::new(),
        folders: Vec::new(),
        bookmarks: Vec::new(),
        history: Vec::new(),
        open_tabs: Vec::new(),
        cookies: Vec::new(),
        cookies_app_bound_skipped: 0,
        passwords: Vec::new(),
        passwords_app_bound_skipped: 0,
        autofill: Vec::new(),
        search_engines: Vec::new(),
        extensions: Vec::new(),
        permissions: Vec::new(),
        warnings: Vec::new(),
    };

    let Ok(shadow) = ShadowCopy::new() else {
        out.warnings.push("Failed to allocate shadow copy directory".to_string());
        return out;
    };

    // 1. Arc StorableSidebar.json (Spaces, Folders, Essentials, Pinned/Unpinned Tabs)
    if opts.import_spaces_and_bookmarks || opts.import_open_tabs {
        let arc_file = if user_data_root.join("StorableSidebar.json").is_file() {
            Some(user_data_root.join("StorableSidebar.json"))
        } else if profile_path.join("StorableSidebar.json").is_file() {
            Some(profile_path.join("StorableSidebar.json"))
        } else {
            None
        };
        if let Some(path) = arc_file
            && let Some(copied) = shadow.copy_file(&path)
            && let Ok(text) = std::fs::read_to_string(copied)
            && let Ok(json) = serde_json::from_str::<Value>(&text)
        {
            parse_arc_sidebar(&json, opts, &mut out);
        }
    }

    // 2. Bookmarks JSON
    if opts.import_spaces_and_bookmarks
        && let Some(bm_copy) = shadow.copy_file(&profile_path.join("Bookmarks"))
        && let Ok(text) = std::fs::read_to_string(bm_copy)
        && let Ok(json) = serde_json::from_str::<Value>(&text)
    {
        if let Some(roots) = json.get("roots").and_then(|v| v.as_object()) {
            for (root_name, node) in roots {
                walk_chromium_bookmarks(node, root_name, browser_name, &mut out.bookmarks);
            }
        }
    }

    // 3. History SQLite
    if opts.import_history
        && let Some(hist_copy) = shadow.copy_sqlite(&profile_path.join("History"))
        && let Ok(conn) = Connection::open_with_flags(&hist_copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
    {
        if let Ok(mut stmt) = conn.prepare(
            "SELECT url, title, visit_count, last_visit_time FROM urls ORDER BY last_visit_time DESC LIMIT 5000",
        ) && let Ok(rows) = stmt.query_map([], |r| {
            Ok(HistoryEntry {
                id: Uuid::new_v4().to_string(),
                url: r.get::<_, String>(0)?,
                title: r.get::<_, String>(1).unwrap_or_default(),
                visit_count: r.get::<_, i64>(2).unwrap_or(1),
                last_visit_ms: webkit_to_unix_ms(r.get::<_, i64>(3).unwrap_or(0)),
                favicon_url: None,
                source_browser: Some(browser_name.to_string()),
            })
        }) {
            out.history.extend(rows.flatten());
        }
    }

    let master_key = if opts.import_cookies || opts.import_passwords {
        load_chromium_master_key(user_data_root, browser_name)
    } else {
        None
    };

    // 4. Cookies SQLite
    if opts.import_cookies {
        let cookie_src = if profile_path.join("Network/Cookies").is_file() {
            profile_path.join("Network/Cookies")
        } else {
            profile_path.join("Cookies")
        };
        if let Some(c_copy) = shadow.copy_sqlite(&cookie_src)
            && let Ok(conn) = Connection::open_with_flags(&c_copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
            && let Ok(mut stmt) = conn.prepare(
                "SELECT host_key, name, value, encrypted_value, path, expires_utc, is_secure, is_httponly, samesite
                 FROM cookies LIMIT 10000",
            )
            && let Ok(rows) = stmt.query_map([], |r| {
                let host: String = r.get(0)?;
                let name: String = r.get(1)?;
                let plain: String = r.get::<_, String>(2).unwrap_or_default();
                let enc: Vec<u8> = r.get::<_, Vec<u8>>(3).unwrap_or_default();
                let path: String = r.get::<_, String>(4).unwrap_or_else(|_| "/".to_string());
                let exp: i64 = r.get::<_, i64>(5).unwrap_or(0);
                let sec: bool = r.get::<_, i64>(6).unwrap_or(0) != 0;
                let http_only: bool = r.get::<_, i64>(7).unwrap_or(0) != 0;
                let same_site: i64 = r.get::<_, i64>(8).unwrap_or(1);
                Ok((host, name, plain, enc, path, exp, sec, http_only, same_site))
            })
        {
            for item in rows.flatten() {
                let (host, name, plain, enc, path, exp, sec, http_only, ss) = item;
                let val = if !plain.is_empty() {
                    Some(plain)
                } else {
                    match decrypt_chromium_value(&enc, master_key.as_deref()) {
                        DecryptOutcome::Plain(s) => Some(s),
                        DecryptOutcome::AppBoundV20 => {
                            out.cookies_app_bound_skipped += 1;
                            None
                        }
                        DecryptOutcome::Unavailable => None,
                    }
                };
                if let Some(value) = val {
                    out.cookies.push(PortableCookie {
                        name,
                        value,
                        domain: host,
                        path,
                        expires_unix: webkit_to_unix_sec(exp),
                        is_secure: sec,
                        is_http_only: http_only,
                        same_site: match ss {
                            2 => "strict".to_string(),
                            0 => "none".to_string(),
                            _ => "lax".to_string(),
                        },
                    });
                }
            }
        }
        if out.cookies_app_bound_skipped > 0 {
            out.warnings.push(format!(
                "{} cookie(s) protected by OS App-Bound (v20) encryption were skipped. Export cookies.txt via a browser extension to import them safely.",
                out.cookies_app_bound_skipped
            ));
        }
    }

    // 5. Saved Passwords (Login Data)
    if opts.import_passwords
        && let Some(ld_copy) = shadow.copy_sqlite(&profile_path.join("Login Data"))
        && let Ok(conn) = Connection::open_with_flags(&ld_copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
        && let Ok(mut stmt) = conn.prepare(
            "SELECT origin_url, username_value, password_value, date_created FROM logins LIMIT 5000",
        )
        && let Ok(rows) = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0).unwrap_or_default(),
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, Vec<u8>>(2).unwrap_or_default(),
                r.get::<_, i64>(3).unwrap_or(0),
            ))
        })
    {
        for (origin, username, enc, created) in rows.flatten() {
            if origin.is_empty() {
                continue;
            }
            match decrypt_chromium_value(&enc, master_key.as_deref()) {
                DecryptOutcome::Plain(password) if !password.is_empty() => {
                    out.passwords.push(VaultLoginSecret {
                        id: Uuid::new_v4().to_string(),
                        origin_url: origin,
                        username,
                        password,
                        created_ms: webkit_to_unix_ms(created),
                        source_browser: Some(browser_name.to_string()),
                    });
                }
                DecryptOutcome::AppBoundV20 => {
                    out.passwords_app_bound_skipped += 1;
                }
                _ => {}
            }
        }
        if out.passwords_app_bound_skipped > 0 {
            out.warnings.push(format!(
                "{} password(s) protected by OS App-Bound (v20) encryption were skipped. Export passwords.csv from {} settings to import them into Vela Vault.",
                out.passwords_app_bound_skipped, browser_name
            ));
        }
    }

    // 6. Search Engines & Autofill (Web Data)
    if (opts.import_search_engines || opts.import_autofill)
        && let Some(wd_copy) = shadow.copy_sqlite(&profile_path.join("Web Data"))
        && let Ok(conn) = Connection::open_with_flags(&wd_copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
    {
        if opts.import_search_engines
            && let Ok(mut stmt) = conn.prepare("SELECT short_name, keyword, url FROM keywords LIMIT 200")
            && let Ok(rows) = stmt.query_map([], |r| {
                Ok(SearchEngine {
                    id: Uuid::new_v4().to_string(),
                    name: r.get::<_, String>(0).unwrap_or_default(),
                    keyword: format!("@{}", r.get::<_, String>(1).unwrap_or_default().trim_start_matches('@')),
                    url_template: r.get::<_, String>(2).unwrap_or_default().replace("{searchTerms}", "{q}"),
                    is_default: false,
                })
            })
        {
            for e in rows.flatten() {
                if !e.keyword.is_empty() && e.url_template.contains("{q}") {
                    out.search_engines.push(e);
                }
            }
        }
        if opts.import_autofill
            && let Ok(mut stmt) = conn.prepare("SELECT name, value, count FROM autofill LIMIT 1000")
            && let Ok(rows) = stmt.query_map([], |r| {
                Ok(AutofillEntry {
                    id: Uuid::new_v4().to_string(),
                    field_name: r.get::<_, String>(0).unwrap_or_default(),
                    value: r.get::<_, String>(1).unwrap_or_default(),
                    count: r.get::<_, i64>(2).unwrap_or(1),
                    source_browser: Some(browser_name.to_string()),
                })
            })
        {
            out.autofill.extend(rows.flatten());
        }
    }

    // 7. Extensions inventory
    if opts.import_extensions {
        let ext_dir = profile_path.join("Extensions");
        if ext_dir.is_dir()
            && let Ok(rd) = std::fs::read_dir(&ext_dir)
        {
            for e in rd.flatten() {
                let id = e.file_name().to_string_lossy().to_string();
                if id == "Temp" || !e.path().is_dir() {
                    continue;
                }
                if let Ok(vers) = std::fs::read_dir(e.path()) {
                    for v in vers.flatten() {
                        let manifest = v.path().join("manifest.json");
                        if manifest.is_file()
                            && let Ok(text) = std::fs::read_to_string(&manifest)
                            && let Ok(val) = serde_json::from_str::<Value>(&text)
                        {
                            let mut name = val.get("name").and_then(|s| s.as_str()).unwrap_or(&id).to_string();
                            if name.starts_with("__MSG_") {
                                name = format!("Extension ({})", &id[..id.len().min(8)]);
                            }
                            let version = val.get("version").and_then(|s| s.as_str()).unwrap_or("0.0").to_string();
                            out.extensions.push(ExtensionEntry {
                                id: id.clone(),
                                name,
                                version,
                                browser_engine: "chrome".to_string(),
                                source_browser: browser_name.to_string(),
                                enabled: true,
                                store_url: Some(format!("https://chromewebstore.google.com/detail/{id}")),
                                install_path: None,
                                kind: "imported".to_string(),
                            });
                            break;
                        }
                    }
                }
            }
        }
    }

    // 8. Site Permissions (Preferences JSON)
    if opts.import_permissions
        && let Some(pref_copy) = shadow.copy_file(&profile_path.join("Preferences"))
        && let Ok(text) = std::fs::read_to_string(pref_copy)
        && let Ok(val) = serde_json::from_str::<Value>(&text)
        && let Some(exceptions) = val.pointer("/profile/content_settings/exceptions").and_then(|v| v.as_object())
    {
        for (perm_name, entries) in exceptions {
            if let Some(map) = entries.as_object() {
                for (origin, info) in map.iter().take(100) {
                    let setting_num = info.get("setting").and_then(|v| v.as_i64()).unwrap_or(0);
                    let setting = match setting_num {
                        1 => "allow",
                        2 => "block",
                        _ => continue,
                    };
                    out.permissions.push(SitePermission {
                        id: Uuid::new_v4().to_string(),
                        origin: origin.clone(),
                        permission: perm_name.clone(),
                        setting: setting.to_string(),
                        source_browser: Some(browser_name.to_string()),
                    });
                }
            }
        }
    }

    // 9. Chromium Sessions (SNSS best-effort URL scan -> imported as hibernated 0 MB tabs)
    if opts.import_open_tabs {
        let sess_dir = profile_path.join("Sessions");
        if sess_dir.is_dir()
            && let Ok(rd) = std::fs::read_dir(&sess_dir)
        {
            let mut seen: HashSet<String> = out.open_tabs.iter().map(|t| t.url.clone()).collect();
            let now = Utc::now().timestamp_millis();
            for e in rd.flatten() {
                let fname = e.file_name().to_string_lossy().to_string();
                if (fname.starts_with("Tabs_") || fname.starts_with("Session_"))
                    && let Some(copied) = shadow.copy_file(&e.path())
                    && let Ok(bytes) = std::fs::read(copied)
                {
                    for url in extract_urls_from_snss(&bytes) {
                        if seen.insert(url.clone()) && out.open_tabs.len() < 120 {
                            out.open_tabs.push(Tab {
                                id: Uuid::new_v4().to_string(),
                                space_id: "space-personal".to_string(),
                                folder_id: None,
                                group_kind: TabGroupKind::Today,
                                title: url.clone(),
                                url,
                                favicon_url: None,
                                engine: CoreEngine::Chrome,
                                sleep_state: TabSleepState::Hibernated,
                                is_playing_audio: false,
                                is_pinned_audio: false,
                                scroll_y: 0.0,
                                last_active_ms: now,
                                sort_order: out.open_tabs.len() as i64,
                            });
                        }
                    }
                }
            }
        }
    }

    out
}

fn walk_chromium_bookmarks(node: &Value, folder_path: &str, browser: &str, out: &mut Vec<Bookmark>) {
    let kind = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if kind == "url" {
        let url = node.get("url").and_then(|v| v.as_str()).unwrap_or("");
        let title = node.get("name").and_then(|v| v.as_str()).unwrap_or(url);
        let added = node
            .get("date_added")
            .and_then(|v| v.as_str())
            .and_then(|s| s.parse::<i64>().ok())
            .unwrap_or(0);
        if !url.is_empty() {
            out.push(Bookmark {
                id: Uuid::new_v4().to_string(),
                title: title.to_string(),
                url: url.to_string(),
                folder_path: folder_path.to_string(),
                space_id: None,
                created_ms: webkit_to_unix_ms(added),
                source_browser: Some(browser.to_string()),
            });
        }
        return;
    }
    let name = node.get("name").and_then(|v| v.as_str()).unwrap_or("");
    let next_folder = if name.is_empty() {
        folder_path.to_string()
    } else if folder_path.is_empty() {
        name.to_string()
    } else {
        format!("{folder_path}/{name}")
    };
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for child in children {
            walk_chromium_bookmarks(child, &next_folder, browser, out);
        }
    }
}

/// Parses Arc Browser `StorableSidebar.json` into Vela Spaces, Folders, Essentials, Pinned & Today Tabs!
pub fn parse_arc_sidebar(json: &Value, opts: &MigrationOptions, out: &mut ChromiumExtracted) {
    let now = Utc::now().timestamp_millis();
    // Arc stores alternating [id, obj, id, obj, ...] arrays in `sidebar.containers[1]`
    let containers = json
        .pointer("/sidebar/containers")
        .and_then(|v| v.as_array())
        .or_else(|| json.get("containers").and_then(|v| v.as_array()));
    let Some(containers) = containers else {
        return;
    };

    let mut items_map: HashMap<String, &Value> = HashMap::new();
    let mut spaces_arr: Vec<&Value> = Vec::new();

    for c in containers {
        if let Some(items) = c.get("items").and_then(|v| v.as_array()) {
            let mut i = 0;
            while i + 1 < items.len() {
                if let Some(id) = items[i].as_str() {
                    items_map.insert(id.to_string(), &items[i + 1]);
                }
                i += 2;
            }
        }
        if let Some(spaces) = c.get("spaces").and_then(|v| v.as_array()) {
            let mut i = 0;
            while i + 1 < spaces.len() {
                if spaces[i].is_string() && spaces[i + 1].is_object() {
                    spaces_arr.push(&spaces[i + 1]);
                }
                i += 2;
            }
        }
    }

    let accents = ["indigo", "teal", "amber", "plum"];
    for (idx, sp) in spaces_arr.iter().enumerate() {
        let sp_id = sp
            .get("id")
            .and_then(|v| v.as_str())
            .map(|s| format!("arc-{s}"))
            .unwrap_or_else(|| format!("arc-space-{idx}"));
        let title = sp
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("Arc Space")
            .to_string();
        if opts.import_spaces_and_bookmarks {
            out.spaces.push(Space {
                id: sp_id.clone(),
                name: title.clone(),
                icon: "spacePersonal".to_string(),
                accent_key: accents[idx % accents.len()].to_string(),
                default_engine: CoreEngine::Chrome,
                sort_order: 10 + idx as i64,
            });
        }
        // Walk pinned & unpinned container IDs
        let mut container_ids: Vec<(String, TabGroupKind)> = Vec::new();
        if let Some(cids) = sp.get("containerIDs").and_then(|v| v.as_array()) {
            let mut i = 0;
            while i + 1 < cids.len() {
                let kind_label = cids[i].as_str().unwrap_or("");
                if let Some(cid) = cids[i + 1].as_str() {
                    let group = if kind_label.eq_ignore_ascii_case("pinned") {
                        TabGroupKind::Pinned
                    } else {
                        TabGroupKind::Today
                    };
                    container_ids.push((cid.to_string(), group));
                }
                i += 2;
            }
        }

        for (cid, group_kind) in container_ids {
            if let Some(root_item) = items_map.get(&cid)
                && let Some(children) = root_item.get("childrenIds").and_then(|v| v.as_array())
            {
                for child_id_val in children {
                    if let Some(child_id) = child_id_val.as_str()
                        && let Some(child) = items_map.get(child_id)
                    {
                        walk_arc_item(child, &sp_id, None, group_kind, &items_map, opts, now, out);
                    }
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn walk_arc_item(
    item: &Value,
    space_id: &str,
    folder_id: Option<&str>,
    group_kind: TabGroupKind,
    items_map: &HashMap<String, &Value>,
    opts: &MigrationOptions,
    now: i64,
    out: &mut ChromiumExtracted,
) {
    if let Some(url) = item.pointer("/data/tab/savedURL").and_then(|v| v.as_str()) {
        let title = item
            .get("title")
            .and_then(|v| v.as_str())
            .or_else(|| item.pointer("/data/tab/savedTitle").and_then(|v| v.as_str()))
            .unwrap_or(url)
            .to_string();
        if opts.import_spaces_and_bookmarks {
            out.bookmarks.push(Bookmark {
                id: Uuid::new_v4().to_string(),
                title: title.clone(),
                url: url.to_string(),
                folder_path: format!("Arc/{space_id}"),
                space_id: Some(space_id.to_string()),
                created_ms: now,
                source_browser: Some("Arc".to_string()),
            });
        }
        if opts.import_open_tabs {
            out.open_tabs.push(Tab {
                id: Uuid::new_v4().to_string(),
                space_id: space_id.to_string(),
                folder_id: folder_id.map(|s| s.to_string()),
                group_kind,
                title,
                url: url.to_string(),
                favicon_url: None,
                engine: CoreEngine::Chrome,
                sleep_state: TabSleepState::Hibernated,
                is_playing_audio: false,
                is_pinned_audio: false,
                scroll_y: 0.0,
                last_active_ms: now,
                sort_order: out.open_tabs.len() as i64,
            });
        }
        return;
    }

    // Folder item
    if let Some(children) = item.get("childrenIds").and_then(|v| v.as_array())
        && !children.is_empty()
    {
        let fid = format!(
            "arc-fld-{}",
            item.get("id").and_then(|v| v.as_str()).unwrap_or(&Uuid::new_v4().to_string())
        );
        let fname = item.get("title").and_then(|v| v.as_str()).unwrap_or("Folder").to_string();
        if opts.import_spaces_and_bookmarks {
            out.folders.push(Folder {
                id: fid.clone(),
                space_id: space_id.to_string(),
                parent_folder_id: None,
                name: fname,
                color_key: "slate".to_string(),
                is_collapsed: false,
                sort_order: out.folders.len() as i64,
            });
        }
        for c in children {
            if let Some(cid) = c.as_str()
                && let Some(child) = items_map.get(cid)
            {
                walk_arc_item(child, space_id, Some(&fid), TabGroupKind::Pinned, items_map, opts, now, out);
            }
        }
    }
}

fn extract_urls_from_snss(bytes: &[u8]) -> Vec<String> {
    let mut urls = Vec::new();
    let mut i = 0usize;
    while i + 10 < bytes.len() {
        if bytes[i..].starts_with(b"http://") || bytes[i..].starts_with(b"https://") {
            let mut end = i;
            while end < bytes.len() && end - i < 2048 {
                let b = bytes[end];
                if (0x21..=0x7E).contains(&b) && !matches!(b, b'"' | b'<' | b'>' | b'\\') {
                    end += 1;
                } else {
                    break;
                }
            }
            if end - i > 10
                && let Ok(s) = std::str::from_utf8(&bytes[i..end])
                && url::Url::parse(s).is_ok()
            {
                urls.push(s.to_string());
            }
            i = end;
        } else {
            i += 1;
        }
    }
    urls
}
