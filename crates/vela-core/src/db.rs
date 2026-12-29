use crate::models::*;
use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use chrono::Utc;
use rusqlite::{Connection, OptionalExtension, params};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum DbError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("crypto error: {0}")]
    Crypto(String),
    #[error("no migration backup found")]
    NoBackup,
}

pub type Result<T> = std::result::Result<T, DbError>;

pub struct VelaDatabase {
    conn: Connection,
    db_path: PathBuf,
    backup_path: PathBuf,
    vault_key: [u8; 32],
    vault_key_backend: &'static str,
}

impl VelaDatabase {
    pub fn open(data_dir: &Path) -> Result<Self> {
        std::fs::create_dir_all(data_dir)?;
        let db_path = data_dir.join("vela_state.db");
        let backup_path = data_dir.join("vela_state.pre_migration.bak");
        let conn = Connection::open(&db_path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = NORMAL;
             PRAGMA foreign_keys = ON;",
        )?;
        let (vault_key, vault_key_backend) = load_or_create_vault_key(data_dir)?;
        let mut db = Self {
            conn,
            db_path,
            backup_path,
            vault_key,
            vault_key_backend,
        };
        db.init_schema()?;
        db.seed_defaults_if_empty()?;
        Ok(db)
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn vault_key_backend(&self) -> &'static str {
        self.vault_key_backend
    }

    fn init_schema(&self) -> Result<()> {
        self.conn.execute_batch(
            "CREATE TABLE IF NOT EXISTS kv_settings (
                key TEXT PRIMARY KEY,
                value TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS spaces (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                icon TEXT NOT NULL,
                accent_key TEXT NOT NULL,
                default_engine TEXT NOT NULL,
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS folders (
                id TEXT PRIMARY KEY,
                space_id TEXT NOT NULL,
                parent_folder_id TEXT,
                name TEXT NOT NULL,
                color_key TEXT NOT NULL DEFAULT 'slate',
                is_collapsed INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                space_id TEXT NOT NULL,
                tab_id TEXT,
                title TEXT NOT NULL,
                content_enc TEXT NOT NULL,
                updated_ms INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS archived_tabs (
                id TEXT PRIMARY KEY,
                space_id TEXT NOT NULL,
                title TEXT NOT NULL,
                url TEXT NOT NULL,
                engine TEXT NOT NULL DEFAULT 'chrome',
                archived_ms INTEGER NOT NULL DEFAULT 0,
                reason TEXT NOT NULL DEFAULT '12h'
            );
            CREATE TABLE IF NOT EXISTS tabs (
                id TEXT PRIMARY KEY,
                space_id TEXT NOT NULL,
                folder_id TEXT,
                group_kind TEXT NOT NULL DEFAULT 'today',
                title TEXT NOT NULL,
                url TEXT NOT NULL,
                favicon_url TEXT,
                engine TEXT NOT NULL DEFAULT 'chrome',
                sleep_state TEXT NOT NULL DEFAULT 'hibernated',
                is_playing_audio INTEGER NOT NULL DEFAULT 0,
                is_pinned_audio INTEGER NOT NULL DEFAULT 0,
                scroll_y REAL NOT NULL DEFAULT 0.0,
                last_active_ms INTEGER NOT NULL DEFAULT 0,
                sort_order INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS history (
                id TEXT PRIMARY KEY,
                url TEXT NOT NULL UNIQUE,
                title TEXT NOT NULL,
                visit_count INTEGER NOT NULL DEFAULT 1,
                last_visit_ms INTEGER NOT NULL DEFAULT 0,
                favicon_url TEXT,
                source_browser TEXT
            );
            CREATE TABLE IF NOT EXISTS bookmarks (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL,
                url TEXT NOT NULL,
                folder_path TEXT NOT NULL DEFAULT '',
                space_id TEXT,
                created_ms INTEGER NOT NULL DEFAULT 0,
                source_browser TEXT
            );
            CREATE TABLE IF NOT EXISTS vault_logins (
                id TEXT PRIMARY KEY,
                origin_url TEXT NOT NULL,
                username TEXT NOT NULL,
                password_enc TEXT NOT NULL,
                created_ms INTEGER NOT NULL DEFAULT 0,
                source_browser TEXT
            );
            CREATE TABLE IF NOT EXISTS search_engines (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                keyword TEXT NOT NULL UNIQUE,
                url_template TEXT NOT NULL,
                is_default INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS extensions (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                version TEXT NOT NULL,
                browser_engine TEXT NOT NULL,
                source_browser TEXT NOT NULL,
                enabled INTEGER NOT NULL DEFAULT 1,
                store_url TEXT,
                install_path TEXT,
                kind TEXT NOT NULL DEFAULT 'imported'
            );
            CREATE TABLE IF NOT EXISTS custom_themes (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                json TEXT NOT NULL
            );
            CREATE TABLE IF NOT EXISTS user_scripts (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                match_pattern TEXT NOT NULL,
                js_code TEXT NOT NULL DEFAULT '',
                css_code TEXT NOT NULL DEFAULT '',
                enabled INTEGER NOT NULL DEFAULT 1,
                created_ms INTEGER NOT NULL DEFAULT 0
            );
            CREATE TABLE IF NOT EXISTS domain_routes (
                id TEXT PRIMARY KEY,
                pattern TEXT NOT NULL,
                engine TEXT NOT NULL DEFAULT 'chrome',
                space_id TEXT,
                enabled INTEGER NOT NULL DEFAULT 1
            );
            CREATE TABLE IF NOT EXISTS site_prefs (
                host TEXT PRIMARY KEY,
                zoom_pct INTEGER NOT NULL DEFAULT 100,
                dark_page INTEGER NOT NULL DEFAULT 0,
                compat_mode INTEGER NOT NULL DEFAULT 0,
                cookie_reject INTEGER NOT NULL DEFAULT 1,
                zapped_json TEXT NOT NULL DEFAULT '[]'
            );
            CREATE TABLE IF NOT EXISTS autofill (
                id TEXT PRIMARY KEY,
                field_name TEXT NOT NULL,
                value TEXT NOT NULL,
                count INTEGER NOT NULL DEFAULT 1,
                source_browser TEXT
            );
            CREATE TABLE IF NOT EXISTS permissions (
                id TEXT PRIMARY KEY,
                origin TEXT NOT NULL,
                permission TEXT NOT NULL,
                setting TEXT NOT NULL,
                source_browser TEXT
            );
            CREATE TABLE IF NOT EXISTS cookies_store (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                value_enc TEXT NOT NULL,
                domain TEXT NOT NULL,
                path TEXT NOT NULL,
                expires_unix INTEGER,
                is_secure INTEGER NOT NULL DEFAULT 0,
                is_http_only INTEGER NOT NULL DEFAULT 0,
                same_site TEXT NOT NULL DEFAULT 'lax'
            );
            CREATE TABLE IF NOT EXISTS session_snapshots (
                id TEXT PRIMARY KEY,
                name TEXT NOT NULL,
                space_id TEXT NOT NULL,
                tabs_json TEXT NOT NULL,
                created_ms INTEGER NOT NULL DEFAULT 0
            );
            CREATE INDEX IF NOT EXISTS idx_history_last ON history(last_visit_ms DESC);
            CREATE INDEX IF NOT EXISTS idx_bookmarks_url ON bookmarks(url);
            CREATE INDEX IF NOT EXISTS idx_tabs_space ON tabs(space_id, sort_order);
            CREATE INDEX IF NOT EXISTS idx_notes_space ON notes(space_id, updated_ms DESC);
            CREATE INDEX IF NOT EXISTS idx_archived_ms ON archived_tabs(archived_ms DESC);",
        )?;
        // Migration-safe column additions for existing databases
        let mut has_parent = false;
        let mut has_color = false;
        if let Ok(mut stmt) = self.conn.prepare("PRAGMA table_info(folders)")
            && let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1))
        {
            for col in rows.flatten() {
                if col == "parent_folder_id" {
                    has_parent = true;
                } else if col == "color_key" {
                    has_color = true;
                }
            }
        }
        if !has_parent {
            let _ = self.conn.execute("ALTER TABLE folders ADD COLUMN parent_folder_id TEXT", []);
        }
        if !has_color {
            let _ = self.conn.execute(
                "ALTER TABLE folders ADD COLUMN color_key TEXT NOT NULL DEFAULT 'slate'",
                [],
            );
        }
        let mut has_inst_path = false;
        let mut has_ext_kind = false;
        if let Ok(mut stmt) = self.conn.prepare("PRAGMA table_info(extensions)")
            && let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1))
        {
            for col in rows.flatten() {
                if col == "install_path" {
                    has_inst_path = true;
                } else if col == "kind" {
                    has_ext_kind = true;
                }
            }
        }
        if !has_inst_path {
            let _ = self.conn.execute("ALTER TABLE extensions ADD COLUMN install_path TEXT", []);
        }
        if !has_ext_kind {
            let _ = self.conn.execute(
                "ALTER TABLE extensions ADD COLUMN kind TEXT NOT NULL DEFAULT 'imported'",
                [],
            );
        }
        let mut has_font_ov = false;
        let mut has_tint = false;
        let mut has_custom_css = false;
        let mut has_ram_policy = false;
        if let Ok(mut stmt) = self.conn.prepare("PRAGMA table_info(site_prefs)")
            && let Ok(rows) = stmt.query_map([], |r| r.get::<_, String>(1))
        {
            for col in rows.flatten() {
                match col.as_str() {
                    "font_override" => has_font_ov = true,
                    "page_tint" => has_tint = true,
                    "custom_css" => has_custom_css = true,
                    "ram_policy" => has_ram_policy = true,
                    _ => {}
                }
            }
        }
        if !has_font_ov {
            let _ = self.conn.execute(
                "ALTER TABLE site_prefs ADD COLUMN font_override TEXT NOT NULL DEFAULT ''",
                [],
            );
        }
        if !has_tint {
            let _ = self.conn.execute(
                "ALTER TABLE site_prefs ADD COLUMN page_tint TEXT NOT NULL DEFAULT ''",
                [],
            );
        }
        if !has_custom_css {
            let _ = self.conn.execute(
                "ALTER TABLE site_prefs ADD COLUMN custom_css TEXT NOT NULL DEFAULT ''",
                [],
            );
        }
        if !has_ram_policy {
            let _ = self.conn.execute(
                "ALTER TABLE site_prefs ADD COLUMN ram_policy TEXT NOT NULL DEFAULT 'default'",
                [],
            );
        }
        Ok(())
    }

