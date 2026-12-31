pub mod adblock;
pub mod bidi;
pub mod cdp;
pub mod db;
pub mod distiller;
pub mod downloads;
pub mod extensions;
pub mod gecko;
pub mod gecko_pgp;
pub mod gecko_setup;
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
pub use gecko::{
    GeckoProfileManager, detect_chromium_binary, detect_firefox_binary,
    detect_managed_firefox_binary, detect_system_firefox_binary, read_firefox_version,
};
pub use gecko_pgp::{
    MOZILLA_PINNED_FINGERPRINT, VerifiedPgpInfo, parse_sha256sums_entry,
    verify_sha256sums_signature,
};
pub use gecko_setup::{
    GeckoMeta, GeckoPaths, GeckoSetupManager, discover_latest_firefox,
    is_metered_network, is_valid_firefox_major, remove_managed_gecko,
    separate_window_platform,
};
pub use login_guard::{LoginOutcomeObservation, LoginOutcomeVerdict, evaluate_login_outcome};
pub use migration::MigrationOrchestrator;
pub use models::*;
pub use ram::{ProcessMemoryInspector, RamGovernor, RamGovernorAction};
pub use updater::{
    UpdateCheckResult, UpdateInstallState, UpdateLaunchOutcome, check_latest_release,
    current_app_bundle_path, download_and_verify_update, parse_github_release_json,
    parse_github_release_json_for_os, parse_release_sha256sums, stage_and_launch_update,
    validate_release_download_url, verify_file_sha256,
};
pub use webview2_probe::{
    is_healthy_webview2_dir, parse_dotted_version, select_healthy_webview2_folder,
};
