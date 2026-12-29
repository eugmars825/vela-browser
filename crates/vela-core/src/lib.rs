pub mod adblock;
pub mod bidi;
pub mod cdp;
pub mod db;
pub mod distiller;
pub mod downloads;
pub mod extensions;
pub mod gecko;
pub mod login_guard;
pub mod migration;
pub mod models;
pub mod ram;
pub mod updater;
pub mod webview2_probe;

pub use adblock::{TrackerBlocker, is_committable_main_frame_url};
pub use bidi::FirefoxBiDiClient;
pub use cdp::CdpChromeClient;
pub use db::VelaDatabase;
pub use distiller::distill_text_offline;
pub use downloads::{
    FinalizedDownload, active_download_tab_ids, finalize_staged_download,
    next_available_download_path, parse_expected_content_length, staging_path_for, trim_download_history,
};
pub use gecko::{GeckoProfileManager, detect_chromium_binary, detect_firefox_binary};
pub use login_guard::{LoginOutcomeObservation, LoginOutcomeVerdict, evaluate_login_outcome};
pub use migration::MigrationOrchestrator;
pub use models::*;
pub use ram::{ProcessMemoryInspector, RamGovernor, RamGovernorAction};
pub use webview2_probe::{
    is_healthy_webview2_dir, parse_dotted_version, select_healthy_webview2_folder,
};
