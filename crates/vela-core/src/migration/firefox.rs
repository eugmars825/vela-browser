use crate::migration::crypto::{decrypt_firefox_login_field, extract_firefox_nss_key};
use crate::migration::mozlz4::decompress_mozlz4;
use crate::migration::shadow_copy::ShadowCopy;
use crate::models::*;
use chrono::Utc;
use rusqlite::{Connection, OpenFlags};
use serde_json::Value;
use std::path::Path;
use uuid::Uuid;

pub struct FirefoxExtracted {
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    pub open_tabs: Vec<Tab>,
    pub cookies: Vec<PortableCookie>,
    pub passwords: Vec<VaultLoginSecret>,
    pub autofill: Vec<AutofillEntry>,
    pub search_engines: Vec<SearchEngine>,
    pub extensions: Vec<ExtensionEntry>,
    pub permissions: Vec<SitePermission>,
    pub warnings: Vec<String>,
}

pub fn extract_firefox(
    profile_path: &Path,
    browser_name: &str,
    opts: &MigrationOptions,
) -> FirefoxExtracted {
    let mut out = FirefoxExtracted {
        bookmarks: Vec::new(),
        history: Vec::new(),
        open_tabs: Vec::new(),
        cookies: Vec::new(),
        passwords: Vec::new(),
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

    // 1. Places SQLite (Bookmarks + History)
    if (opts.import_spaces_and_bookmarks || opts.import_history)
        && let Some(places) = shadow.copy_sqlite(&profile_path.join("places.sqlite"))
        && let Ok(conn) = Connection::open_with_flags(&places, OpenFlags::SQLITE_OPEN_READ_ONLY)
    {
        if opts.import_history
            && let Ok(mut stmt) = conn.prepare(
                "SELECT url, COALESCE(title, ''), visit_count, COALESCE(last_visit_date, 0)
                 FROM moz_places WHERE hidden = 0 ORDER BY last_visit_date DESC LIMIT 5000",
            )
            && let Ok(rows) = stmt.query_map([], |r| {
                let pr_us = r.get::<_, i64>(3).unwrap_or(0);
                Ok(HistoryEntry {
                    id: Uuid::new_v4().to_string(),
                    url: r.get(0)?,
                    title: r.get(1)?,
                    visit_count: r.get::<_, i64>(2).unwrap_or(1),
                    last_visit_ms: if pr_us > 0 { pr_us / 1000 } else { Utc::now().timestamp_millis() },
                    favicon_url: None,
                    source_browser: Some(browser_name.to_string()),
                })
            })
        {
            out.history.extend(rows.flatten());
        }

        if opts.import_spaces_and_bookmarks
            && let Ok(mut stmt) = conn.prepare(
                "SELECT b.title, p.url, b.dateAdded, COALESCE(parent.title, '')
                 FROM moz_bookmarks b
                 JOIN moz_places p ON b.fk = p.id
                 LEFT JOIN moz_bookmarks parent ON b.parent = parent.id
                 WHERE b.type = 1 AND p.url NOT LIKE 'place:%'",
            )
            && let Ok(rows) = stmt.query_map([], |r| {
                let added_us = r.get::<_, i64>(2).unwrap_or(0);
                Ok(Bookmark {
                    id: Uuid::new_v4().to_string(),
                    title: r.get::<_, String>(0).unwrap_or_default(),
                    url: r.get(1)?,
                    folder_path: r.get::<_, String>(3).unwrap_or_default(),
                    space_id: None,
                    created_ms: if added_us > 0 { added_us / 1000 } else { Utc::now().timestamp_millis() },
                    source_browser: Some(browser_name.to_string()),
                })
            })
        {
            out.bookmarks.extend(rows.flatten());
        }
    }

    // 2. Cookies SQLite (unencrypted plaintext in Firefox, works in both cores)
    if opts.import_cookies
        && let Some(c_copy) = shadow.copy_sqlite(&profile_path.join("cookies.sqlite"))
        && let Ok(conn) = Connection::open_with_flags(&c_copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
        && let Ok(mut stmt) = conn.prepare(
            "SELECT name, value, host, path, expiry, isSecure, isHttpOnly, sameSite FROM moz_cookies LIMIT 10000",
        )
        && let Ok(rows) = stmt.query_map([], |r| {
            let ss = r.get::<_, i64>(7).unwrap_or(1);
            Ok(PortableCookie {
                name: r.get(0)?,
                value: r.get(1)?,
                domain: r.get(2)?,
                path: r.get::<_, String>(3).unwrap_or_else(|_| "/".to_string()),
                expires_unix: r.get::<_, i64>(4).ok().filter(|&v| v > 0),
                is_secure: r.get::<_, i64>(5).unwrap_or(0) != 0,
                is_http_only: r.get::<_, i64>(6).unwrap_or(0) != 0,
                same_site: match ss {
                    2 => "strict".to_string(),
                    0 => "none".to_string(),
                    _ => "lax".to_string(),
                },
            })
        })
    {
        out.cookies.extend(rows.flatten());
    }

    // 3. Open Tabs (`sessionstore-backups/recovery.jsonlz4` or `sessionstore.jsonlz4`)
    if opts.import_open_tabs {
        let sess_candidates = [
            profile_path.join("sessionstore-backups/recovery.jsonlz4"),
            profile_path.join("sessionstore.jsonlz4"),
        ];
        let now = Utc::now().timestamp_millis();
        for cand in sess_candidates {
            if let Some(copy) = shadow.copy_file(&cand)
                && let Ok(raw) = std::fs::read(copy)
                && let Ok(decompressed) = decompress_mozlz4(&raw)
                && let Ok(json) = serde_json::from_slice::<Value>(&decompressed)
            {
                if let Some(windows) = json.get("windows").and_then(|v| v.as_array()) {
                    for w in windows {
                        if let Some(tabs) = w.get("tabs").and_then(|v| v.as_array()) {
                            for t in tabs {
                                let idx = t
                                    .get("index")
                                    .and_then(|v| v.as_u64())
                                    .unwrap_or(1)
                                    .saturating_sub(1) as usize;
                                if let Some(entries) = t.get("entries").and_then(|v| v.as_array())
                                    && let Some(entry) = entries.get(idx).or_else(|| entries.last())
                                    && let Some(url) = entry.get("url").and_then(|v| v.as_str())
                                    && !url.starts_with("about:")
                                {
                                    let title = entry
                                        .get("title")
                                        .and_then(|v| v.as_str())
                                        .unwrap_or(url)
                                        .to_string();
                                    out.open_tabs.push(Tab {
                                        id: Uuid::new_v4().to_string(),
                                        space_id: "space-personal".to_string(),
                                        folder_id: None,
                                        group_kind: TabGroupKind::Today,
                                        title,
                                        url: url.to_string(),
                                        favicon_url: None,
                                        engine: CoreEngine::Firefox,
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
                break;
            }
        }
    }

    // 4. Saved Passwords (`key4.db` + `logins.json`)
    if opts.import_passwords
        && let Some(logins_copy) = shadow.copy_file(&profile_path.join("logins.json"))
        && let Ok(text) = std::fs::read_to_string(logins_copy)
        && let Ok(json) = serde_json::from_str::<Value>(&text)
    {
        let nss_key = shadow
            .copy_sqlite(&profile_path.join("key4.db"))
            .and_then(|p| extract_firefox_nss_key(&p));
        if let Some(key) = nss_key {
            if let Some(arr) = json.get("logins").and_then(|v| v.as_array()) {
                for l in arr {
                    let origin = l.get("hostname").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    let eu = l.get("encryptedUsername").and_then(|v| v.as_str()).unwrap_or("");
                    let ep = l.get("encryptedPassword").and_then(|v| v.as_str()).unwrap_or("");
                    let created = l.get("timeCreated").and_then(|v| v.as_i64()).unwrap_or_else(|| Utc::now().timestamp_millis());
                    if let (Some(username), Some(password)) = (
                        decrypt_firefox_login_field(eu, &key),
                        decrypt_firefox_login_field(ep, &key),
                    ) {
                        out.passwords.push(VaultLoginSecret {
                            id: Uuid::new_v4().to_string(),
                            origin_url: origin,
                            username,
                            password,
                            created_ms: created,
                            source_browser: Some(browser_name.to_string()),
                        });
                    }
                }
            }
        } else {
            out.warnings.push(
                "Firefox logins.json found, but key4.db could not be decrypted automatically (Primary Password may be enabled). Export passwords.csv or enable direct Firefox profile copy.".to_string(),
            );
        }
    }

    // 5. Form Autofill (`formhistory.sqlite`)
    if opts.import_autofill
        && let Some(fh) = shadow.copy_sqlite(&profile_path.join("formhistory.sqlite"))
        && let Ok(conn) = Connection::open_with_flags(&fh, OpenFlags::SQLITE_OPEN_READ_ONLY)
        && let Ok(mut stmt) = conn.prepare("SELECT fieldname, value, timesUsed FROM moz_formhistory LIMIT 1000")
        && let Ok(rows) = stmt.query_map([], |r| {
            Ok(AutofillEntry {
                id: Uuid::new_v4().to_string(),
                field_name: r.get(0)?,
                value: r.get(1)?,
                count: r.get::<_, i64>(2).unwrap_or(1),
                source_browser: Some(browser_name.to_string()),
            })
        })
    {
        out.autofill.extend(rows.flatten());
    }

    // 6. Search Engines (`search.json.mozlz4`)
    if opts.import_search_engines
        && let Some(sc) = shadow.copy_file(&profile_path.join("search.json.mozlz4"))
        && let Ok(raw) = std::fs::read(sc)
        && let Ok(dec) = decompress_mozlz4(&raw)
        && let Ok(json) = serde_json::from_slice::<Value>(&dec)
        && let Some(engines) = json.get("engines").and_then(|v| v.as_array())
    {
        for e in engines {
            let name = e.get("_name").or_else(|| e.get("name")).and_then(|v| v.as_str()).unwrap_or("");
            let kw = e.get("_metaData").and_then(|m| m.get("alias")).and_then(|v| v.as_str()).unwrap_or("");
            let tpl = e
                .pointer("/_urls/0/template")
                .or_else(|| e.get("url"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            if !name.is_empty() && !tpl.is_empty() {
                let alias = if kw.is_empty() {
                    format!("@{}", name.to_ascii_lowercase().replace(' ', ""))
                } else {
                    format!("@{}", kw.trim_start_matches('@'))
                };
                out.search_engines.push(SearchEngine {
                    id: Uuid::new_v4().to_string(),
                    name: name.to_string(),
                    keyword: alias,
                    url_template: tpl.replace("{searchTerms}", "{q}"),
                    is_default: false,
                });
            }
        }
    }

    // 7. Extensions (`extensions.json`)
    if opts.import_extensions
        && let Some(ext_copy) = shadow.copy_file(&profile_path.join("extensions.json"))
        && let Ok(text) = std::fs::read_to_string(ext_copy)
        && let Ok(json) = serde_json::from_str::<Value>(&text)
        && let Some(addons) = json.get("addons").and_then(|v| v.as_array())
    {
        for a in addons {
            if a.get("type").and_then(|v| v.as_str()) != Some("extension") {
                continue;
            }
            if a.get("location").and_then(|v| v.as_str()) == Some("app-builtin") {
                continue;
            }
            let id = a.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let name = a
                .pointer("/defaultLocale/name")
                .and_then(|v| v.as_str())
                .unwrap_or(&id)
                .to_string();
            let version = a.get("version").and_then(|v| v.as_str()).unwrap_or("0.0").to_string();
            let enabled = a.get("active").and_then(|v| v.as_bool()).unwrap_or(true);
            if !id.is_empty() {
                out.extensions.push(ExtensionEntry {
                    id,
                    name,
                    version,
                    browser_engine: "firefox".to_string(),
                    source_browser: browser_name.to_string(),
                    enabled,
                    store_url: Some("https://addons.mozilla.org/".to_string()),
                    install_path: None,
                    kind: "imported".to_string(),
                });
            }
        }
    }

    // 8. Site Permissions (`permissions.sqlite`)
    if opts.import_permissions
        && let Some(perm_copy) = shadow.copy_sqlite(&profile_path.join("permissions.sqlite"))
        && let Ok(conn) = Connection::open_with_flags(&perm_copy, OpenFlags::SQLITE_OPEN_READ_ONLY)
        && let Ok(mut stmt) = conn.prepare("SELECT origin, type, permission FROM moz_perms LIMIT 500")
        && let Ok(rows) = stmt.query_map([], |r| {
            let p = r.get::<_, i64>(2).unwrap_or(0);
            let setting = match p {
                1 => "allow",
                2 => "block",
                _ => "default",
            };
            Ok(SitePermission {
                id: Uuid::new_v4().to_string(),
                origin: r.get(0)?,
                permission: r.get(1)?,
                setting: setting.to_string(),
                source_browser: Some(browser_name.to_string()),
            })
        })
    {
        out.permissions.extend(rows.flatten());
    }

    out
}

/// Copies Firefox `.xpi` extensions into Vela's managed Firefox Core profile.
pub fn copy_firefox_extensions(src_profile: &Path, dst_firefox_profile: &Path) -> usize {
    let src_ext = src_profile.join("extensions");
    if !src_ext.is_dir() {
        return 0;
    }
    let dst_ext = dst_firefox_profile.join("extensions");
    let _ = std::fs::create_dir_all(&dst_ext);
    let mut copied = 0usize;
    if let Ok(rd) = std::fs::read_dir(&src_ext) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_file() && p.extension().and_then(|s| s.to_str()) == Some("xpi") {
                let dst = dst_ext.join(e.file_name());
                if std::fs::copy(&p, &dst).is_ok() {
                    copied += 1;
                }
            }
        }
    }
    copied
}