    fn seed_defaults_if_empty(&mut self) -> Result<()> {
        let count: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM spaces", [], |r| r.get(0))?;
        if count > 0 {
            return Ok(());
        }
        let defaults = [
            ("space-personal", "Personal", "spacePersonal", "indigo", "chrome", 0),
            ("space-work", "Work", "spaceWork", "teal", "chrome", 1),
            ("space-dev", "Dev", "spaceDev", "amber", "firefox", 2),
        ];
        for (id, name, icon, accent, eng, order) in defaults {
            self.conn.execute(
                "INSERT INTO spaces(id, name, icon, accent_key, default_engine, sort_order) VALUES(?1,?2,?3,?4,?5,?6)",
                params![id, name, icon, accent, eng, order],
            )?;
        }
        let now = Utc::now().timestamp_millis();
        let essentials = [
            ("tab-ess-1", "space-personal", "MDN Docs", "https://developer.mozilla.org/", "chrome", 0),
            ("tab-ess-2", "space-personal", "Wikipedia", "https://www.wikipedia.org/", "chrome", 1),
            ("tab-ess-3", "space-personal", "GitHub", "https://github.com/", "firefox", 2),
        ];
        for (id, sp, title, url, eng, order) in essentials {
            self.conn.execute(
                "INSERT INTO tabs(id, space_id, folder_id, group_kind, title, url, engine, sleep_state, last_active_ms, sort_order)
                 VALUES(?1,?2,NULL,'essential',?3,?4,?5,'hibernated',?6,?7)",
                params![id, sp, title, url, eng, now, order],
            )?;
        }
        self.conn.execute(
            "INSERT OR IGNORE INTO folders(id, space_id, parent_folder_id, name, color_key, is_collapsed, sort_order)
             VALUES('fld-design-day','space-personal',NULL,'Design Day','butter',0,0)",
            [],
        )?;
        let starter_pinned = [
            ("tab-pin-1", "space-personal", "fld-design-day", "Brief", "https://developer.mozilla.org/en-US/docs/Web/CSS", "chrome", 10),
            ("tab-pin-2", "space-personal", "fld-design-day", "Agenda", "https://github.com/explore", "firefox", 11),
        ];
        for (id, sp, fid, title, url, eng, order) in starter_pinned {
            self.conn.execute(
                "INSERT INTO tabs(id, space_id, folder_id, group_kind, title, url, engine, sleep_state, last_active_ms, sort_order)
                 VALUES(?1,?2,?3,'pinned',?4,?5,?6,'hibernated',?7,?8)",
                params![id, sp, fid, title, url, eng, now, order],
            )?;
        }
        let bangs = [
            ("eng-g", "Google", "@g", "https://www.google.com/search?q={q}", 1),
            ("eng-ddg", "DuckDuckGo", "@ddg", "https://duckduckgo.com/?q={q}", 0),
            ("eng-yt", "YouTube", "@yt", "https://www.youtube.com/results?search_query={q}", 0),
            ("eng-gh", "GitHub", "@gh", "https://github.com/search?q={q}", 0),
            ("eng-wiki", "Wikipedia", "@wiki", "https://en.wikipedia.org/wiki/Special:Search?search={q}", 0),
        ];
        for (id, name, kw, tpl, def) in bangs {
            self.conn.execute(
                "INSERT OR IGNORE INTO search_engines(id, name, keyword, url_template, is_default) VALUES(?1,?2,?3,?4,?5)",
                params![id, name, kw, tpl, def],
            )?;
        }
        self.set_setting_raw("active_space_id", "space-personal")?;
        Ok(())
    }

    pub fn get_setting_raw(&self, key: &str) -> Result<Option<String>> {
        self.conn
            .query_row("SELECT value FROM kv_settings WHERE key=?1", params![key], |r| {
                r.get(0)
            })
            .optional()
            .map_err(DbError::from)
    }

