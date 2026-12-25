pub mod chromium;
pub mod crypto;
pub mod detector;
pub mod firefox;
pub mod mozlz4;
pub mod safari;
pub mod shadow_copy;
pub mod universal;

use crate::db::VelaDatabase;
use crate::models::*;
use detector::BrowserDetector;
use std::collections::HashMap;
use std::path::Path;

pub struct MigrationOrchestrator;

impl MigrationOrchestrator {
    pub fn detect_profiles() -> Vec<DetectedBrowserProfile> {
        BrowserDetector::detect_all()
    }

    pub fn detect_custom_profile(path: &Path) -> Option<DetectedBrowserProfile> {
        BrowserDetector::detect_custom(path)
    }

    pub fn preview(profile: &DetectedBrowserProfile) -> MigrationPreview {
        let opts = MigrationOptions {
            profile_path: profile.profile_path.clone(),
            browser_name: profile.browser_name.clone(),
            engine_family: profile.engine_family.clone(),
            user_data_root: Some(profile.user_data_root.clone()),
            ..Default::default()
        };
        let mut counts = MigrationCounts::default();
        let warnings;
        let path = Path::new(&profile.profile_path);
        let root = Path::new(&profile.user_data_root);

        match profile.engine_family.as_str() {
            "firefox" => {
                let ex = firefox::extract_firefox(path, &profile.browser_name, &opts);
                counts.bookmarks = ex.bookmarks.len();
                counts.history = ex.history.len();
                counts.open_tabs = ex.open_tabs.len();
                counts.cookies = ex.cookies.len();
                counts.passwords = ex.passwords.len();
                counts.autofill = ex.autofill.len();
                counts.search_engines = ex.search_engines.len();
                counts.extensions = ex.extensions.len();
                counts.permissions = ex.permissions.len();
                warnings = ex.warnings;
            }
            "safari" => {
                let ex = safari::extract_safari(path, &opts);
                counts.bookmarks = ex.bookmarks.len();
                counts.history = ex.history.len();
                warnings = ex.warnings;
            }
            _ => {
                let ex = chromium::extract_chromium(path, root, &profile.browser_name, &opts);
                counts.spaces = ex.spaces.len();
                counts.folders = ex.folders.len();
                counts.bookmarks = ex.bookmarks.len();
                counts.history = ex.history.len();
                counts.open_tabs = ex.open_tabs.len();
                counts.cookies = ex.cookies.len();
                counts.cookies_app_bound_skipped = ex.cookies_app_bound_skipped;
                counts.passwords = ex.passwords.len();
                counts.passwords_app_bound_skipped = ex.passwords_app_bound_skipped;
                counts.autofill = ex.autofill.len();
                counts.search_engines = ex.search_engines.len();
                counts.extensions = ex.extensions.len();
                counts.permissions = ex.permissions.len();
                warnings = ex.warnings;
            }
        }

        MigrationPreview {
            profile_id: profile.id.clone(),
            browser_name: profile.browser_name.clone(),
            profile_path: profile.profile_path.clone(),
            counts,
            warnings,
        }
    }

