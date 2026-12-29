use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum CoreEngine {
    #[default]
    Chrome,
    Firefox,
}

impl CoreEngine {
    pub fn as_str(&self) -> &'static str {
        match self {
            CoreEngine::Chrome => "chrome",
            CoreEngine::Firefox => "gecko",
        }
    }

    pub fn display_short(&self) -> &'static str {
        match self {
            CoreEngine::Chrome => {
                if cfg!(target_os = "macos") {
                    "webkit"
                } else if cfg!(target_os = "linux") {
                    "webkitgtk"
                } else {
                    "chrome"
                }
            }
            CoreEngine::Firefox => "gecko",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "firefox" | "gecko" => CoreEngine::Firefox,
            _ => CoreEngine::Chrome,
        }
    }

    pub fn toggle(&self) -> Self {
        match self {
            CoreEngine::Chrome => CoreEngine::Firefox,
            CoreEngine::Firefox => CoreEngine::Chrome,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TabSleepState {
    #[default]
    Active,
    Suspended,
    Hibernated,
}

impl TabSleepState {
    pub fn as_str(&self) -> &'static str {
        match self {
            TabSleepState::Active => "active",
            TabSleepState::Suspended => "suspended",
            TabSleepState::Hibernated => "hibernated",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "suspended" => TabSleepState::Suspended,
            "hibernated" => TabSleepState::Hibernated,
            _ => TabSleepState::Active,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum TabGroupKind {
    Essential,
    Pinned,
    #[default]
    Today,
}

impl TabGroupKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            TabGroupKind::Essential => "essential",
            TabGroupKind::Pinned => "pinned",
            TabGroupKind::Today => "today",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "essential" => TabGroupKind::Essential,
            "pinned" => TabGroupKind::Pinned,
            _ => TabGroupKind::Today,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "kebab-case")]
pub enum RamPreset {
    #[default]
    UltraLow,
    Balanced,
    Performance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DockMode {
    #[default]
    Embed,
    Overlay,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Space {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub accent_key: String,
    pub default_engine: CoreEngine,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: String,
    pub space_id: String,
    pub parent_folder_id: Option<String>,
    pub name: String,
    pub color_key: String,
    pub is_collapsed: bool,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteEntry {
    pub id: String,
    pub space_id: String,
    pub tab_id: Option<String>,
    pub title: String,
    pub content: String,
    pub updated_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArchivedTab {
    pub id: String,
    pub space_id: String,
    pub title: String,
    pub url: String,
    pub engine: CoreEngine,
    pub archived_ms: i64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tab {
    pub id: String,
    pub space_id: String,
    pub folder_id: Option<String>,
    pub group_kind: TabGroupKind,
    pub title: String,
    pub url: String,
    pub favicon_url: Option<String>,
    pub engine: CoreEngine,
    pub sleep_state: TabSleepState,
    pub is_playing_audio: bool,
    pub is_pinned_audio: bool,
    pub scroll_y: f64,
    pub last_active_ms: i64,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: String,
    pub url: String,
    pub title: String,
    pub visit_count: i64,
    pub last_visit_ms: i64,
    pub favicon_url: Option<String>,
    pub source_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bookmark {
    pub id: String,
    pub title: String,
    pub url: String,
    pub folder_path: String,
    pub space_id: Option<String>,
    pub created_ms: i64,
    pub source_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultLoginMeta {
    pub id: String,
    pub origin_url: String,
    pub username: String,
    pub created_ms: i64,
    pub source_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VaultLoginSecret {
    pub id: String,
    pub origin_url: String,
    pub username: String,
    pub password: String,
    pub created_ms: i64,
    pub source_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchEngine {
    pub id: String,
    pub name: String,
    pub keyword: String,
    pub url_template: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExtensionEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub browser_engine: String,
    pub source_browser: String,
    pub enabled: bool,
    pub store_url: Option<String>,
    #[serde(default)]
    pub install_path: Option<String>,
    #[serde(default = "default_ext_kind")]
    pub kind: String, // chrome_unpacked | firefox_xpi | userscript | imported
}

fn default_ext_kind() -> String {
    "imported".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub canvas: String,
    pub panel: String,
    pub poster: String,
    pub primary: String,
    pub accent: String,
    pub text: String,
    pub secondary: String,
    pub is_dark: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserScriptExtension {
    pub id: String,
    pub name: String,
    pub match_pattern: String,
    pub js_code: String,
    pub css_code: String,
    pub enabled: bool,
    pub created_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutofillEntry {
    pub id: String,
    pub field_name: String,
    pub value: String,
    pub count: i64,
    pub source_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SitePermission {
    pub id: String,
    pub origin: String,
    pub permission: String,
    pub setting: String,
    pub source_browser: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortableCookie {
    pub name: String,
    pub value: String,
    pub domain: String,
    pub path: String,
    pub expires_unix: Option<i64>,
    pub is_secure: bool,
    pub is_http_only: bool,
    pub same_site: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommandBarResult {
    pub kind: String, // tab | bookmark | history | bang | url
    pub title: String,
    pub subtitle: String,
    pub url: String,
    pub tab_id: Option<String>,
    pub engine: Option<CoreEngine>,
    pub score: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DomainRouteRule {
    pub id: String,
    pub pattern: String,
    pub engine: CoreEngine,
    pub space_id: Option<String>,
    pub enabled: bool,
}

fn default_ram_policy() -> String {
    "default".to_string()
}

fn default_focus_blocked_domains() -> Vec<String> {
    vec![
        "x.com".to_string(),
        "twitter.com".to_string(),
        "reddit.com".to_string(),
        "tiktok.com".to_string(),
        "instagram.com".to_string(),
        "youtube.com".to_string(),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SitePrefs {
    pub host: String,
    pub zoom_pct: u32,
    pub dark_page: bool,
    pub compat_mode: bool,
    pub cookie_reject: bool,
    #[serde(default)]
    pub zapped_selectors: Vec<String>,
    #[serde(default)]
    pub font_override: String,
    #[serde(default)]
    pub page_tint: String,
    #[serde(default)]
    pub custom_css: String,
    #[serde(default = "default_ram_policy")]
    pub ram_policy: String,
}

impl Default for SitePrefs {
    fn default() -> Self {
        Self {
            host: String::new(),
            zoom_pct: 100,
            dark_page: false,
            compat_mode: false,
            cookie_reject: true,
            zapped_selectors: Vec::new(),
            font_override: String::new(),
            page_tint: String::new(),
            custom_css: String::new(),
            ram_policy: default_ram_policy(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotTab {
    pub title: String,
    pub url: String,
    pub engine: CoreEngine,
    pub group_kind: TabGroupKind,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSnapshot {
    pub id: String,
    pub name: String,
    pub space_id: String,
    pub created_ms: i64,
    pub tabs: Vec<SnapshotTab>,
}

fn default_url_bar_location() -> String {
    "topbar".to_string()
}

fn default_true() -> bool {
    true
}

fn default_mcp_port() -> u16 {
    3847
}

fn default_distiller_provider() -> String {
    "offline".to_string()
}

fn default_distiller_endpoint() -> String {
    "http://127.0.0.1:11434/api/chat".to_string()
}

fn default_distiller_model() -> String {
    "llama3.2".to_string()
}

fn default_window_width() -> u32 {
    1280
}

fn default_window_height() -> u32 {
    820
}

fn default_sidebar_width() -> i32 {
    256
}

fn default_zoom_pct() -> u32 {
    100
}

pub const UI_ZOOM_STEPS: &[u32] = &[75, 80, 90, 100, 110, 120, 130, 140, 150];

pub fn default_ui_zoom_pct() -> u32 {
    100
}

pub fn clamp_ui_zoom_pct(pct: u32) -> u32 {
    pct.clamp(75, 150)
}

pub fn step_ui_zoom(cur: u32, delta: i32) -> u32 {
    let clamped = clamp_ui_zoom_pct(cur);
    if delta > 0 {
        UI_ZOOM_STEPS.iter().copied().find(|&s| s > clamped).unwrap_or(150)
    } else if delta < 0 {
        UI_ZOOM_STEPS.iter().rev().copied().find(|&s| s < clamped).unwrap_or(75)
    } else {
        clamped
    }
}

fn default_window_material() -> String {
    "mica".to_string()
}

fn default_startup_behavior() -> String {
    "home".to_string()
}

fn default_autoplay_policy() -> String {
    "allow".to_string()
}

fn default_mailto_handler() -> String {
    "system".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RamSettings {
    pub preset: RamPreset,
    pub soft_sleep_sec: u64,
    pub deep_hibernate_sec: u64,
    pub firefox_idle_teardown_sec: u64,
    pub max_total_ram_mb: u64,
    pub max_awake_tabs: usize,
    pub protect_audio_tabs: bool,
    pub adblock_enabled: bool,
    pub dock_mode: DockMode,
    pub theme: String, // dust-slant | glass-dark | glass-light | night-sky | warm-paper | custom
    #[serde(default = "default_window_material")]
    pub window_material: String, // mica | mica-alt | acrylic | solid
    #[serde(default = "default_ui_zoom_pct")]
    pub ui_zoom_pct: u32, // 75..=150, default 100
    pub default_engine: CoreEngine,
    pub auto_archive_hours: u64, // 0 = off, default 12
    #[serde(default = "default_url_bar_location")]
    pub url_bar_location: String, // topbar | sidebar
    #[serde(default = "default_true")]
    pub cookie_reject_enabled: bool,
    #[serde(default)]
    pub mcp_enabled: bool,
    #[serde(default = "default_mcp_port")]
    pub mcp_port: u16,
    #[serde(default)]
    pub distiller_enabled: bool,
    #[serde(default = "default_distiller_provider")]
    pub distiller_provider: String, // offline | ollama | openai_compat
    #[serde(default = "default_distiller_endpoint")]
    pub distiller_endpoint: String,
    #[serde(default = "default_distiller_model")]
    pub distiller_model: String,
    #[serde(default = "default_window_width")]
    pub window_width: u32,
    #[serde(default = "default_window_height")]
    pub window_height: u32,
    #[serde(default)]
    pub window_x: Option<i32>,
    #[serde(default)]
    pub window_y: Option<i32>,
    #[serde(default)]
    pub window_maximized: bool,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: i32,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default)]
    pub shortcuts: HashMap<String, String>,
    #[serde(default = "default_true")]
    pub auto_heal_enabled: bool,
    #[serde(default = "default_focus_blocked_domains")]
    pub focus_blocked_domains: Vec<String>,
    #[serde(default = "default_startup_behavior")]
    pub startup_behavior: String, // home | restore
    #[serde(default)]
    pub download_dir: String,
    #[serde(default)]
    pub ask_download_location: bool,
    #[serde(default)]
    pub https_first: bool,
    #[serde(default)]
    pub strict_tracking_protection: bool,
    #[serde(default)]
    pub custom_filter_urls: Vec<String>,
    #[serde(default)]
    pub custom_filter_rules: String,
    #[serde(default = "default_true")]
    pub password_offer_save: bool,
    #[serde(default = "default_true")]
    pub password_autofill: bool,
    #[serde(default)]
    pub auto_update_check: bool,
    #[serde(default)]
    pub vault_require_os_auth: bool,
    #[serde(default = "default_zoom_pct")]
    pub default_page_zoom_pct: u32,
    #[serde(default = "default_autoplay_policy")]
    pub autoplay_policy: String, // allow | muted | block
    #[serde(default)]
    pub auto_pip_on_tab_switch: bool,
    #[serde(default)]
    pub external_links_mini: bool,
    #[serde(default = "default_mailto_handler")]
    pub mailto_handler: String, // system | gmail | outlook | fastmail | proton
}

impl Default for RamSettings {
    fn default() -> Self {
        Self {
            preset: RamPreset::UltraLow,
            soft_sleep_sec: 30,
            deep_hibernate_sec: 120,
            firefox_idle_teardown_sec: 45,
            max_total_ram_mb: 550,
            max_awake_tabs: 4,
            protect_audio_tabs: true,
            adblock_enabled: true,
            dock_mode: DockMode::Embed,
            theme: "dust-slant".to_string(),
            window_material: default_window_material(),
            ui_zoom_pct: default_ui_zoom_pct(),
            default_engine: CoreEngine::Chrome,
            auto_archive_hours: 12,
            url_bar_location: default_url_bar_location(),
            cookie_reject_enabled: true,
            mcp_enabled: false,
            mcp_port: default_mcp_port(),
            distiller_enabled: false,
            distiller_provider: default_distiller_provider(),
            distiller_endpoint: default_distiller_endpoint(),
            distiller_model: default_distiller_model(),
            window_width: default_window_width(),
            window_height: default_window_height(),
            window_x: None,
            window_y: None,
            window_maximized: false,
            sidebar_width: default_sidebar_width(),
            sidebar_collapsed: false,
            shortcuts: HashMap::new(),
            auto_heal_enabled: true,
            focus_blocked_domains: default_focus_blocked_domains(),
            startup_behavior: default_startup_behavior(),
            download_dir: String::new(),
            ask_download_location: false,
            https_first: false,
            strict_tracking_protection: false,
            custom_filter_urls: Vec::new(),
            custom_filter_rules: String::new(),
            password_offer_save: true,
            password_autofill: true,
            auto_update_check: false,
            vault_require_os_auth: false,
            default_page_zoom_pct: default_zoom_pct(),
            autoplay_policy: default_autoplay_policy(),
            auto_pip_on_tab_switch: false,
            external_links_mini: false,
            mailto_handler: default_mailto_handler(),
        }
    }
}

impl RamSettings {
    pub fn apply_preset(&mut self, preset: RamPreset) {
        self.preset = preset;
        match preset {
            RamPreset::UltraLow => {
                self.soft_sleep_sec = 30;
                self.deep_hibernate_sec = 120;
                self.firefox_idle_teardown_sec = 45;
                self.max_total_ram_mb = 550;
                self.max_awake_tabs = 4;
            }
            RamPreset::Balanced => {
                self.soft_sleep_sec = 90;
                self.deep_hibernate_sec = 300;
                self.firefox_idle_teardown_sec = 120;
                self.max_total_ram_mb = 900;
                self.max_awake_tabs = 8;
            }
            RamPreset::Performance => {
                self.soft_sleep_sec = 300;
                self.deep_hibernate_sec = 900;
                self.firefox_idle_teardown_sec = 300;
                self.max_total_ram_mb = 1800;
                self.max_awake_tabs = 16;
            }
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct RamSnapshot {
    pub host_ram_mb: f64,
    pub chrome_ram_mb: f64,
    pub firefox_ram_mb: f64,
    pub total_ram_mb: f64,
    pub chrome_process_count: usize,
    pub firefox_process_count: usize,
    pub awake_tabs: usize,
    pub suspended_tabs: usize,
    pub hibernated_tabs: usize,
    pub firefox_running: bool,
    pub blocked_requests: u64,
    pub timestamp_ms: i64,
    #[serde(default = "default_true")]
    pub primary_ram_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitViewState {
    pub active: bool,
    pub primary_tab_id: Option<String>,
    pub secondary_tab_id: Option<String>,
    pub split_ratio: f64,
    #[serde(default)]
    pub sync_scroll: bool,
    #[serde(default)]
    pub link_to_right: bool,
}

impl Default for SplitViewState {
    fn default() -> Self {
        Self {
            active: false,
            primary_tab_id: None,
            secondary_tab_id: None,
            split_ratio: 0.5,
            sync_scroll: false,
            link_to_right: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadEntry {
    pub id: String,
    pub url: String,
    pub filename: String,
    pub path: String,
    pub status: String, // downloading | completed | failed
    pub started_ms: i64,
    /// Verified on-disk size, set only once the file is finalized.
    #[serde(default)]
    pub size_bytes: Option<u64>,
    /// Tab that owns an in-flight engine download (protected from the RAM governor).
    #[serde(default)]
    pub tab_id: Option<String>,
    /// Uncompressed `Content-Length` captured from the response headers, if known. A
    /// finished file of any other size is rejected as truncated.
    #[serde(default)]
    pub expected_bytes: Option<u64>,
}

/// Human-readable size using binary units: `42 B`, `1.5 KB`, `512 KB`, `2.09 MB`, `1.25 GB`.
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if b < MB {
        let kb = b / KB;
        if kb < 10.0 {
            let s = format!("{kb:.1}");
            format!("{} KB", s.strip_suffix(".0").unwrap_or(&s))
        } else {
            format!("{} KB", kb.round() as u64)
        }
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else {
        format!("{:.2} GB", b / GB)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct GeckoSetupStatus {
    pub state: String, // "ready" | "idle" | "checking" | "downloading" | "verifying" | "extracting" | "paused_metered" | "paused_disk" | "offline" | "error" | "removed"
    pub source: String, // "none" | "system" | "managed"
    pub version: Option<String>,
    pub progress_pct: u8, // 0..=100
    pub downloaded_bytes: u64,
    pub download_bytes: Option<u64>,
    pub installed_bytes: Option<u64>,
    pub installed_bytes_exact: bool,
    pub update_pending_version: Option<String>,
    pub error_message: Option<String>,
    pub user_removed: bool,
    pub separate_window_platform: bool,
    pub window_notice_shown: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserSnapshot {
    pub spaces: Vec<Space>,
    pub folders: Vec<Folder>,
    pub tabs: Vec<Tab>,
    pub active_space_id: String,
    pub active_tab_id: Option<String>,
    pub split: SplitViewState,
    pub settings: RamSettings,
    pub ram: RamSnapshot,
    pub firefox_available: bool,
    pub firefox_path: Option<String>,
    pub chrome_available: bool,
    pub can_undo_migration: bool,
    pub os_name: String,
    pub mod_key: String,
    pub adblock_allowlist: Vec<String>,
    pub search_engines: Vec<SearchEngine>,
    pub archived_count: usize,
    pub notes_open: bool,
    pub peek_open: bool,
    pub mini_open: bool,
    pub is_maximized: bool,
    #[serde(default)]
    pub sidebar_mini: bool,
    #[serde(default)]
    pub active_overlay: Option<String>,
    #[serde(default)]
    pub onboarding_completed: bool,
    pub active_folder_color: Option<String>,
    pub custom_themes: Vec<CustomTheme>,
    pub active_custom_theme: Option<CustomTheme>,
    #[serde(default)]
    pub domain_routes: Vec<DomainRouteRule>,
    #[serde(default)]
    pub site_prefs: Vec<SitePrefs>,
    #[serde(default)]
    pub filter_rule_count: usize,
    #[serde(default)]
    pub mcp_running: bool,
    #[serde(default)]
    pub muted_tab_ids: Vec<String>,
    #[serde(default)]
    pub downloads: Vec<DownloadEntry>,
    #[serde(default)]
    pub active_bookmarked: bool,
    #[serde(default)]
    pub ram_peak_mb: f64,
    #[serde(default)]
    pub extensions: Vec<ExtensionEntry>,
    #[serde(default)]
    pub is_private_space: bool,
    #[serde(default)]
    pub is_fullscreen: bool,
    #[serde(default)]
    pub default_browser_registered: bool,
    #[serde(default)]
    pub distiller_has_key: bool,
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: i32,
    #[serde(default)]
    pub site_permissions: Vec<SitePermission>,
    #[serde(default)]
    pub pending_autofill: Option<PendingAutofill>,
    #[serde(default)]
    pub pending_save_login: Option<PendingSaveLoginMeta>,
    #[serde(default)]
    pub parity_report: Option<ParityReport>,
    #[serde(default = "default_zoom_pct")]
    pub active_zoom_pct: u32,
    #[serde(default)]
    pub closed_tabs_count: usize,
    #[serde(default)]
    pub snapshots: Vec<SessionSnapshot>,
    #[serde(default)]
    pub focus_mode: bool,
    #[serde(default)]
    pub pending_auto_heal: Option<PendingAutoHeal>,
    #[serde(default)]
    pub blocked_by_site: HashMap<String, Vec<String>>,
    #[serde(default)]
    pub vault_os_auth_available: bool,
    #[serde(default)]
    pub vault_os_auth_biometry: String,
    #[serde(default)]
    pub failed_tab_ids: Vec<String>,
    #[serde(default)]
    pub gecko_setup: GeckoSetupStatus,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingAutoHeal {
    pub tab_id: String,
    pub host: String,
    pub current_engine: CoreEngine,
    pub target_engine: CoreEngine,
    pub errors: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspacePackBoost {
    pub host: String,
    pub dark_page: bool,
    pub font_override: String,
    pub page_tint: String,
    pub custom_css: String,
    pub zapped_selectors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspacePack {
    pub format: String,
    pub name: String,
    pub exported_at_ms: i64,
    pub space: Space,
    pub folders: Vec<Folder>,
    pub tabs: Vec<SnapshotTab>,
    #[serde(default)]
    pub site_boosts: Vec<WorkspacePackBoost>,
    #[serde(default)]
    pub custom_theme: Option<CustomTheme>,
    #[serde(default)]
    pub search_engines: Vec<SearchEngine>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspacePackSummary {
    pub space_name: String,
    pub tabs: usize,
    pub folders: usize,
    pub boosts: usize,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingAutofill {
    pub tab_id: String,
    pub host: String,
    pub logins: Vec<VaultLoginMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PendingSaveLoginMeta {
    pub tab_id: String,
    pub host: String,
    pub origin_url: String,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParityPaneMetrics {
    pub engine: CoreEngine,
    pub tab_id: String,
    pub title: String,
    pub url: String,
    pub viewport_w: u32,
    pub viewport_h: u32,
    pub scroll_h: u32,
    pub dom_nodes: u32,
    pub images_total: u32,
    pub images_broken: u32,
    pub console_errors: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ParityReport {
    pub timestamp_ms: i64,
    pub chrome: Option<ParityPaneMetrics>,
    pub firefox: Option<ParityPaneMetrics>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PortableBundleSummary {
    pub spaces: usize,
    pub folders: usize,
    pub bookmarks: usize,
    pub notes: usize,
    pub domain_routes: usize,
    pub search_engines: usize,
    pub custom_themes: usize,
    pub user_scripts: usize,
    pub vault_logins: usize,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortableBundlePayload {
    pub version: u32,
    pub exported_at_ms: i64,
    pub settings: RamSettings,
    pub spaces: Vec<Space>,
    pub folders: Vec<Folder>,
    pub bookmarks: Vec<Bookmark>,
    pub notes: Vec<NoteEntry>,
    pub domain_routes: Vec<DomainRouteRule>,
    pub search_engines: Vec<SearchEngine>,
    pub site_prefs: Vec<SitePrefs>,
    pub custom_themes: Vec<CustomTheme>,
    pub user_scripts: Vec<UserScriptExtension>,
    pub adblock_allowlist: Vec<String>,
    #[serde(default)]
    pub vault_logins: Vec<VaultLoginSecret>,
    #[serde(default)]
    pub session_snapshots: Vec<SessionSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedBrowserProfile {
    pub id: String,
    pub browser_name: String,
    pub engine_family: String, // chromium | firefox | safari | arc
    pub profile_name: String,
    pub profile_path: String,
    pub user_data_root: String,
    pub is_running: bool,
    pub has_bookmarks: bool,
    pub has_history: bool,
    pub has_cookies: bool,
    pub has_passwords: bool,
    pub has_open_tabs: bool,
    pub has_extensions: bool,
    pub has_autofill: bool,
    pub has_search_engines: bool,
    pub has_permissions: bool,
    pub has_arc_sidebar: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct MigrationCounts {
    pub spaces: usize,
    pub folders: usize,
    pub bookmarks: usize,
    pub history: usize,
    pub open_tabs: usize,
    pub cookies: usize,
    pub cookies_app_bound_skipped: usize,
    pub passwords: usize,
    pub passwords_app_bound_skipped: usize,
    pub autofill: usize,
    pub search_engines: usize,
    pub extensions: usize,
    pub permissions: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationPreview {
    pub profile_id: String,
    pub browser_name: String,
    pub profile_path: String,
    pub counts: MigrationCounts,
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationOptions {
    pub profile_path: String,
    pub browser_name: String,
    pub engine_family: String,
    pub user_data_root: Option<String>,
    pub import_spaces_and_bookmarks: bool,
    pub import_history: bool,
    pub import_open_tabs: bool,
    pub import_cookies: bool,
    pub import_passwords: bool,
    pub import_autofill: bool,
    pub import_search_engines: bool,
    pub import_extensions: bool,
    pub import_permissions: bool,
    pub copy_firefox_profile_data: bool,
}

impl Default for MigrationOptions {
    fn default() -> Self {
        Self {
            profile_path: String::new(),
            browser_name: "Custom".to_string(),
            engine_family: "chromium".to_string(),
            user_data_root: None,
            import_spaces_and_bookmarks: true,
            import_history: true,
            import_open_tabs: true,
            import_cookies: true,
            import_passwords: true,
            import_autofill: true,
            import_search_engines: true,
            import_extensions: true,
            import_permissions: true,
            copy_firefox_profile_data: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MigrationResult {
    pub success: bool,
    pub imported: MigrationCounts,
    pub warnings: Vec<String>,
    pub backup_created: bool,
    pub exported_cookies_for_cores: Vec<PortableCookie>,
    pub notes: HashMap<String, String>,
}