    pub fn set_setting_raw(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO kv_settings(key, value) VALUES(?1, ?2)
             ON CONFLICT(key) DO UPDATE SET value=excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    pub fn load_settings(&self) -> Result<RamSettings> {
        if let Some(json) = self.get_setting_raw("ram_settings")?
            && let Ok(s) = serde_json::from_str::<RamSettings>(&json)
        {
            return Ok(s);
        }
        Ok(RamSettings::default())
    }

    pub fn save_settings(&self, settings: &RamSettings) -> Result<()> {
        self.set_setting_raw("ram_settings", &serde_json::to_string(settings)?)
    }

    pub fn load_allowlist(&self) -> Result<Vec<String>> {
        if let Some(json) = self.get_setting_raw("adblock_allowlist")?
            && let Ok(v) = serde_json::from_str::<Vec<String>>(&json)
        {
            return Ok(v);
        }
        Ok(Vec::new())
    }

    pub fn save_allowlist(&self, hosts: &[String]) -> Result<()> {
        self.set_setting_raw("adblock_allowlist", &serde_json::to_string(hosts)?)
    }

    pub fn list_domain_routes(&self) -> Result<Vec<DomainRouteRule>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, pattern, engine, space_id, enabled FROM domain_routes ORDER BY rowid ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(DomainRouteRule {
                    id: r.get(0)?,
                    pattern: r.get(1)?,
                    engine: CoreEngine::from_str_lossy(&r.get::<_, String>(2)?),
                    space_id: r.get(3)?,
                    enabled: r.get::<_, i64>(4)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_domain_route(&self, rule: &DomainRouteRule) -> Result<()> {
        self.conn.execute(
            "INSERT INTO domain_routes(id, pattern, engine, space_id, enabled)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               pattern=excluded.pattern,
               engine=excluded.engine,
               space_id=excluded.space_id,
               enabled=excluded.enabled",
            params![
                rule.id,
                rule.pattern.trim().to_ascii_lowercase(),
                rule.engine.as_str(),
                rule.space_id,
                if rule.enabled { 1i64 } else { 0i64 }
            ],
        )?;
        Ok(())
    }

    pub fn delete_domain_route(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM domain_routes WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn list_site_prefs(&self) -> Result<Vec<SitePrefs>> {
        let mut stmt = self.conn.prepare(
            "SELECT host, zoom_pct, dark_page, compat_mode, cookie_reject, zapped_json, font_override, page_tint, custom_css, ram_policy FROM site_prefs ORDER BY host ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let zj: String = r.get(5)?;
                let zapped_selectors: Vec<String> = serde_json::from_str(&zj).unwrap_or_default();
                let rp: String = r.get::<_, String>(9).unwrap_or_else(|_| "default".to_string());
                Ok(SitePrefs {
                    host: r.get(0)?,
                    zoom_pct: (r.get::<_, i64>(1)?).clamp(50, 200) as u32,
                    dark_page: r.get::<_, i64>(2)? != 0,
                    compat_mode: r.get::<_, i64>(3)? != 0,
                    cookie_reject: r.get::<_, i64>(4)? != 0,
                    zapped_selectors,
                    font_override: r.get::<_, String>(6).unwrap_or_default(),
                    page_tint: r.get::<_, String>(7).unwrap_or_default(),
                    custom_css: r.get::<_, String>(8).unwrap_or_default(),
                    ram_policy: if rp.is_empty() { "default".to_string() } else { rp },
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn get_site_prefs(&self, host: &str) -> Result<Option<SitePrefs>> {
        let norm = crate::adblock::normalize_host(host);
        if norm.is_empty() {
            return Ok(None);
        }
        self.conn
            .query_row(
                "SELECT host, zoom_pct, dark_page, compat_mode, cookie_reject, zapped_json, font_override, page_tint, custom_css, ram_policy FROM site_prefs WHERE host=?1",
                params![norm],
                |r| {
                    let zj: String = r.get(5)?;
                    let zapped_selectors: Vec<String> =
                        serde_json::from_str(&zj).unwrap_or_default();
                    let rp: String = r.get::<_, String>(9).unwrap_or_else(|_| "default".to_string());
                    Ok(SitePrefs {
                        host: r.get(0)?,
                        zoom_pct: (r.get::<_, i64>(1)?).clamp(50, 200) as u32,
                        dark_page: r.get::<_, i64>(2)? != 0,
                        compat_mode: r.get::<_, i64>(3)? != 0,
                        cookie_reject: r.get::<_, i64>(4)? != 0,
                        zapped_selectors,
                        font_override: r.get::<_, String>(6).unwrap_or_default(),
                        page_tint: r.get::<_, String>(7).unwrap_or_default(),
                        custom_css: r.get::<_, String>(8).unwrap_or_default(),
                        ram_policy: if rp.is_empty() { "default".to_string() } else { rp },
                    })
                },
            )
            .optional()
            .map_err(DbError::from)
    }

    pub fn upsert_site_prefs(&self, prefs: &SitePrefs) -> Result<()> {
        let norm = crate::adblock::normalize_host(&prefs.host);
        if norm.is_empty() {
            return Ok(());
        }
        let zj = serde_json::to_string(&prefs.zapped_selectors)?;
        let css = if prefs.custom_css.len() > 8192 {
            prefs.custom_css[..8192].to_string()
        } else {
            prefs.custom_css.clone()
        };
        let rp = match prefs.ram_policy.as_str() {
            "never_sleep" => "never_sleep",
            "sleep_fast" => "sleep_fast",
            _ => "default",
        };
        self.conn.execute(
            "INSERT INTO site_prefs(host, zoom_pct, dark_page, compat_mode, cookie_reject, zapped_json, font_override, page_tint, custom_css, ram_policy)
             VALUES(?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(host) DO UPDATE SET
               zoom_pct=excluded.zoom_pct,
               dark_page=excluded.dark_page,
               compat_mode=excluded.compat_mode,
               cookie_reject=excluded.cookie_reject,
               zapped_json=excluded.zapped_json,
               font_override=excluded.font_override,
               page_tint=excluded.page_tint,
               custom_css=excluded.custom_css,
               ram_policy=excluded.ram_policy",
            params![
                norm,
                prefs.zoom_pct.clamp(50, 200) as i64,
                if prefs.dark_page { 1i64 } else { 0i64 },
                if prefs.compat_mode { 1i64 } else { 0i64 },
                if prefs.cookie_reject { 1i64 } else { 0i64 },
                zj,
                prefs.font_override,
                prefs.page_tint,
                css,
                rp
            ],
        )?;
        Ok(())
    }

    pub fn clear_site_data_for_host(&self, host: &str) -> Result<usize> {
        let norm = crate::adblock::normalize_host(host);
        if norm.is_empty() {
            return Ok(0);
        }
        let dot_host = format!(".{norm}");
        let like_sub = format!("%.{}", norm);
        let like_url = format!("%{}%", norm);
        let mut removed = 0usize;
        removed += self.conn.execute(
            "DELETE FROM cookies_store WHERE lower(domain)=?1 OR lower(domain)=?2 OR lower(domain) LIKE ?3",
            params![norm, dot_host, like_sub],
        )?;
        removed += self.conn.execute(
            "DELETE FROM site_prefs WHERE host=?1",
            params![norm],
        )?;
        removed += self.conn.execute(
            "DELETE FROM permissions WHERE origin=?1",
            params![norm],
        )?;
        removed += self.conn.execute(
            "DELETE FROM history WHERE lower(url) LIKE ?1",
            params![like_url],
        )?;
        Ok(removed)
    }

    pub fn export_workspace_pack(
        &self,
        space_id: &str,
        dest: &Path,
        active_custom_theme: Option<CustomTheme>,
    ) -> Result<WorkspacePackSummary> {
        if space_id == "space-private" {
            return Err(DbError::Crypto("Private Space cannot be exported as a pack".to_string()));
        }
        let space = self
            .list_spaces()?
            .into_iter()
            .find(|s| s.id == space_id)
            .ok_or_else(|| DbError::Crypto("Space not found".to_string()))?;
        let folders: Vec<Folder> = self
            .list_folders()?
            .into_iter()
            .filter(|f| f.space_id == space_id)
            .collect();
        let space_tabs: Vec<SnapshotTab> = self
            .list_tabs()?
            .into_iter()
            .filter(|t| t.space_id == space_id && t.url != "about:blank")
            .map(|t| SnapshotTab {
                title: t.title,
                url: t.url,
                engine: t.engine,
                group_kind: t.group_kind,
            })
            .collect();
        let hosts: std::collections::HashSet<String> = space_tabs
            .iter()
            .map(|t| crate::adblock::normalize_host(&t.url))
            .filter(|h| !h.is_empty())
            .collect();
        let site_boosts: Vec<WorkspacePackBoost> = self
            .list_site_prefs()?
            .into_iter()
            .filter(|p| hosts.contains(&p.host))
            .filter(|p| {
                p.dark_page
                    || !p.font_override.is_empty()
                    || !p.page_tint.is_empty()
                    || !p.custom_css.is_empty()
                    || !p.zapped_selectors.is_empty()
            })
            .map(|p| WorkspacePackBoost {
                host: p.host,
                dark_page: p.dark_page,
                font_override: p.font_override,
                page_tint: p.page_tint,
                custom_css: p.custom_css,
                zapped_selectors: p.zapped_selectors,
            })
            .collect();
        let search_engines: Vec<SearchEngine> = self.list_search_engines()?;
        let summary = WorkspacePackSummary {
            space_name: space.name.clone(),
            tabs: space_tabs.len(),
            folders: folders.len(),
            boosts: site_boosts.len(),
            path: dest.to_string_lossy().to_string(),
        };
        let pack = WorkspacePack {
            format: "vela-pack-v1".to_string(),
            name: space.name.clone(),
            exported_at_ms: Utc::now().timestamp_millis(),
            space,
            folders,
            tabs: space_tabs,
            site_boosts,
            custom_theme: active_custom_theme,
            search_engines,
        };
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(dest, serde_json::to_vec_pretty(&pack)?)?;
        Ok(summary)
    }

    pub fn import_workspace_pack(&self, src: &Path) -> Result<WorkspacePackSummary> {
        let raw = std::fs::read(src)?;
        let pack: WorkspacePack = serde_json::from_slice(&raw)
            .map_err(|_| DbError::Crypto("Invalid .vela-pack JSON file".to_string()))?;
        if pack.format != "vela-pack-v1" {
            return Err(DbError::Crypto("Unsupported .vela-pack version".to_string()));
        }
        let existing_spaces = self.list_spaces()?;
        let new_space_id = format!("space-pack-{}", &Uuid::new_v4().simple().to_string()[..8]);
        let space = Space {
            id: new_space_id.clone(),
            name: if pack.space.name.trim().is_empty() {
                pack.name.clone()
            } else {
                pack.space.name.clone()
            },
            icon: pack.space.icon,
            accent_key: pack.space.accent_key,
            default_engine: pack.space.default_engine,
            sort_order: existing_spaces.len() as i64,
        };
        self.upsert_space(&space)?;

        for fl in &pack.folders {
            let new_fl = Folder {
                id: format!("fld-{}", &Uuid::new_v4().simple().to_string()[..8]),
                space_id: new_space_id.clone(),
                parent_folder_id: None,
                name: fl.name.clone(),
                color_key: fl.color_key.clone(),
                is_collapsed: fl.is_collapsed,
                sort_order: fl.sort_order,
            };
            self.upsert_folder(&new_fl)?;
        }

        let now = Utc::now().timestamp_millis();
        for (idx, st) in pack.tabs.iter().enumerate() {
            let t = Tab {
                id: format!("tab-{}", Uuid::new_v4().simple()),
                space_id: new_space_id.clone(),
                folder_id: None,
                group_kind: st.group_kind,
                title: st.title.clone(),
                url: st.url.clone(),
                favicon_url: None,
                engine: st.engine,
                sleep_state: TabSleepState::Hibernated,
                is_playing_audio: false,
                is_pinned_audio: false,
                scroll_y: 0.0,
                last_active_ms: now,
                sort_order: idx as i64,
            };
            self.upsert_tab(&t)?;
        }

        for b in &pack.site_boosts {
            let mut prefs = self.get_site_prefs(&b.host)?.unwrap_or_else(|| SitePrefs {
                host: b.host.clone(),
                ..Default::default()
            });
            prefs.dark_page = b.dark_page;
            prefs.font_override = b.font_override.clone();
            prefs.page_tint = b.page_tint.clone();
            prefs.custom_css = b.custom_css.clone();
            prefs.zapped_selectors = b.zapped_selectors.clone();
            self.upsert_site_prefs(&prefs)?;
        }

        if let Some(th) = pack.custom_theme {
            self.upsert_custom_theme(&th)?;
        }
        for se in &pack.search_engines {
            let _ = self.upsert_search_engine(se);
        }

        Ok(WorkspacePackSummary {
            space_name: space.name,
            tabs: pack.tabs.len(),
            folders: pack.folders.len(),
            boosts: pack.site_boosts.len(),
            path: src.to_string_lossy().to_string(),
        })
    }

    pub fn list_spaces(&self) -> Result<Vec<Space>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, icon, accent_key, default_engine, sort_order FROM spaces ORDER BY sort_order ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Space {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    icon: r.get(2)?,
                    accent_key: r.get(3)?,
                    default_engine: CoreEngine::from_str_lossy(&r.get::<_, String>(4)?),
                    sort_order: r.get(5)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_space(&self, space: &Space) -> Result<()> {
        self.conn.execute(
            "INSERT INTO spaces(id, name, icon, accent_key, default_engine, sort_order)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, icon=excluded.icon, accent_key=excluded.accent_key, default_engine=excluded.default_engine, sort_order=excluded.sort_order",
            params![space.id, space.name, space.icon, space.accent_key, space.default_engine.as_str(), space.sort_order],
        )?;
        Ok(())
    }

    pub fn list_folders(&self) -> Result<Vec<Folder>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, space_id, parent_folder_id, name, color_key, is_collapsed, sort_order FROM folders ORDER BY sort_order ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Folder {
                    id: r.get(0)?,
                    space_id: r.get(1)?,
                    parent_folder_id: r.get(2)?,
                    name: r.get(3)?,
                    color_key: r.get::<_, String>(4).unwrap_or_else(|_| "slate".to_string()),
                    is_collapsed: r.get::<_, i64>(5)? != 0,
                    sort_order: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_folder(&self, folder: &Folder) -> Result<()> {
        self.conn.execute(
            "INSERT INTO folders(id, space_id, parent_folder_id, name, color_key, is_collapsed, sort_order)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET
               parent_folder_id=excluded.parent_folder_id,
               name=excluded.name,
               color_key=excluded.color_key,
               is_collapsed=excluded.is_collapsed,
               sort_order=excluded.sort_order",
            params![
                folder.id,
                folder.space_id,
                folder.parent_folder_id,
                folder.name,
                folder.color_key,
                folder.is_collapsed as i64,
                folder.sort_order
            ],
        )?;
        Ok(())
    }

    pub fn set_folder_collapsed(&self, folder_id: &str, collapsed: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE folders SET is_collapsed=?1 WHERE id=?2",
            params![collapsed as i64, folder_id],
        )?;
        Ok(())
    }

    pub fn update_folder_color(&self, folder_id: &str, color_key: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE folders SET color_key=?1 WHERE id=?2",
            params![color_key, folder_id],
        )?;
        Ok(())
    }

    pub fn rename_folder(&self, folder_id: &str, name: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE folders SET name=?1 WHERE id=?2",
            params![name, folder_id],
        )?;
        Ok(())
    }

    pub fn delete_folder(&self, folder_id: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE tabs SET folder_id=NULL WHERE folder_id=?1",
            params![folder_id],
        )?;
        self.conn.execute(
            "UPDATE folders SET parent_folder_id=NULL WHERE parent_folder_id=?1",
            params![folder_id],
        )?;
        self.conn.execute("DELETE FROM folders WHERE id=?1", params![folder_id])?;
        Ok(())
    }

    pub fn delete_space(&self, space_id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM tabs WHERE space_id=?1", params![space_id])?;
        self.conn.execute("DELETE FROM folders WHERE space_id=?1", params![space_id])?;
        self.conn.execute("DELETE FROM notes WHERE space_id=?1", params![space_id])?;
        self.conn.execute("DELETE FROM spaces WHERE id=?1", params![space_id])?;
        Ok(())
    }

    pub fn update_space(
        &self,
        space_id: &str,
        name: Option<&str>,
        icon: Option<&str>,
        default_engine: Option<CoreEngine>,
    ) -> Result<()> {
        if let Some(n) = name {
            let trimmed = n.trim();
            if !trimmed.is_empty() {
                self.conn.execute(
                    "UPDATE spaces SET name=?1 WHERE id=?2",
                    params![trimmed, space_id],
                )?;
            }
        }
        if let Some(ic) = icon {
            let trimmed = ic.trim();
            if !trimmed.is_empty() {
                self.conn.execute(
                    "UPDATE spaces SET icon=?1 WHERE id=?2",
                    params![trimmed, space_id],
                )?;
            }
        }
        if let Some(eng) = default_engine {
            self.conn.execute(
                "UPDATE spaces SET default_engine=?1 WHERE id=?2",
                params![eng.as_str(), space_id],
            )?;
        }
        Ok(())
    }

    pub fn delete_bookmark(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM bookmarks WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn save_snapshot(&self, snap: &SessionSnapshot) -> Result<()> {
        let tabs_json = serde_json::to_string(&snap.tabs)?;
        self.conn.execute(
            "INSERT INTO session_snapshots(id, name, space_id, tabs_json, created_ms)
             VALUES(?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(id) DO UPDATE SET
               name=excluded.name, space_id=excluded.space_id,
               tabs_json=excluded.tabs_json, created_ms=excluded.created_ms",
            params![snap.id, snap.name, snap.space_id, tabs_json, snap.created_ms],
        )?;
        Ok(())
    }

    pub fn list_snapshots(&self) -> Result<Vec<SessionSnapshot>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, space_id, tabs_json, created_ms FROM session_snapshots ORDER BY created_ms DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let tj: String = r.get(3)?;
                let tabs: Vec<SnapshotTab> = serde_json::from_str(&tj).unwrap_or_default();
                Ok(SessionSnapshot {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    space_id: r.get(2)?,
                    created_ms: r.get(4)?,
                    tabs,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn delete_snapshot(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM session_snapshots WHERE id=?1", params![id])?;
        Ok(())
    }

    // Encrypted at rest (AES-256-GCM)
    pub fn list_notes(&self, space_id: &str) -> Result<Vec<NoteEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, space_id, tab_id, title, content_enc, updated_ms
             FROM notes WHERE space_id=?1 ORDER BY updated_ms DESC",
        )?;
        let rows = stmt
            .query_map(params![space_id], |r| {
                let enc: String = r.get(4)?;
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    enc,
                    r.get::<_, i64>(5)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, sp, tid, title, enc, updated_ms) in rows {
            let content = self.decrypt_secret(&enc).unwrap_or_default();
            out.push(NoteEntry {
                id,
                space_id: sp,
                tab_id: tid,
                title,
                content,
                updated_ms,
            });
        }
        Ok(out)
    }

    pub fn upsert_note(&self, note: &NoteEntry) -> Result<()> {
        let enc = self.encrypt_secret(&note.content)?;
        self.conn.execute(
            "INSERT INTO notes(id, space_id, tab_id, title, content_enc, updated_ms)
             VALUES(?1,?2,?3,?4,?5,?6)
             ON CONFLICT(id) DO UPDATE SET
               tab_id=excluded.tab_id,
               title=excluded.title,
               content_enc=excluded.content_enc,
               updated_ms=excluded.updated_ms",
            params![note.id, note.space_id, note.tab_id, note.title, enc, note.updated_ms],
        )?;
        Ok(())
    }

    pub fn delete_note(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM notes WHERE id=?1", params![id])?;
        Ok(())
    }

    // 12h auto-archive and history pocket
    pub fn archive_tabs_now(&self, tabs: &[Tab], reason: &str) -> Result<Vec<ArchivedTab>> {
        let now = Utc::now().timestamp_millis();
        let mut archived = Vec::new();
        for t in tabs {
            if t.url.is_empty() || t.url == "about:blank" {
                continue;
            }
            let item = ArchivedTab {
                id: Uuid::new_v4().to_string(),
                space_id: t.space_id.clone(),
                title: t.title.clone(),
                url: t.url.clone(),
                engine: t.engine,
                archived_ms: now,
                reason: reason.to_string(),
            };
            self.conn.execute(
                "INSERT INTO archived_tabs(id, space_id, title, url, engine, archived_ms, reason)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![
                    item.id,
                    item.space_id,
                    item.title,
                    item.url,
                    item.engine.as_str(),
                    item.archived_ms,
                    item.reason
                ],
            )?;
            archived.push(item);
        }
        Ok(archived)
    }

    pub fn archive_stale_today_tabs(&self, now_ms: i64, max_age_hours: u64) -> Result<Vec<ArchivedTab>> {
        if max_age_hours == 0 {
            return Ok(Vec::new());
        }
        let cutoff = now_ms.saturating_sub((max_age_hours as i64) * 3_600_000);
        let stale: Vec<Tab> = self
            .list_tabs()?
            .into_iter()
            .filter(|t| t.group_kind == TabGroupKind::Today && t.last_active_ms > 0 && t.last_active_ms <= cutoff)
            .collect();
        if stale.is_empty() {
            return Ok(Vec::new());
        }
        let reason = format!("{max_age_hours}h");
        let archived = self.archive_tabs_now(&stale, &reason)?;
        for t in &stale {
            let _ = self.delete_tab(&t.id);
        }
        Ok(archived)
    }

    pub fn list_archived_tabs(&self, limit: usize) -> Result<Vec<ArchivedTab>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, space_id, title, url, engine, archived_ms, reason
             FROM archived_tabs ORDER BY archived_ms DESC LIMIT ?1",
        )?;
        let rows = stmt
            .query_map(params![limit as i64], |r| {
                Ok(ArchivedTab {
                    id: r.get(0)?,
                    space_id: r.get(1)?,
                    title: r.get(2)?,
                    url: r.get(3)?,
                    engine: CoreEngine::from_str_lossy(&r.get::<_, String>(4)?),
                    archived_ms: r.get(5)?,
                    reason: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn archived_count(&self) -> Result<usize> {
        let n: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM archived_tabs", [], |r| r.get(0))?;
        Ok(n as usize)
    }

    pub fn restore_archived_tab(&self, id: &str) -> Result<Option<Tab>> {
        let item: Option<ArchivedTab> = self
            .conn
            .query_row(
                "SELECT id, space_id, title, url, engine, archived_ms, reason FROM archived_tabs WHERE id=?1",
                params![id],
                |r| {
                    Ok(ArchivedTab {
                        id: r.get(0)?,
                        space_id: r.get(1)?,
                        title: r.get(2)?,
                        url: r.get(3)?,
                        engine: CoreEngine::from_str_lossy(&r.get::<_, String>(4)?),
                        archived_ms: r.get(5)?,
                        reason: r.get(6)?,
                    })
                },
            )
            .optional()?;
        let Some(a) = item else {
            return Ok(None);
        };
        let now = Utc::now().timestamp_millis();
        let tab = Tab {
            id: format!("tab-{}", Uuid::new_v4()),
            space_id: a.space_id,
            folder_id: None,
            group_kind: TabGroupKind::Today,
            title: a.title,
            url: a.url,
            favicon_url: None,
            engine: a.engine,
            sleep_state: TabSleepState::Hibernated,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: now,
            sort_order: 999,
        };
        self.upsert_tab(&tab)?;
        self.conn
            .execute("DELETE FROM archived_tabs WHERE id=?1", params![id])?;
        Ok(Some(tab))
    }

    pub fn clear_archived_tabs(&self) -> Result<()> {
        self.conn.execute("DELETE FROM archived_tabs", [])?;
        Ok(())
    }

    pub fn migrate_firefox_tabs_to_primary(&self) -> Result<usize> {
        let tabs_moved = self
            .conn
            .execute("UPDATE tabs SET engine = 'chrome' WHERE engine = 'firefox'", [])?;
        let _ = self
            .conn
            .execute("UPDATE spaces SET default_engine = 'chrome' WHERE default_engine = 'firefox'", [])?;
        Ok(tabs_moved)
    }

    pub fn list_tabs(&self) -> Result<Vec<Tab>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, space_id, folder_id, group_kind, title, url, favicon_url, engine, sleep_state,
                    is_playing_audio, is_pinned_audio, scroll_y, last_active_ms, sort_order
             FROM tabs ORDER BY sort_order ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(Tab {
                    id: r.get(0)?,
                    space_id: r.get(1)?,
                    folder_id: r.get(2)?,
                    group_kind: TabGroupKind::from_str_lossy(&r.get::<_, String>(3)?),
                    title: r.get(4)?,
                    url: r.get(5)?,
                    favicon_url: r.get(6)?,
                    engine: CoreEngine::from_str_lossy(&r.get::<_, String>(7)?),
                    sleep_state: TabSleepState::from_str_lossy(&r.get::<_, String>(8)?),
                    is_playing_audio: r.get::<_, i64>(9)? != 0,
                    is_pinned_audio: r.get::<_, i64>(10)? != 0,
                    scroll_y: r.get(11)?,
                    last_active_ms: r.get(12)?,
                    sort_order: r.get(13)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_tab(&self, tab: &Tab) -> Result<()> {
        self.conn.execute(
            "INSERT INTO tabs(id, space_id, folder_id, group_kind, title, url, favicon_url, engine, sleep_state,
                              is_playing_audio, is_pinned_audio, scroll_y, last_active_ms, sort_order)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)
             ON CONFLICT(id) DO UPDATE SET
               space_id=excluded.space_id,
               folder_id=excluded.folder_id,
               group_kind=excluded.group_kind,
               title=excluded.title,
               url=excluded.url,
               favicon_url=excluded.favicon_url,
               engine=excluded.engine,
               sleep_state=excluded.sleep_state,
               is_playing_audio=excluded.is_playing_audio,
               is_pinned_audio=excluded.is_pinned_audio,
               scroll_y=excluded.scroll_y,
               last_active_ms=excluded.last_active_ms,
               sort_order=excluded.sort_order",
            params![
                tab.id,
                tab.space_id,
                tab.folder_id,
                tab.group_kind.as_str(),
                tab.title,
                tab.url,
                tab.favicon_url,
                tab.engine.as_str(),
                tab.sleep_state.as_str(),
                tab.is_playing_audio as i64,
                tab.is_pinned_audio as i64,
                tab.scroll_y,
                tab.last_active_ms,
                tab.sort_order
            ],
        )?;
        Ok(())
    }

    pub fn delete_tab(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM tabs WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn clear_today_tabs(&self, space_id: &str) -> Result<Vec<Tab>> {
        let removed: Vec<Tab> = self
            .list_tabs()?
            .into_iter()
            .filter(|t| t.space_id == space_id && t.group_kind == TabGroupKind::Today)
            .collect();
        self.conn.execute(
            "DELETE FROM tabs WHERE space_id=?1 AND group_kind='today'",
            params![space_id],
        )?;
        Ok(removed)
    }

    pub fn record_visit(
        &self,
        url: &str,
        title: &str,
        favicon_url: Option<&str>,
        source_browser: Option<&str>,
    ) -> Result<()> {
        if url.is_empty() || url.starts_with("about:") || url.starts_with("vela://") {
            return Ok(());
        }
        let clean_title = {
            let t = title.trim();
            if t.is_empty() {
                let h = crate::adblock::normalize_host(url);
                if h.is_empty() { url.to_string() } else { h }
            } else {
                t.to_string()
            }
        };
        let now = Utc::now().timestamp_millis();
        self.conn.execute(
            "INSERT INTO history(id, url, title, visit_count, last_visit_ms, favicon_url, source_browser)
             VALUES(?1, ?2, ?3, 1, ?4, ?5, ?6)
             ON CONFLICT(url) DO UPDATE SET
               title = CASE
                 WHEN excluded.title != ''
                   AND excluded.title NOT LIKE 'http://%'
                   AND excluded.title NOT LIKE 'https://%'
                   AND lower(excluded.title) != 'problem loading page'
                 THEN excluded.title
                 WHEN trim(history.title) = ''
                 THEN excluded.title
                 ELSE history.title
               END,
               visit_count = history.visit_count + 1,
               last_visit_ms = excluded.last_visit_ms,
               favicon_url = COALESCE(excluded.favicon_url, history.favicon_url)",
            params![Uuid::new_v4().to_string(), url, clean_title, now, favicon_url, source_browser],
        )?;
        Ok(())
    }

    pub fn update_history_title(&self, url: &str, title: &str) -> Result<()> {
        let raw_t = title.trim();
        let fallback_host = crate::adblock::normalize_host(url);
        let t = if raw_t.is_empty() {
            fallback_host.as_str()
        } else {
            raw_t
        };
        let tl = t.to_ascii_lowercase();
        if url.is_empty()
            || url.starts_with("about:")
            || url.starts_with("vela://")
            || t.is_empty()
            || tl == "problem loading page"
            || tl == "new tab"
            || t.starts_with("http://")
            || t.starts_with("https://")
        {
            return Ok(());
        }
        self.conn.execute(
            "UPDATE history SET title=?1 WHERE url=?2",
            params![t, url],
        )?;
        Ok(())
    }

    pub fn insert_history_bulk(&self, entries: &[HistoryEntry]) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut count = 0usize;
        for e in entries {
            if e.url.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT INTO history(id, url, title, visit_count, last_visit_ms, favicon_url, source_browser)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(url) DO UPDATE SET
                   visit_count = MAX(history.visit_count, excluded.visit_count),
                   last_visit_ms = MAX(history.last_visit_ms, excluded.last_visit_ms),
                   title = CASE WHEN excluded.title != '' THEN excluded.title ELSE history.title END",
                params![e.id, e.url, e.title, e.visit_count.max(1), e.last_visit_ms, e.favicon_url, e.source_browser],
            )?;
            count += 1;
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn list_history(&self, query: &str, limit: usize) -> Result<Vec<HistoryEntry>> {
        let q = format!("%{}%", query.trim().to_ascii_lowercase());
        let mut stmt = self.conn.prepare(
            "SELECT id, url, title, visit_count, last_visit_ms, favicon_url, source_browser
             FROM history
             WHERE lower(url) LIKE ?1 OR lower(title) LIKE ?1
             ORDER BY last_visit_ms DESC
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![q, limit as i64], |r| {
                Ok(HistoryEntry {
                    id: r.get(0)?,
                    url: r.get(1)?,
                    title: r.get(2)?,
                    visit_count: r.get(3)?,
                    last_visit_ms: r.get(4)?,
                    favicon_url: r.get(5)?,
                    source_browser: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn insert_bookmarks_bulk(&self, items: &[Bookmark]) -> Result<usize> {
        let tx = self.conn.unchecked_transaction()?;
        let mut count = 0usize;
        for b in items {
            if b.url.is_empty() {
                continue;
            }
            let exists: i64 = tx.query_row(
                "SELECT COUNT(*) FROM bookmarks WHERE url=?1 AND folder_path=?2",
                params![b.url, b.folder_path],
                |r| r.get(0),
            )?;
            if exists == 0 {
                tx.execute(
                    "INSERT INTO bookmarks(id, title, url, folder_path, space_id, created_ms, source_browser)
                     VALUES(?1,?2,?3,?4,?5,?6,?7)",
                    params![b.id, b.title, b.url, b.folder_path, b.space_id, b.created_ms, b.source_browser],
                )?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn is_bookmarked(&self, url: &str) -> Result<bool> {
        if url.is_empty() || url == "about:blank" {
            return Ok(false);
        }
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM bookmarks WHERE url=?1",
            params![url],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    pub fn toggle_bookmark(&self, title: &str, url: &str, space_id: Option<&str>) -> Result<bool> {
        if url.is_empty() || url == "about:blank" || url.starts_with("vela://") {
            return Ok(false);
        }
        if self.is_bookmarked(url)? {
            self.conn
                .execute("DELETE FROM bookmarks WHERE url=?1", params![url])?;
            return Ok(false);
        }
        let clean_title = if title.trim().is_empty() { url } else { title.trim() };
        self.conn.execute(
            "INSERT INTO bookmarks(id, title, url, folder_path, space_id, created_ms, source_browser)
             VALUES(?1,?2,?3,'Saved',?4,?5,'Vela')",
            params![
                Uuid::new_v4().to_string(),
                clean_title,
                url,
                space_id,
                Utc::now().timestamp_millis()
            ],
        )?;
        Ok(true)
    }

    pub fn list_bookmarks(&self, query: &str, limit: usize) -> Result<Vec<Bookmark>> {
        let q = format!("%{}%", query.trim().to_ascii_lowercase());
        let mut stmt = self.conn.prepare(
            "SELECT id, title, url, folder_path, space_id, created_ms, source_browser
             FROM bookmarks
             WHERE lower(title) LIKE ?1 OR lower(url) LIKE ?1 OR lower(folder_path) LIKE ?1
             ORDER BY created_ms DESC
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![q, limit as i64], |r| {
                Ok(Bookmark {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    url: r.get(2)?,
                    folder_path: r.get(3)?,
                    space_id: r.get(4)?,
                    created_ms: r.get(5)?,
                    source_browser: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    // Encrypted at rest
    fn encrypt_secret(&self, plaintext: &str) -> Result<String> {
        let key = Key::<Aes256Gcm>::from_slice(&self.vault_key);
        let cipher = Aes256Gcm::new(key);
        let nonce_bytes = Uuid::new_v4().as_bytes()[..12].to_vec();
        let nonce = Nonce::from_slice(&nonce_bytes);
        let ct = cipher
            .encrypt(nonce, plaintext.as_bytes())
            .map_err(|e| DbError::Crypto(format!("encrypt failed: {e}")))?;
        let mut packed = nonce_bytes;
        packed.extend_from_slice(&ct);
        Ok(format!("v1:{}", B64.encode(packed)))
    }

    fn decrypt_secret(&self, encoded: &str) -> Result<String> {
        let Some(b64) = encoded.strip_prefix("v1:") else {
            return Err(DbError::Crypto("unknown vault envelope".to_string()));
        };
        let raw = B64
            .decode(b64)
            .map_err(|e| DbError::Crypto(format!("base64 decode failed: {e}")))?;
        if raw.len() < 13 {
            return Err(DbError::Crypto("ciphertext truncated".to_string()));
        }
        let key = Key::<Aes256Gcm>::from_slice(&self.vault_key);
        let cipher = Aes256Gcm::new(key);
        let nonce = Nonce::from_slice(&raw[..12]);
        let pt = cipher
            .decrypt(nonce, &raw[12..])
            .map_err(|e| DbError::Crypto(format!("decrypt failed: {e}")))?;
        String::from_utf8(pt).map_err(|e| DbError::Crypto(format!("utf8 failed: {e}")))
    }

    pub fn save_vault_login(&self, login: &VaultLoginSecret) -> Result<()> {
        let enc = self.encrypt_secret(&login.password)?;
        let exists: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM vault_logins WHERE origin_url=?1 AND username=?2",
                params![login.origin_url, login.username],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = exists {
            self.conn.execute(
                "UPDATE vault_logins SET password_enc=?1, source_browser=?2 WHERE id=?3",
                params![enc, login.source_browser, id],
            )?;
        } else {
            self.conn.execute(
                "INSERT INTO vault_logins(id, origin_url, username, password_enc, created_ms, source_browser)
                 VALUES(?1,?2,?3,?4,?5,?6)",
                params![login.id, login.origin_url, login.username, enc, login.created_ms, login.source_browser],
            )?;
        }
        Ok(())
    }

    pub fn list_vault_meta(&self) -> Result<Vec<VaultLoginMeta>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, origin_url, username, created_ms, source_browser FROM vault_logins ORDER BY origin_url ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(VaultLoginMeta {
                    id: r.get(0)?,
                    origin_url: r.get(1)?,
                    username: r.get(2)?,
                    created_ms: r.get(3)?,
                    source_browser: r.get(4)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn list_vault_for_origin(&self, host: &str) -> Result<Vec<VaultLoginMeta>> {
        let norm = crate::adblock::normalize_host(host);
        if norm.is_empty() {
            return Ok(Vec::new());
        }
        let all = self.list_vault_meta()?;
        Ok(all
            .into_iter()
            .filter(|m| {
                let mh = crate::adblock::normalize_host(&m.origin_url);
                !mh.is_empty()
                    && (mh == norm
                        || norm.ends_with(&format!(".{mh}"))
                        || mh.ends_with(&format!(".{norm}")))
            })
            .collect())
    }

    pub fn reveal_vault_password(&self, id: &str) -> Result<Option<String>> {
        let enc: Option<String> = self
            .conn
            .query_row(
                "SELECT password_enc FROM vault_logins WHERE id=?1",
                params![id],
                |r| r.get(0),
            )
            .optional()?;
        match enc {
            Some(e) => Ok(Some(self.decrypt_secret(&e)?)),
            None => Ok(None),
        }
    }

    pub fn delete_vault_login(&self, id: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM vault_logins WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn list_all_notes(&self) -> Result<Vec<NoteEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, space_id, tab_id, title, content_enc, updated_ms
             FROM notes ORDER BY updated_ms DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                let enc: String = r.get(4)?;
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, String>(3)?,
                    enc,
                    r.get::<_, i64>(5)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, sp, tid, title, enc, updated_ms) in rows {
            let content = self.decrypt_secret(&enc).unwrap_or_default();
            out.push(NoteEntry {
                id,
                space_id: sp,
                tab_id: tid,
                title,
                content,
                updated_ms,
            });
        }
        Ok(out)
    }

    pub fn list_all_vault_secrets(&self) -> Result<Vec<VaultLoginSecret>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, origin_url, username, password_enc, created_ms, source_browser
             FROM vault_logins ORDER BY origin_url ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, Option<String>>(5)?,
                ))
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let mut out = Vec::with_capacity(rows.len());
        for (id, origin_url, username, enc, created_ms, source_browser) in rows {
            let password = self.decrypt_secret(&enc)?;
            out.push(VaultLoginSecret {
                id,
                origin_url,
                username,
                password,
                created_ms,
                source_browser,
            });
        }
        Ok(out)
    }

    pub fn set_distiller_api_key(&self, api_key: &str) -> Result<()> {
        let trimmed = api_key.trim();
        if trimmed.is_empty() {
            self.conn
                .execute("DELETE FROM kv_settings WHERE key='distiller_api_key_enc'", [])?;
            return Ok(());
        }
        let enc = self.encrypt_secret(trimmed)?;
        self.set_setting_raw("distiller_api_key_enc", &enc)
    }

    pub fn get_distiller_api_key(&self) -> Result<Option<String>> {
        let Some(enc) = self.get_setting_raw("distiller_api_key_enc")? else {
            return Ok(None);
        };
        Ok(Some(self.decrypt_secret(&enc)?))
    }

    pub fn has_distiller_api_key(&self) -> bool {
        self.get_setting_raw("distiller_api_key_enc")
            .ok()
            .flatten()
            .is_some_and(|s| !s.is_empty())
    }

    pub fn export_encrypted_bundle(
        &self,
        dest: &Path,
        passphrase: &str,
        include_vault: bool,
    ) -> Result<PortableBundleSummary> {
        if passphrase.chars().count() < 6 {
            return Err(DbError::Crypto(
                "Passphrase must be at least 6 characters".to_string(),
            ));
        }
        let spaces: Vec<Space> = self
            .list_spaces()?
            .into_iter()
            .filter(|s| s.id != "space-private")
            .collect();
        let folders: Vec<Folder> = self
            .list_folders()?
            .into_iter()
            .filter(|f| f.space_id != "space-private")
            .collect();
        let bookmarks = self.list_bookmarks("", 5000)?;
        let notes: Vec<NoteEntry> = self
            .list_all_notes()?
            .into_iter()
            .filter(|n| n.space_id != "space-private")
            .collect();
        let domain_routes = self.list_domain_routes()?;
        let search_engines = self.list_search_engines()?;
        let site_prefs = self.list_site_prefs()?;
        let custom_themes = self.list_custom_themes()?;
        let user_scripts = self.list_user_scripts()?;
        let adblock_allowlist = self.load_allowlist()?;
        let vault_logins = if include_vault {
            self.list_all_vault_secrets()?
        } else {
            Vec::new()
        };

        let summary = PortableBundleSummary {
            spaces: spaces.len(),
            folders: folders.len(),
            bookmarks: bookmarks.len(),
            notes: notes.len(),
            domain_routes: domain_routes.len(),
            search_engines: search_engines.len(),
            custom_themes: custom_themes.len(),
            user_scripts: user_scripts.len(),
            vault_logins: vault_logins.len(),
            path: dest.to_string_lossy().to_string(),
        };

        let session_snapshots: Vec<SessionSnapshot> = self
            .list_snapshots()?
            .into_iter()
            .filter(|s| s.space_id != "space-private")
            .collect();
        let payload = PortableBundlePayload {
            version: 1,
            exported_at_ms: Utc::now().timestamp_millis(),
            settings: self.load_settings()?,
            spaces,
            folders,
            bookmarks,
            notes,
            domain_routes,
            search_engines,
            site_prefs,
            custom_themes,
            user_scripts,
            adblock_allowlist,
            vault_logins,
            session_snapshots,
        };
        let plaintext = serde_json::to_vec(&payload)?;

        let salt = *Uuid::new_v4().as_bytes();
        let nonce_uuid = *Uuid::new_v4().as_bytes();
        let nonce_bytes = &nonce_uuid[..12];
        let mut derived = [0u8; 32];
        let iterations: u32 = 200_000;
        pbkdf2::pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, iterations, &mut derived);

        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&derived));
        let ciphertext = cipher
            .encrypt(Nonce::from_slice(nonce_bytes), plaintext.as_slice())
            .map_err(|e| DbError::Crypto(format!("bundle encrypt failed: {e}")))?;

        let envelope = serde_json::json!({
            "format": "vela-vault-v1",
            "kdf": "pbkdf2-sha256",
            "iterations": iterations,
            "salt_b64": B64.encode(salt),
            "nonce_b64": B64.encode(nonce_bytes),
            "ciphertext_b64": B64.encode(ciphertext),
        });
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(dest, serde_json::to_vec_pretty(&envelope)?)?;
        Ok(summary)
    }

    pub fn import_encrypted_bundle(
        &self,
        src: &Path,
        passphrase: &str,
    ) -> Result<PortableBundleSummary> {
        let raw = std::fs::read(src)?;
        let env: serde_json::Value = serde_json::from_slice(&raw)
            .map_err(|_| DbError::Crypto("Invalid .vela-vault file format".to_string()))?;
        if env.get("format").and_then(|v| v.as_str()) != Some("vela-vault-v1") {
            return Err(DbError::Crypto("Unsupported .vela-vault version".to_string()));
        }
        let iterations = env
            .get("iterations")
            .and_then(|v| v.as_u64())
            .unwrap_or(200_000) as u32;
        if !(10_000..=1_000_000).contains(&iterations) {
            return Err(DbError::Crypto("Invalid KDF iteration count".to_string()));
        }
        let salt = B64
            .decode(env.get("salt_b64").and_then(|v| v.as_str()).unwrap_or(""))
            .map_err(|_| DbError::Crypto("Corrupted bundle salt".to_string()))?;
        let nonce = B64
            .decode(env.get("nonce_b64").and_then(|v| v.as_str()).unwrap_or(""))
            .map_err(|_| DbError::Crypto("Corrupted bundle nonce".to_string()))?;
        let ciphertext = B64
            .decode(env.get("ciphertext_b64").and_then(|v| v.as_str()).unwrap_or(""))
            .map_err(|_| DbError::Crypto("Corrupted bundle payload".to_string()))?;
        if nonce.len() != 12 {
            return Err(DbError::Crypto("Invalid bundle nonce length".to_string()));
        }

        let mut derived = [0u8; 32];
        pbkdf2::pbkdf2_hmac::<Sha256>(passphrase.as_bytes(), &salt, iterations, &mut derived);
        let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&derived));
        let plaintext = cipher
            .decrypt(Nonce::from_slice(&nonce), ciphertext.as_slice())
            .map_err(|_| {
                DbError::Crypto("Wrong passphrase or corrupted .vela-vault file".to_string())
            })?;
        let payload: PortableBundlePayload = serde_json::from_slice(&plaintext)?;

        let _ = self.create_migration_backup();
        self.save_settings(&payload.settings)?;
        self.save_allowlist(&payload.adblock_allowlist)?;
        for sp in &payload.spaces {
            if sp.id != "space-private" {
                self.upsert_space(sp)?;
            }
        }
        for fl in &payload.folders {
            if fl.space_id != "space-private" {
                self.upsert_folder(fl)?;
            }
        }
        for bm in &payload.bookmarks {
            self.conn.execute(
                "INSERT INTO bookmarks(id, title, url, folder_path, space_id, created_ms, source_browser)
                 VALUES(?1,?2,?3,?4,?5,?6,?7)
                 ON CONFLICT(id) DO UPDATE SET
                   title=excluded.title, url=excluded.url, folder_path=excluded.folder_path,
                   space_id=excluded.space_id, source_browser=excluded.source_browser",
                params![
                    bm.id, bm.title, bm.url, bm.folder_path, bm.space_id, bm.created_ms, bm.source_browser
                ],
            )?;
        }
        for n in &payload.notes {
            if n.space_id != "space-private" {
                self.upsert_note(n)?;
            }
        }
        for r in &payload.domain_routes {
            self.upsert_domain_route(r)?;
        }
        for se in &payload.search_engines {
            self.upsert_search_engine(se)?;
        }
        for sp in &payload.site_prefs {
            self.upsert_site_prefs(sp)?;
        }
        for th in &payload.custom_themes {
            self.upsert_custom_theme(th)?;
        }
        for us in &payload.user_scripts {
            self.upsert_user_script(us)?;
        }
        for lg in &payload.vault_logins {
            self.save_vault_login(lg)?;
        }
        for sn in &payload.session_snapshots {
            if sn.space_id != "space-private" {
                self.save_snapshot(sn)?;
            }
        }

        Ok(PortableBundleSummary {
            spaces: payload.spaces.len(),
            folders: payload.folders.len(),
            bookmarks: payload.bookmarks.len(),
            notes: payload.notes.len(),
            domain_routes: payload.domain_routes.len(),
            search_engines: payload.search_engines.len(),
            custom_themes: payload.custom_themes.len(),
            user_scripts: payload.user_scripts.len(),
            vault_logins: payload.vault_logins.len(),
            path: src.to_string_lossy().to_string(),
        })
    }

    pub fn list_search_engines(&self) -> Result<Vec<SearchEngine>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, keyword, url_template, is_default FROM search_engines ORDER BY is_default DESC, name ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(SearchEngine {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    keyword: r.get(2)?,
                    url_template: r.get(3)?,
                    is_default: r.get::<_, i64>(4)? != 0,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_search_engine(&self, engine: &SearchEngine) -> Result<()> {
        if engine.is_default {
            self.conn.execute("UPDATE search_engines SET is_default=0", [])?;
        }
        self.conn.execute(
            "INSERT INTO search_engines(id, name, keyword, url_template, is_default)
             VALUES(?1,?2,?3,?4,?5)
             ON CONFLICT(keyword) DO UPDATE SET name=excluded.name, url_template=excluded.url_template, is_default=excluded.is_default",
            params![engine.id, engine.name, engine.keyword, engine.url_template, engine.is_default as i64],
        )?;
        Ok(())
    }

    pub fn set_default_search_engine(&self, id: &str) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        tx.execute("UPDATE search_engines SET is_default=0", [])?;
        tx.execute("UPDATE search_engines SET is_default=1 WHERE id=?1", params![id])?;
        tx.commit()?;
        Ok(())
    }

    pub fn delete_search_engine(&self, id: &str) -> Result<()> {
        let total: i64 = self.conn.query_row("SELECT COUNT(*) FROM search_engines", [], |r| r.get(0))?;
        if total <= 1 {
            return Ok(());
        }
        let was_default: Option<i64> = self
            .conn
            .query_row("SELECT is_default FROM search_engines WHERE id=?1", params![id], |r| r.get(0))
            .optional()?;
        self.conn.execute("DELETE FROM search_engines WHERE id=?1", params![id])?;
        if was_default == Some(1)
            && let Some(next_id) = self
                .conn
                .query_row("SELECT id FROM search_engines ORDER BY name ASC LIMIT 1", [], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
        {
            self.conn
                .execute("UPDATE search_engines SET is_default=1 WHERE id=?1", params![next_id])?;
        }
        Ok(())
    }

    pub fn clear_browsing_data(
        &self,
        clear_history: bool,
        clear_archived: bool,
        clear_site_prefs: bool,
        clear_cookies: bool,
    ) -> Result<()> {
        self.clear_browsing_data_since(None, clear_history, clear_archived, clear_site_prefs, clear_cookies)
    }

    pub fn clear_browsing_data_since(
        &self,
        since_ms: Option<i64>,
        clear_history: bool,
        clear_archived: bool,
        clear_site_prefs: bool,
        clear_cookies: bool,
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        if clear_history {
            if let Some(ts) = since_ms {
                tx.execute("DELETE FROM history WHERE last_visit_ms >= ?1", params![ts])?;
            } else {
                tx.execute("DELETE FROM history", [])?;
            }
        }
        if clear_archived {
            if let Some(ts) = since_ms {
                tx.execute("DELETE FROM archived_tabs WHERE archived_ms >= ?1", params![ts])?;
            } else {
                tx.execute("DELETE FROM archived_tabs", [])?;
            }
        }
        if clear_site_prefs {
            tx.execute("DELETE FROM site_prefs", [])?;
        }
        if clear_cookies {
            tx.execute("DELETE FROM cookies_store", [])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn export_bookmarks_html(&self, dest: &Path) -> Result<usize> {
        let items = self.list_bookmarks("", 10_000)?;
        let esc = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
        };
        let mut out = String::from("<!DOCTYPE NETSCAPE-Bookmark-file-1>\n<!-- This is an automatically generated file. -->\n<META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n<TITLE>Vela Bookmarks</TITLE>\n<H1>Vela Bookmarks</H1>\n<DL><p>\n");
        for b in &items {
            let add_date = (b.created_ms / 1000).max(0);
            out.push_str(&format!(
                "    <DT><A HREF=\"{}\" ADD_DATE=\"{}\">{}</A>\n",
                esc(&b.url),
                add_date,
                esc(&b.title)
            ));
        }
        out.push_str("</DL><p>\n");
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(dest, out)?;
        Ok(items.len())
    }

    pub fn export_history_csv(&self, dest: &Path) -> Result<usize> {
        let items = self.list_history("", 10_000)?;
        let csv_esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = String::from("title,url,visit_count,last_visit_ms,source_browser\n");
        for h in &items {
            out.push_str(&format!(
                "{},{},{},{},{}\n",
                csv_esc(&h.title),
                csv_esc(&h.url),
                h.visit_count,
                h.last_visit_ms,
                csv_esc(h.source_browser.as_deref().unwrap_or("Vela"))
            ));
        }
        if let Some(parent) = dest.parent()
            && !parent.as_os_str().is_empty()
        {
            let _ = std::fs::create_dir_all(parent);
        }
        std::fs::write(dest, out)?;
        Ok(items.len())
    }

    pub fn upsert_extension(&self, ext: &ExtensionEntry) -> Result<()> {
        self.conn.execute(
            "INSERT INTO extensions(id, name, version, browser_engine, source_browser, enabled, store_url, install_path, kind)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, version=excluded.version, enabled=excluded.enabled, install_path=excluded.install_path, kind=excluded.kind",
            params![ext.id, ext.name, ext.version, ext.browser_engine, ext.source_browser, ext.enabled as i64, ext.store_url, ext.install_path, ext.kind],
        )?;
        Ok(())
    }

    pub fn list_extensions(&self) -> Result<Vec<ExtensionEntry>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, version, browser_engine, source_browser, enabled, store_url, install_path, kind FROM extensions ORDER BY name ASC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(ExtensionEntry {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    version: r.get(2)?,
                    browser_engine: r.get(3)?,
                    source_browser: r.get(4)?,
                    enabled: r.get::<_, i64>(5)? != 0,
                    store_url: r.get(6)?,
                    install_path: r.get(7)?,
                    kind: r.get::<_, String>(8).unwrap_or_else(|_| "imported".to_string()),
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn set_extension_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE extensions SET enabled=?1 WHERE id=?2",
            params![enabled as i64, id],
        )?;
        Ok(())
    }

    pub fn delete_extension(&self, id: &str) -> Result<Option<String>> {
        let path: Option<String> = self
            .conn
            .query_row("SELECT install_path FROM extensions WHERE id=?1", params![id], |r| r.get(0))
            .optional()?
            .flatten();
        self.conn.execute("DELETE FROM extensions WHERE id=?1", params![id])?;
        Ok(path)
    }

    pub fn list_custom_themes(&self) -> Result<Vec<CustomTheme>> {
        let mut stmt = self.conn.prepare("SELECT json FROM custom_themes ORDER BY name ASC")?;
        let rows = stmt
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows
            .into_iter()
            .filter_map(|j| serde_json::from_str::<CustomTheme>(&j).ok())
            .collect())
    }

    pub fn upsert_custom_theme(&self, theme: &CustomTheme) -> Result<()> {
        let json = serde_json::to_string(theme)?;
        self.conn.execute(
            "INSERT INTO custom_themes(id, name, json) VALUES(?1,?2,?3)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, json=excluded.json",
            params![theme.id, theme.name, json],
        )?;
        Ok(())
    }

    pub fn delete_custom_theme(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM custom_themes WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn list_user_scripts(&self) -> Result<Vec<UserScriptExtension>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, name, match_pattern, js_code, css_code, enabled, created_ms FROM user_scripts ORDER BY created_ms DESC",
        )?;
        let rows = stmt
            .query_map([], |r| {
                Ok(UserScriptExtension {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    match_pattern: r.get(2)?,
                    js_code: r.get(3)?,
                    css_code: r.get(4)?,
                    enabled: r.get::<_, i64>(5)? != 0,
                    created_ms: r.get(6)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(rows)
    }

    pub fn upsert_user_script(&self, script: &UserScriptExtension) -> Result<()> {
        self.conn.execute(
            "INSERT INTO user_scripts(id, name, match_pattern, js_code, css_code, enabled, created_ms)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(id) DO UPDATE SET name=excluded.name, match_pattern=excluded.match_pattern, js_code=excluded.js_code, css_code=excluded.css_code, enabled=excluded.enabled",
            params![script.id, script.name, script.match_pattern, script.js_code, script.css_code, script.enabled as i64, script.created_ms],
        )?;
        Ok(())
    }

    pub fn set_user_script_enabled(&self, id: &str, enabled: bool) -> Result<()> {
        self.conn.execute(
            "UPDATE user_scripts SET enabled=?1 WHERE id=?2",
            params![enabled as i64, id],
        )?;
        Ok(())
    }

    pub fn delete_user_script(&self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM user_scripts WHERE id=?1", params![id])?;
        Ok(())
    }

    pub fn insert_autofill(&self, entry: &AutofillEntry) -> Result<()> {
        self.conn.execute(
            "INSERT INTO autofill(id, field_name, value, count, source_browser) VALUES(?1,?2,?3,?4,?5)",
            params![entry.id, entry.field_name, entry.value, entry.count, entry.source_browser],
        )?;
        Ok(())
    }

    pub fn insert_permission(&self, perm: &SitePermission) -> Result<()> {
        self.conn.execute(
            "INSERT INTO permissions(id, origin, permission, setting, source_browser) VALUES(?1,?2,?3,?4,?5)",
            params![perm.id, perm.origin, perm.permission, perm.setting, perm.source_browser],
        )?;
        Ok(())
    }

    pub fn list_permissions(&self, origin_filter: Option<&str>) -> Result<Vec<SitePermission>> {
        let rows = if let Some(orig) = origin_filter {
            let norm = crate::adblock::normalize_host(orig);
            let mut stmt = self.conn.prepare(
                "SELECT id, origin, permission, setting, source_browser FROM permissions WHERE origin=?1 ORDER BY permission ASC",
            )?;
            let mapped = stmt
                .query_map(params![norm], |r| {
                    Ok(SitePermission {
                        id: r.get(0)?,
                        origin: r.get(1)?,
                        permission: r.get(2)?,
                        setting: r.get(3)?,
                        source_browser: r.get(4)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            mapped
        } else {
            let mut stmt = self.conn.prepare(
                "SELECT id, origin, permission, setting, source_browser FROM permissions ORDER BY origin ASC, permission ASC",
            )?;
            let mapped = stmt
                .query_map([], |r| {
                    Ok(SitePermission {
                        id: r.get(0)?,
                        origin: r.get(1)?,
                        permission: r.get(2)?,
                        setting: r.get(3)?,
                        source_browser: r.get(4)?,
                    })
                })?
                .collect::<std::result::Result<Vec<_>, _>>()?;
            mapped
        };
        Ok(rows)
    }

    pub fn upsert_permission(&self, origin: &str, permission: &str, setting: &str) -> Result<()> {
        let norm = crate::adblock::normalize_host(origin);
        let perm = permission.trim().to_ascii_lowercase();
        if norm.is_empty() || perm.is_empty() {
            return Ok(());
        }
        let st = setting.trim().to_ascii_lowercase();
        if st == "ask" || st == "default" {
            self.conn.execute(
                "DELETE FROM permissions WHERE origin=?1 AND permission=?2",
                params![norm, perm],
            )?;
            return Ok(());
        }
        let id = format!("{norm}:{perm}");
        self.conn.execute(
            "INSERT INTO permissions(id, origin, permission, setting, source_browser)
             VALUES(?1,?2,?3,?4,'Vela')
             ON CONFLICT(id) DO UPDATE SET setting=excluded.setting",
            params![id, norm, perm, st],
        )?;
        Ok(())
    }

    pub fn clear_permissions(&self, origin: Option<&str>) -> Result<usize> {
        let count = if let Some(orig) = origin {
            let norm = crate::adblock::normalize_host(orig);
            self.conn
                .execute("DELETE FROM permissions WHERE origin=?1", params![norm])?
        } else {
            self.conn.execute("DELETE FROM permissions", [])?
        };
        Ok(count)
    }

    pub fn save_cookie_portable(&self, c: &PortableCookie) -> Result<()> {
        let enc = self.encrypt_secret(&c.value)?;
        let id = format!("{}:{}:{}", c.domain, c.path, c.name);
        self.conn.execute(
            "INSERT INTO cookies_store(id, name, value_enc, domain, path, expires_unix, is_secure, is_http_only, same_site)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)
             ON CONFLICT(id) DO UPDATE SET value_enc=excluded.value_enc, expires_unix=excluded.expires_unix",
            params![id, c.name, enc, c.domain, c.path, c.expires_unix, c.is_secure as i64, c.is_http_only as i64, c.same_site],
        )?;
        Ok(())
    }

    pub fn count_table(&self, table: &str) -> Result<usize> {
        let allowed = matches!(
            table,
            "spaces" | "folders" | "tabs" | "history" | "bookmarks" | "vault_logins"
                | "search_engines" | "extensions" | "autofill" | "permissions" | "cookies_store"
        );
        if !allowed {
            return Ok(0);
        }
        let sql = format!("SELECT COUNT(*) FROM {table}");
        let n: i64 = self.conn.query_row(&sql, [], |r| r.get(0))?;
        Ok(n as usize)
    }

    pub fn search_command_bar(&self, raw_query: &str, active_tabs: &[Tab]) -> Result<Vec<CommandBarResult>> {
        let q = raw_query.trim();
        let ql = q.to_ascii_lowercase();
        let mut results = Vec::new();

        for eng in self.list_search_engines()? {
            if ql.starts_with(&eng.keyword.to_ascii_lowercase()) {
                let term = q[eng.keyword.len()..].trim();
                let target = eng
                    .url_template
                    .replace("{q}", &url_encode(term));
                results.push(CommandBarResult {
                    kind: "bang".to_string(),
                    title: format!("Search {}: {}", eng.name, if term.is_empty() { "..." } else { term }),
                    subtitle: eng.keyword,
                    url: target,
                    tab_id: None,
                    engine: None,
                    score: 1000,
                });
            }
        }

        let match_raw_url = ql.starts_with("http") || ql.starts_with("www.");
        let allow_sorry = ql.contains("sorry");
        let allow_problem = ql.contains("problem");
        let mut seen_tab_keys: std::collections::HashSet<(String, String)> = std::collections::HashSet::new();
        let mut seen_hist_idx: std::collections::HashMap<String, (usize, bool)> = std::collections::HashMap::new();

        for tab in active_tabs {
            let raw_tl = tab.title.trim().to_ascii_lowercase();
            if !allow_problem && raw_tl == "problem loading page" {
                continue;
            }
            if !allow_sorry && tab.url.contains("/sorry/index") {
                continue;
            }
            let clean_title = clean_omnibox_title(&tab.title, &tab.url);
            let tl = clean_title.to_ascii_lowercase();
            let ul = if match_raw_url {
                tab.url.to_ascii_lowercase()
            } else {
                strip_scheme_and_www(&tab.url)
            };
            let dedupe_key = (tl.clone(), tab.url.trim_end_matches('/').to_ascii_lowercase());
            if !seen_tab_keys.insert(dedupe_key) {
                continue;
            }
            if ql.is_empty() || tl.contains(&ql) || ul.contains(&ql) {
                let score = if tl.starts_with(&ql) { 900 } else { 750 };
                results.push(CommandBarResult {
                    kind: "tab".to_string(),
                    title: clean_title,
                    subtitle: format!("{} · {}", tab.engine.display_short(), tab.url),
                    url: tab.url.clone(),
                    tab_id: Some(tab.id.clone()),
                    engine: Some(tab.engine),
                    score,
                });
            }
        }

        for bm in self.list_bookmarks(&ql, 8)? {
            let ul = if match_raw_url {
                bm.url.to_ascii_lowercase()
            } else {
                strip_scheme_and_www(&bm.url)
            };
            if !ql.is_empty() && !bm.title.to_ascii_lowercase().contains(&ql) && !ul.contains(&ql) {
                continue;
            }
            results.push(CommandBarResult {
                kind: "bookmark".to_string(),
                title: bm.title,
                subtitle: if bm.folder_path.is_empty() { bm.url.clone() } else { format!("{} · {}", bm.folder_path, bm.url) },
                url: bm.url,
                tab_id: None,
                engine: None,
                score: 620,
            });
        }

        for h in self.list_history(&ql, 8)? {
            if !allow_sorry && h.url.contains("/sorry/index") {
                continue;
            }
            if !allow_problem && h.title.trim().eq_ignore_ascii_case("problem loading page") {
                continue;
            }
            let norm_url = h.url.trim_end_matches('/').to_ascii_lowercase();
            let clean_title = clean_omnibox_title(&h.title, &h.url);
            let ul = if match_raw_url {
                h.url.to_ascii_lowercase()
            } else {
                strip_scheme_and_www(&h.url)
            };
            if !ql.is_empty() && !clean_title.to_ascii_lowercase().contains(&ql) && !ul.contains(&ql) {
                continue;
            }
            let raw_t = h.title.trim();
            let host_only = crate::adblock::normalize_host(&h.url);
            let has_real_title = !raw_t.is_empty()
                && !raw_t.starts_with("http://")
                && !raw_t.starts_with("https://")
                && !raw_t.eq_ignore_ascii_case(&host_only);
            let frecency = 400 + (h.visit_count.min(100) * 2);
            let candidate = CommandBarResult {
                kind: "history".to_string(),
                title: clean_title,
                subtitle: h.url.clone(),
                url: h.url,
                tab_id: None,
                engine: None,
                score: frecency,
            };
            if let Some(&(prev_idx, prev_real)) = seen_hist_idx.get(&norm_url) {
                let better = (has_real_title && !prev_real)
                    || (has_real_title == prev_real && frecency > results[prev_idx].score);
                if better {
                    results[prev_idx] = candidate;
                    seen_hist_idx.insert(norm_url, (prev_idx, has_real_title));
                }
                continue;
            }
            let idx = results.len();
            results.push(candidate);
            seen_hist_idx.insert(norm_url, (idx, has_real_title));
        }

        if !q.is_empty() {
            let search_engines = self.list_search_engines()?;
            let resolved = resolve_omnibox_input(q, &search_engines);
            let def_name = search_engines
                .iter()
                .find(|e| e.is_default)
                .map(|e| e.name.as_str())
                .unwrap_or("web");
            results.push(CommandBarResult {
                kind: "url".to_string(),
                title: if looks_like_url(q) {
                    format!("Open {q}")
                } else {
                    format!("Search {def_name} for \"{q}\"")
                },
                subtitle: resolved.clone(),
                url: resolved,
                tab_id: None,
                engine: None,
                score: 960,
            });
        }

        results.sort_by(|a, b| b.score.cmp(&a.score));
        results.truncate(16);
        Ok(results)
    }

    pub fn has_migration_backup(&self) -> bool {
        self.backup_path.is_file()
    }

    pub fn create_migration_backup(&self) -> Result<()> {
        // Flush WAL into main db before backing up
        let _ = self.conn.execute_batch("PRAGMA wal_checkpoint(FULL);");
        std::fs::copy(&self.db_path, &self.backup_path)?;
        Ok(())
    }

    pub fn restore_migration_backup(data_dir: &Path) -> Result<Self> {
        let db_path = data_dir.join("vela_state.db");
        let backup_path = data_dir.join("vela_state.pre_migration.bak");
        if !backup_path.is_file() {
            return Err(DbError::NoBackup);
        }
        let wal = data_dir.join("vela_state.db-wal");
        let shm = data_dir.join("vela_state.db-shm");
        let _ = std::fs::remove_file(&wal);
        let _ = std::fs::remove_file(&shm);
        std::fs::copy(&backup_path, &db_path)?;
        let _ = std::fs::remove_file(&backup_path);
        Self::open(data_dir)
    }
}

fn strip_scheme_and_www(url: &str) -> String {
    let lower = url.trim().to_ascii_lowercase();
    let no_scheme = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
        .unwrap_or(&lower);
    no_scheme.strip_prefix("www.").unwrap_or(no_scheme).to_string()
}

fn clean_omnibox_title(title: &str, url: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() || trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let host = crate::adblock::normalize_host(url);
        if !host.is_empty() {
            return host;
        }
        let stripped = strip_scheme_and_www(url);
        return if stripped.is_empty() { url.to_string() } else { stripped };
    }
    trimmed.to_string()
}

pub fn looks_like_url(input: &str) -> bool {
    let s = input.trim();
    if s.contains(' ') {
        return false;
    }
    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("about:") || s.starts_with("file://") {
        return true;
    }
    if s.starts_with("localhost") || s.starts_with("127.0.0.1") {
        return true;
    }
    s.contains('.') && s.chars().all(|c| !c.is_whitespace())
}

pub fn resolve_omnibox_input(input: &str, engines: &[SearchEngine]) -> String {
    let s = input.trim();
    if s.is_empty() {
        return "about:blank".to_string();
    }
    if s.starts_with("http://") || s.starts_with("https://") || s.starts_with("about:") || s.starts_with("file://") {
        return s.to_string();
    }
    for eng in engines {
        if let Some(rest) = s.strip_prefix(&eng.keyword)
            && (rest.is_empty() || rest.starts_with(' '))
        {
            return eng.url_template.replace("{q}", &url_encode(rest.trim()));
        }
    }
    if looks_like_url(s) {
        if s.starts_with("localhost") || s.starts_with("127.0.0.1") {
            return format!("http://{s}");
        }
        return format!("https://{s}");
    }
    let default_tpl = engines
        .iter()
        .find(|e| e.is_default)
        .map(|e| e.url_template.as_str())
        .unwrap_or("https://duckduckgo.com/?q={q}");
    default_tpl.replace("{q}", &url_encode(s))
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

fn generate_vault_key() -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(Uuid::new_v4().as_bytes());
    h.update(Uuid::new_v4().as_bytes());
    h.update(Utc::now().timestamp_nanos_opt().unwrap_or(0).to_le_bytes());
    h.finalize().into()
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn keyring_account_id(data_dir: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let canonical = std::fs::canonicalize(data_dir).unwrap_or_else(|_| data_dir.to_path_buf());
    let digest = Sha256::digest(canonical.as_os_str().as_bytes());
    let mut hex16 = String::with_capacity(16);
    for b in &digest[..8] {
        hex16.push_str(&format!("{b:02x}"));
    }
    format!("vela-vault-{hex16}")
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn encode_hex_32(bytes: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for b in bytes {
        out.push_str(&format!("{b:02x}"));
    }
    out
}

#[cfg(any(target_os = "macos", target_os = "linux"))]
fn decode_hex_32(s: &str) -> Option<[u8; 32]> {
    let s = s.trim();
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

#[cfg(unix)]
fn write_key_file_0600(key_path: &Path, data: &[u8]) -> Result<()> {
    use std::io::Write;
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(key_path)?;
    f.write_all(data)?;
    let _ = std::fs::set_permissions(key_path, std::fs::Permissions::from_mode(0o600));
    Ok(())
}

#[cfg(target_os = "windows")]
fn load_or_create_vault_key(data_dir: &Path) -> Result<([u8; 32], &'static str)> {
    let key_path = data_dir.join(".vault.key");
    if key_path.is_file() {
        let raw = std::fs::read(&key_path)?;
        if let Some(dec) = unprotect_local_key(&raw)
            && dec.len() == 32
        {
            let mut key = [0u8; 32];
            key.copy_from_slice(&dec);
            return Ok((key, "Windows DPAPI"));
        }
    }
    let key_bytes = generate_vault_key();
    let protected = protect_local_key(&key_bytes)?;
    std::fs::write(&key_path, protected)?;
    Ok((key_bytes, "Windows DPAPI"))
}

#[cfg(target_os = "windows")]
fn protect_local_key(raw: &[u8]) -> Result<Vec<u8>> {
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData,
    };
    use windows::Win32::Foundation::LocalFree;
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: raw.len() as u32,
            pbData: raw.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        if CryptProtectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).is_err() {
            return Err(DbError::Crypto("DPAPI CryptProtectData failed".to_string()));
        }
        let slice = std::slice::from_raw_parts(output.pbData, output.cbData as usize);
        let mut out = b"DPAPI1:".to_vec();
        out.extend_from_slice(slice);
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(output.pbData as *mut _)));
        Ok(out)
    }
}

#[cfg(target_os = "windows")]
fn unprotect_local_key(stored: &[u8]) -> Option<Vec<u8>> {
    let payload = stored.strip_prefix(b"DPAPI1:")?;
    use windows::Win32::Foundation::LocalFree;
    use windows::Win32::Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptUnprotectData,
    };
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: payload.len() as u32,
            pbData: payload.as_ptr() as *mut u8,
        };
        let mut output = CRYPT_INTEGER_BLOB::default();
        if CryptUnprotectData(&input, None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut output).is_err() {
            return None;
        }
        let out = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        let _ = LocalFree(Some(windows::Win32::Foundation::HLOCAL(output.pbData as *mut _)));
        Some(out)
    }
}

#[cfg(target_os = "macos")]
fn load_or_create_vault_key(data_dir: &Path) -> Result<([u8; 32], &'static str)> {
    use std::process::{Command, Stdio};
    let key_path = data_dir.join(".vault.key");
    if key_path.is_file() {
        let raw = std::fs::read(&key_path)?;
        if let Some(acct_bytes) = raw.strip_prefix(b"KEYCHAIN1:")
            && let Ok(account) = std::str::from_utf8(acct_bytes).map(str::trim)
            && !account.is_empty()
            && let Ok(out) = Command::new("/usr/bin/security")
                .args(["find-generic-password", "-a", account, "-s", "vela-browser-vault", "-w"])
                .stderr(Stdio::null())
                .output()
            && out.status.success()
            && let Ok(hex) = std::str::from_utf8(&out.stdout)
            && let Some(key) = decode_hex_32(hex)
        {
            return Ok((key, "macOS Keychain"));
        }
        if let Some(payload) = raw.strip_prefix(b"MODE600:")
            && payload.len() == 32
        {
            let mut key = [0u8; 32];
            key.copy_from_slice(payload);
            return Ok((key, "Local 0600 File"));
        }
    }
    let key_bytes = generate_vault_key();
    let account = keyring_account_id(data_dir);
    let hex = encode_hex_32(&key_bytes);
    let stored_in_keychain = Command::new("/usr/bin/security")
        .args(["add-generic-password", "-U", "-a", &account, "-s", "vela-browser-vault", "-w", &hex])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if stored_in_keychain {
        let marker = format!("KEYCHAIN1:{account}");
        write_key_file_0600(&key_path, marker.as_bytes())?;
        return Ok((key_bytes, "macOS Keychain"));
    }
    let mut fallback = b"MODE600:".to_vec();
    fallback.extend_from_slice(&key_bytes);
    write_key_file_0600(&key_path, &fallback)?;
    Ok((key_bytes, "Local 0600 File"))
}

#[cfg(target_os = "linux")]
fn load_or_create_vault_key(data_dir: &Path) -> Result<([u8; 32], &'static str)> {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let key_path = data_dir.join(".vault.key");
    if key_path.is_file() {
        let raw = std::fs::read(&key_path)?;
        if let Some(acct_bytes) = raw.strip_prefix(b"SECRET1:")
            && let Ok(account) = std::str::from_utf8(acct_bytes).map(str::trim)
            && !account.is_empty()
            && let Ok(out) = Command::new("secret-tool")
                .args(["lookup", "service", "vela-browser-vault", "account", account])
                .stderr(Stdio::null())
                .output()
            && out.status.success()
            && let Ok(hex) = std::str::from_utf8(&out.stdout)
            && let Some(key) = decode_hex_32(hex)
        {
            return Ok((key, "Linux Secret Service"));
        }
        if let Some(payload) = raw.strip_prefix(b"MODE600:")
            && payload.len() == 32
        {
            let mut key = [0u8; 32];
            key.copy_from_slice(payload);
            return Ok((key, "Local 0600 File"));
        }
    }
    let key_bytes = generate_vault_key();
    let account = keyring_account_id(data_dir);
    let hex = encode_hex_32(&key_bytes);
    let stored_in_keyring = match Command::new("secret-tool")
        .args([
            "store",
            "--label=Vela Browser Vault",
            "service",
            "vela-browser-vault",
            "account",
            &account,
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            let wrote = child
                .stdin
                .take()
                .is_some_and(|mut stdin| stdin.write_all(hex.as_bytes()).is_ok());
            child.wait().is_ok_and(|s| wrote && s.success())
        }
        Err(_) => false,
    };
    if stored_in_keyring {
        let marker = format!("SECRET1:{account}");
        write_key_file_0600(&key_path, marker.as_bytes())?;
        return Ok((key_bytes, "Linux Secret Service"));
    }
    let mut fallback = b"MODE600:".to_vec();
    fallback.extend_from_slice(&key_bytes);
    write_key_file_0600(&key_path, &fallback)?;
    Ok((key_bytes, "Local 0600 File"))
}

#[cfg(all(not(target_os = "windows"), not(target_os = "macos"), not(target_os = "linux")))]
fn load_or_create_vault_key(data_dir: &Path) -> Result<([u8; 32], &'static str)> {
    let key_path = data_dir.join(".vault.key");
    if key_path.is_file() {
        let raw = std::fs::read(&key_path)?;
        if let Some(payload) = raw.strip_prefix(b"MODE600:")
            && payload.len() == 32
        {
            let mut key = [0u8; 32];
            key.copy_from_slice(payload);
            return Ok((key, "Local 0600 File"));
        }
    }
    let key_bytes = generate_vault_key();
    let mut fallback = b"MODE600:".to_vec();
    fallback.extend_from_slice(&key_bytes);
    #[cfg(unix)]
    write_key_file_0600(&key_path, &fallback)?;
    #[cfg(not(unix))]
    std::fs::write(&key_path, &fallback)?;
    Ok((key_bytes, "Local 0600 File"))
}

/// Matches a target URL against enabled Core Traffic Control rules.
/// Supports `*.domain.com`, exact `domain.com` (and its subdomains), and `host/path` prefixes.
pub fn match_domain_route<'a>(
    url_str: &str,
    routes: &'a [DomainRouteRule],
) -> Option<&'a DomainRouteRule> {
    let parsed = url::Url::parse(url_str).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    let host_no_www = host.strip_prefix("www.").unwrap_or(&host);
    let host_path = format!("{}{}", host_no_www, parsed.path().to_ascii_lowercase());

    for rule in routes {
        if !rule.enabled {
            continue;
        }
        let pat_raw = rule.pattern.trim().to_ascii_lowercase();
        if pat_raw.is_empty() {
            continue;
        }
        let pat = pat_raw
            .strip_prefix("https://")
            .or_else(|| pat_raw.strip_prefix("http://"))
            .unwrap_or(&pat_raw);
        let pat = pat.strip_prefix("www.").unwrap_or(pat);

        if let Some(wild) = pat.strip_prefix("*.") {
            let clean = wild.trim_end_matches('/');
            if host_no_www == clean || host_no_www.ends_with(&format!(".{clean}")) {
                return Some(rule);
            }
            continue;
        }
        if pat.contains('/') {
            let clean = pat.trim_end_matches('*');
            if host_path.starts_with(clean) {
                return Some(rule);
            }
            continue;
        }
        let clean = pat.split(':').next().unwrap_or(pat);
        if host_no_www == clean || host_no_www.ends_with(&format!(".{clean}")) {
            return Some(rule);
        }
    }
    None
}