    pub fn import_profile(
        db: &VelaDatabase,
        opts: &MigrationOptions,
        vela_firefox_profile: Option<&Path>,
    ) -> MigrationResult {
        let mut imported = MigrationCounts::default();
        let warnings;
        let mut exported_cookies = Vec::new();
        let mut notes = HashMap::new();

        let backup_created = db.create_migration_backup().is_ok();
        let path = Path::new(&opts.profile_path);
        let root = opts
            .user_data_root
            .as_deref()
            .map(Path::new)
            .unwrap_or_else(|| path.parent().unwrap_or(path));

        match opts.engine_family.as_str() {
            "firefox" => {
                let ex = firefox::extract_firefox(path, &opts.browser_name, opts);
                imported.bookmarks = db.insert_bookmarks_bulk(&ex.bookmarks).unwrap_or(0);
                imported.history = db.insert_history_bulk(&ex.history).unwrap_or(0);
                for t in &ex.open_tabs {
                    if db.upsert_tab(t).is_ok() {
                        imported.open_tabs += 1;
                    }
                }
                for c in &ex.cookies {
                    if db.save_cookie_portable(c).is_ok() {
                        imported.cookies += 1;
                    }
                }
                exported_cookies = ex.cookies;
                for l in &ex.passwords {
                    if db.save_vault_login(l).is_ok() {
                        imported.passwords += 1;
                    }
                }
                for a in &ex.autofill {
                    if db.insert_autofill(a).is_ok() {
                        imported.autofill += 1;
                    }
                }
                for s in &ex.search_engines {
                    if db.upsert_search_engine(s).is_ok() {
                        imported.search_engines += 1;
                    }
                }
                for ext in &ex.extensions {
                    if db.upsert_extension(ext).is_ok() {
                        imported.extensions += 1;
                    }
                }
                for p in &ex.permissions {
                    if db.insert_permission(p).is_ok() {
                        imported.permissions += 1;
                    }
                }
                if opts.copy_firefox_profile_data
                    && let Some(ff_dst) = vela_firefox_profile
                {
                    let copied = firefox::copy_firefox_extensions(path, ff_dst);
                    if copied > 0 {
                        notes.insert("firefox_xpi_copied".to_string(), copied.to_string());
                    }
                }
                warnings = ex.warnings;
            }
            "safari" => {
                let ex = safari::extract_safari(path, opts);
                imported.bookmarks = db.insert_bookmarks_bulk(&ex.bookmarks).unwrap_or(0);
                imported.history = db.insert_history_bulk(&ex.history).unwrap_or(0);
                warnings = ex.warnings;
            }
            _ => {
                let ex = chromium::extract_chromium(path, root, &opts.browser_name, opts);
                for sp in &ex.spaces {
                    if db.upsert_space(sp).is_ok() {
                        imported.spaces += 1;
                    }
                }
                for fld in &ex.folders {
                    if db.upsert_folder(fld).is_ok() {
                        imported.folders += 1;
                    }
                }
                imported.bookmarks = db.insert_bookmarks_bulk(&ex.bookmarks).unwrap_or(0);
                imported.history = db.insert_history_bulk(&ex.history).unwrap_or(0);
                for t in &ex.open_tabs {
                    if db.upsert_tab(t).is_ok() {
                        imported.open_tabs += 1;
                    }
                }
                for c in &ex.cookies {
                    if db.save_cookie_portable(c).is_ok() {
                        imported.cookies += 1;
                    }
                }
                exported_cookies = ex.cookies;
                imported.cookies_app_bound_skipped = ex.cookies_app_bound_skipped;
                for l in &ex.passwords {
                    if db.save_vault_login(l).is_ok() {
                        imported.passwords += 1;
                    }
                }
                imported.passwords_app_bound_skipped = ex.passwords_app_bound_skipped;
                for a in &ex.autofill {
                    if db.insert_autofill(a).is_ok() {
                        imported.autofill += 1;
                    }
                }
                for s in &ex.search_engines {
                    if db.upsert_search_engine(s).is_ok() {
                        imported.search_engines += 1;
                    }
                }
                for ext in &ex.extensions {
                    if db.upsert_extension(ext).is_ok() {
                        imported.extensions += 1;
                    }
                }
                for p in &ex.permissions {
                    if db.insert_permission(p).is_ok() {
                        imported.permissions += 1;
                    }
                }
                warnings = ex.warnings;
            }
        }

        MigrationResult {
            success: true,
            imported,
            warnings,
            backup_created,
            exported_cookies_for_cores: exported_cookies,
            notes,
        }
    }

    pub fn import_universal_file(db: &VelaDatabase, file_path: &Path, kind: &str) -> MigrationResult {
        let mut imported = MigrationCounts::default();
        let mut warnings = Vec::new();
        let mut exported_cookies = Vec::new();
        let backup_created = db.create_migration_backup().is_ok();

        let Ok(content) = std::fs::read_to_string(file_path) else {
            return MigrationResult {
                success: false,
                imported,
                warnings: vec![format!("Could not read file: {}", file_path.display())],
                backup_created,
                exported_cookies_for_cores: exported_cookies,
                notes: HashMap::new(),
            };
        };

        match kind {
            "bookmarks_html" => {
                let items = universal::parse_bookmarks_html(&content, "bookmarks.html");
                imported.bookmarks = db.insert_bookmarks_bulk(&items).unwrap_or(0);
            }
            "passwords_csv" => {
                let items = universal::parse_passwords_csv(&content, "passwords.csv");
                for l in &items {
                    if db.save_vault_login(l).is_ok() {
                        imported.passwords += 1;
                    }
                }
            }
            "cookies_txt" => {
                let items = universal::parse_cookies_txt(&content);
                for c in &items {
                    if db.save_cookie_portable(c).is_ok() {
                        imported.cookies += 1;
                    }
                }
                exported_cookies = items;
            }
            _ => warnings.push(format!("Unknown universal import kind: {kind}")),
        }

        MigrationResult {
            success: warnings.is_empty(),
            imported,
            warnings,
            backup_created,
            exported_cookies_for_cores: exported_cookies,
            notes: HashMap::new(),
        }
    }
}
