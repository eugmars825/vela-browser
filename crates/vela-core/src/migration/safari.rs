use crate::migration::shadow_copy::ShadowCopy;
use crate::models::{Bookmark, HistoryEntry, MigrationOptions};
use chrono::Utc;
use plist::Value as PlistValue;
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use uuid::Uuid;

/// Converts Apple Cocoa Core Data epoch (seconds since 2001-01-01) to Unix milliseconds.
pub fn cocoa_to_unix_ms(cocoa_sec: f64) -> i64 {
    if cocoa_sec <= 0.0 {
        return Utc::now().timestamp_millis();
    }
    const COCOA_EPOCH_OFFSET_SEC: f64 = 978_307_200.0;
    ((cocoa_sec + COCOA_EPOCH_OFFSET_SEC) * 1000.0) as i64
}

pub struct SafariExtracted {
    pub bookmarks: Vec<Bookmark>,
    pub history: Vec<HistoryEntry>,
    pub warnings: Vec<String>,
}

pub fn extract_safari(profile_path: &Path, opts: &MigrationOptions) -> SafariExtracted {
    let mut out = SafariExtracted {
        bookmarks: Vec::new(),
        history: Vec::new(),
        warnings: Vec::new(),
    };
    let Ok(shadow) = ShadowCopy::new() else {
        out.warnings.push("Failed to allocate shadow copy directory".to_string());
        return out;
    };

    if opts.import_spaces_and_bookmarks
        && let Some(bm_path) = shadow.copy_file(&profile_path.join("Bookmarks.plist"))
        && let Ok(val) = PlistValue::from_file(&bm_path)
    {
        walk_safari_plist(&val, "", &mut out.bookmarks);
    }

    if opts.import_history
        && let Some(hist_path) = shadow.copy_sqlite(&profile_path.join("History.db"))
        && let Ok(conn) = Connection::open_with_flags(&hist_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        && let Ok(mut stmt) = conn.prepare(
            "SELECT hi.url, COALESCE(hv.title, ''), hi.visit_count, MAX(hv.visit_time)
             FROM history_items hi
             LEFT JOIN history_visits hv ON hv.history_item = hi.id
             GROUP BY hi.id
             ORDER BY MAX(hv.visit_time) DESC
             LIMIT 5000",
        )
        && let Ok(rows) = stmt.query_map([], |r| {
            Ok(HistoryEntry {
                id: Uuid::new_v4().to_string(),
                url: r.get(0)?,
                title: r.get(1)?,
                visit_count: r.get::<_, i64>(2).unwrap_or(1),
                last_visit_ms: cocoa_to_unix_ms(r.get::<_, f64>(3).unwrap_or(0.0)),
                favicon_url: None,
                source_browser: Some("Safari".to_string()),
            })
        })
    {
        out.history.extend(rows.flatten());
    }

    out
}

fn walk_safari_plist(node: &PlistValue, folder_path: &str, out: &mut Vec<Bookmark>) {
    let Some(dict) = node.as_dictionary() else {
        return;
    };
    let kind = dict
        .get("WebBookmarkType")
        .and_then(|v| v.as_string())
        .unwrap_or("");
    if kind == "WebBookmarkTypeLeaf" {
        let url = dict.get("URLString").and_then(|v| v.as_string()).unwrap_or("");
        let title = dict
            .get("URIDictionary")
            .and_then(|d| d.as_dictionary())
            .and_then(|d| d.get("title"))
            .and_then(|v| v.as_string())
            .unwrap_or(url);
        if !url.is_empty() {
            out.push(Bookmark {
                id: Uuid::new_v4().to_string(),
                title: title.to_string(),
                url: url.to_string(),
                folder_path: folder_path.to_string(),
                space_id: None,
                created_ms: Utc::now().timestamp_millis(),
                source_browser: Some("Safari".to_string()),
            });
        }
        return;
    }
    let title = dict.get("Title").and_then(|v| v.as_string()).unwrap_or("");
    let next_folder = if title.is_empty() {
        folder_path.to_string()
    } else if folder_path.is_empty() {
        title.to_string()
    } else {
        format!("{folder_path}/{title}")
    };
    if let Some(children) = dict.get("Children").and_then(|v| v.as_array()) {
        for c in children {
            walk_safari_plist(c, &next_folder, out);
        }
    }
}
