use chrono::Utc;
use futures_util::{SinkExt, StreamExt};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;
use tokio::net::TcpListener;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;
use vela_core::migration::crypto::{DecryptOutcome, decrypt_chromium_value};
use vela_core::migration::mozlz4::{compress_mozlz4_literal, decompress_mozlz4};
use vela_core::migration::universal::{
    parse_bookmarks_html, parse_cookies_txt, parse_passwords_csv,
};
use vela_core::models::*;
use vela_core::{
    CdpChromeClient, FirefoxBiDiClient, MigrationOrchestrator, RamGovernor, RamGovernorAction,
    TrackerBlocker, VelaDatabase,
};

struct TempDir(PathBuf);
impl TempDir {
    fn new(tag: &str) -> Self {
        let p = std::env::temp_dir().join(format!("vela-test-{tag}-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn path(&self) -> &std::path::Path {
        &self.0
    }
}
impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn db_crud_frecency_vault_and_undo() {
    let dir = TempDir::new("db");
    let db = VelaDatabase::open(dir.path()).unwrap();
    assert!(db.list_spaces().unwrap().len() >= 3);

    // Vault encrypt/decrypt round-trip
    let secret = VaultLoginSecret {
        id: "login-1".into(),
        origin_url: "https://example.com".into(),
        username: "alice@example.com".into(),
        password: "super-secret-value-42".into(),
        created_ms: Utc::now().timestamp_millis(),
        source_browser: Some("Chrome".into()),
    };
    db.save_vault_login(&secret).unwrap();
    let meta = db.list_vault_meta().unwrap();
    assert_eq!(meta.len(), 1);
    assert_eq!(
        db.reveal_vault_password("login-1").unwrap().as_deref(),
        Some("super-secret-value-42")
    );

    // Ensure plaintext is NOT stored on disk in DB file
    let raw_db = std::fs::read(db.db_path()).unwrap();
    let needle = b"super-secret-value-42";
    assert!(!raw_db.windows(needle.len()).any(|w| w == needle));

    // Pre-migration backup & undo rollback
    db.create_migration_backup().unwrap();
    assert!(db.has_migration_backup());
    db.save_vault_login(&VaultLoginSecret {
        id: "login-2".into(),
        origin_url: "https://second.example".into(),
        username: "bob".into(),
        password: "pw2".into(),
        created_ms: Utc::now().timestamp_millis(),
        source_browser: None,
    })
    .unwrap();
    assert_eq!(db.list_vault_meta().unwrap().len(), 2);
    drop(db);

    let restored = VelaDatabase::restore_migration_backup(dir.path()).unwrap();
    assert_eq!(restored.list_vault_meta().unwrap().len(), 1);

    // Frecency command bar search + bangs
    let tabs = restored.list_tabs().unwrap();
    let res = restored.search_command_bar("@gh rust", &tabs).unwrap();
    assert!(res.iter().any(|r| r.kind == "bang" && r.url.contains("github.com/search?q=rust")));
}

#[test]
fn tracker_blocker_blocks_subdomains_and_respects_allowlist() {
    let blocker = TrackerBlocker::new(true);
    assert!(blocker.should_block("https://ads.doubleclick.net/pixel.gif", None));
    assert!(blocker.should_block("https://www.google-analytics.com/g/collect", None));
    assert!(!blocker.should_block("https://example.org/app.js", None));
    assert_eq!(blocker.blocked_count(), 2);

    blocker.toggle_allowlist("example.com");
    assert!(!blocker.should_block(
        "https://ads.doubleclick.net/pixel.gif",
        Some("https://sub.example.com/page")
    ));
}

#[test]
fn ram_governor_4_tiers_audio_protection_and_firefox_teardown() {
    let now = 1_000_000_000i64;
    let settings = RamSettings::default(); // ultra-low: soft=30s, deep=120s, ff_idle=45s, max_awake=4
    let tabs = vec![
        Tab {
            id: "active".into(),
            space_id: "s".into(),
            folder_id: None,
            group_kind: TabGroupKind::Today,
            title: "Active".into(),
            url: "https://a.test".into(),
            favicon_url: None,
            engine: CoreEngine::Chrome,
            sleep_state: TabSleepState::Active,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: now,
            sort_order: 0,
        },
        Tab {
            id: "audio".into(),
            space_id: "s".into(),
            folder_id: None,
            group_kind: TabGroupKind::Today,
            title: "Music".into(),
            url: "https://m.test".into(),
            favicon_url: None,
            engine: CoreEngine::Chrome,
            sleep_state: TabSleepState::Active,
            is_playing_audio: true,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: now - 300_000,
            sort_order: 1,
        },
        Tab {
            id: "soft".into(),
            space_id: "s".into(),
            folder_id: None,
            group_kind: TabGroupKind::Today,
            title: "Soft".into(),
            url: "https://s.test".into(),
            favicon_url: None,
            engine: CoreEngine::Chrome,
            sleep_state: TabSleepState::Active,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: now - 45_000,
            sort_order: 2,
        },
        Tab {
            id: "deep".into(),
            space_id: "s".into(),
            folder_id: None,
            group_kind: TabGroupKind::Today,
            title: "Deep".into(),
            url: "https://d.test".into(),
            favicon_url: None,
            engine: CoreEngine::Firefox,
            sleep_state: TabSleepState::Suspended,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: now - 200_000,
            sort_order: 3,
        },
    ];
    let active: HashSet<String> = ["active".to_string()].into_iter().collect();
    let ram = RamSnapshot {
        firefox_running: true,
        total_ram_mb: 320.0,
        ..Default::default()
    };
    let actions = RamGovernor::evaluate(&tabs, &active, &settings, &ram, Some(now - 60_000), now);

    assert!(actions.contains(&RamGovernorAction::LowMemoryTarget { tab_id: "audio".into() }));
    assert!(!actions.contains(&RamGovernorAction::SoftSuspend { tab_id: "audio".into() }));
    assert!(!actions.contains(&RamGovernorAction::DeepHibernate { tab_id: "audio".into() }));
    assert!(actions.contains(&RamGovernorAction::SoftSuspend { tab_id: "soft".into() }));
    assert!(actions.contains(&RamGovernorAction::DeepHibernate { tab_id: "deep".into() }));
    assert!(actions.contains(&RamGovernorAction::TeardownFirefoxCore));
}

#[test]
fn mozlz4_round_trip_and_invalid_header() {
    let payload = br#"{"windows":[{"tabs":[{"index":1,"entries":[{"url":"https://example.org","title":"Example"}]}]}]}"#;
    let compressed = compress_mozlz4_literal(payload);
    let out = decompress_mozlz4(&compressed).unwrap();
    assert_eq!(out, payload);
    assert!(decompress_mozlz4(b"BADHDR000000").is_err());
}

#[test]
fn chromium_crypto_v20_honest_detection_and_v10_roundtrip() {
    assert_eq!(
        decrypt_chromium_value(b"v20encryptedpayload", None),
        DecryptOutcome::AppBoundV20
    );

    // AES-256-GCM v10 round-trip
    use aes_gcm::{Aes256Gcm, Key, Nonce, aead::{Aead, KeyInit}};
    let key = [7u8; 32];
    let nonce = [3u8; 12];
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(&key));
    let ct = cipher.encrypt(Nonce::from_slice(&nonce), b"cookie_val_99".as_ref()).unwrap();
    let mut blob = b"v10".to_vec();
    blob.extend_from_slice(&nonce);
    blob.extend_from_slice(&ct);
    assert_eq!(
        decrypt_chromium_value(&blob, Some(&key)),
        DecryptOutcome::Plain("cookie_val_99".into())
    );
}

#[test]
fn universal_parsers_bookmarks_passwords_and_cookies() {
    let bm_html = r#"<DL><p>
      <DT><H3>Work</H3><DL><p>
        <DT><A HREF="https://docs.rs/">Docs.rs</A>
      </DL><p>
    </DL><p>"#;
    let bms = parse_bookmarks_html(bm_html, "Test");
    assert_eq!(bms.len(), 1);
    assert_eq!(bms[0].folder_path, "Work");
    assert_eq!(bms[0].title, "Docs.rs");

    let csv = "name,url,username,password\nGitHub,https://github.com,user1,\"p@ss,word\"\n";
    let pws = parse_passwords_csv(csv, "Test");
    assert_eq!(pws.len(), 1);
    assert_eq!(pws[0].password, "p@ss,word");

    let cookies = parse_cookies_txt(
        "# Netscape HTTP Cookie File\n#HttpOnly_.example.com\tTRUE\t/\tTRUE\t1999999999\tsid\tabc123\n",
    );
    assert_eq!(cookies.len(), 1);
    assert!(cookies[0].is_http_only);
    assert!(cookies[0].is_secure);
    assert_eq!(cookies[0].value, "abc123");
}

#[test]
fn migration_arc_firefox_safari_and_undo() {
    let dir = TempDir::new("mig");
    let db = VelaDatabase::open(dir.path().join("vela").as_path()).unwrap();

    // 1. Mock Arc StorableSidebar.json + Chromium Bookmarks + History + Extensions
    let arc_root = dir.path().join("arc");
    let arc_prof = arc_root.join("Default");
    std::fs::create_dir_all(arc_prof.join("Extensions/ext123/1.0")).unwrap();
    std::fs::write(
        arc_prof.join("Extensions/ext123/1.0/manifest.json"),
        r#"{"name":"uBlock Test","version":"1.0"}"#,
    )
    .unwrap();
    std::fs::write(
        arc_root.join("StorableSidebar.json"),
        json!({
            "sidebar": {
                "containers": [{
                    "spaces": ["sp1", {"id": "sp1", "title": "Arc Work", "containerIDs": ["pinned", "root-pin"]}],
                    "items": [
                        "root-pin", {"id": "root-pin", "childrenIds": ["t1"]},
                        "t1", {"id": "t1", "title": "Rust Book", "data": {"tab": {"savedURL": "https://doc.rust-lang.org/book/"}}}
                    ]
                }]
            }
        })
        .to_string(),
    )
    .unwrap();
    let conn = Connection::open(arc_prof.join("History")).unwrap();
    conn.execute("CREATE TABLE urls(url TEXT, title TEXT, visit_count INTEGER, last_visit_time INTEGER)", []).unwrap();
    conn.execute("INSERT INTO urls VALUES('https://rust-lang.org','Rust',5,13380000000000000)", []).unwrap();
    drop(conn);

    let arc_det = MigrationOrchestrator::detect_custom_profile(&arc_prof).unwrap();
    assert_eq!(arc_det.browser_name, "Arc");
    let preview = MigrationOrchestrator::preview(&arc_det);
    assert_eq!(preview.counts.spaces, 1);
    assert_eq!(preview.counts.bookmarks, 1);
    assert_eq!(preview.counts.history, 1);
    assert_eq!(preview.counts.extensions, 1);

    let res = MigrationOrchestrator::import_profile(
        &db,
        &MigrationOptions {
            profile_path: arc_det.profile_path.clone(),
            browser_name: "Arc".into(),
            engine_family: "arc".into(),
            user_data_root: Some(arc_det.user_data_root.clone()),
            ..Default::default()
        },
        None,
    );
    assert!(res.success);
    assert_eq!(res.imported.spaces, 1);
    assert_eq!(res.imported.open_tabs, 1);
    assert!(db.list_spaces().unwrap().iter().any(|s| s.name == "Arc Work"));

    // 2. Mock Firefox profile (places.sqlite, cookies.sqlite, recovery.jsonlz4, permissions.sqlite)
    let ff_prof = dir.path().join("ff");
    std::fs::create_dir_all(ff_prof.join("sessionstore-backups")).unwrap();
    let fconn = Connection::open(ff_prof.join("places.sqlite")).unwrap();
    fconn.execute("CREATE TABLE moz_places(id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, last_visit_date INTEGER, hidden INTEGER)", []).unwrap();
    fconn.execute("CREATE TABLE moz_bookmarks(id INTEGER PRIMARY KEY, type INTEGER, fk INTEGER, parent INTEGER, title TEXT, dateAdded INTEGER)", []).unwrap();
    fconn.execute("INSERT INTO moz_places VALUES(1,'https://mozilla.org','Mozilla',9,1700000000000000,0)", []).unwrap();
    fconn.execute("INSERT INTO moz_bookmarks VALUES(10,1,1,0,'Mozilla Home',1700000000000000)", []).unwrap();
    drop(fconn);
    let cconn = Connection::open(ff_prof.join("cookies.sqlite")).unwrap();
    cconn.execute("CREATE TABLE moz_cookies(name TEXT, value TEXT, host TEXT, path TEXT, expiry INTEGER, isSecure INTEGER, isHttpOnly INTEGER, sameSite INTEGER)", []).unwrap();
    cconn.execute("INSERT INTO moz_cookies VALUES('pref','dark','.mozilla.org','/',1900000000,1,0,1)", []).unwrap();
    drop(cconn);
    let sess = br#"{"windows":[{"tabs":[{"index":1,"entries":[{"url":"https://addons.mozilla.org","title":"AMO"}]}]}]}"#;
    std::fs::write(
        ff_prof.join("sessionstore-backups/recovery.jsonlz4"),
        compress_mozlz4_literal(sess),
    )
    .unwrap();
    let ff_det = MigrationOrchestrator::detect_custom_profile(&ff_prof).unwrap();
    let ff_res = MigrationOrchestrator::import_profile(
        &db,
        &MigrationOptions {
            profile_path: ff_det.profile_path,
            browser_name: "Firefox".into(),
            engine_family: "firefox".into(),
            ..Default::default()
        },
        None,
    );
    assert_eq!(ff_res.imported.bookmarks, 1);
    assert_eq!(ff_res.imported.cookies, 1);
    assert_eq!(ff_res.imported.open_tabs, 1);

    // 3. Mock Safari Bookmarks.plist
    let saf = dir.path().join("safari");
    std::fs::create_dir_all(&saf).unwrap();
    let plist_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>WebBookmarkType</key><string>WebBookmarkTypeList</string>
  <key>Title</key><string>Reading</string>
  <key>Children</key><array><dict>
    <key>WebBookmarkType</key><string>WebBookmarkTypeLeaf</string>
    <key>URLString</key><string>https://webkit.org/</string>
    <key>URIDictionary</key><dict><key>title</key><string>WebKit</string></dict>
  </dict></array>
</dict></plist>"#;
    std::fs::write(saf.join("Bookmarks.plist"), plist_xml).unwrap();
    let saf_det = MigrationOrchestrator::detect_custom_profile(&saf).unwrap();
    let saf_prev = MigrationOrchestrator::preview(&saf_det);
    assert_eq!(saf_prev.counts.bookmarks, 1);
}

#[tokio::test]
async fn bidi_and_cdp_mock_websocket_framing() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let srv = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let v: Value = serde_json::from_str(&txt).unwrap();
            let id = v["id"].as_u64().unwrap();
            let method = v["method"].as_str().unwrap_or("");
            let result = match method {
                "browsingContext.create" => json!({"context": "ctx-42"}),
                "browsingContext.navigate" => json!({"url": v["params"]["url"]}),
                "Target.createTarget" => json!({"targetId": "tgt-99"}),
                _ => json!({}),
            };
            let reply = json!({"id": id, "type": "success", "result": result});
            let _ = ws.send(Message::Text(reply.to_string().into())).await;
        }
    });

    let ws_url = format!("ws://127.0.0.1:{port}/session");
    let (bidi, _rx) = FirefoxBiDiClient::connect(&ws_url).await.unwrap();
    bidi.session_new().await.unwrap();
    assert_eq!(bidi.create_context().await.unwrap(), "ctx-42");
    assert_eq!(
        bidi.navigate("ctx-42", "https://example.com/", "interactive").await.unwrap(),
        "https://example.com/"
    );
    drop(bidi);
    srv.abort();

    // Quick CDP mock check
    let listener2 = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port2 = listener2.local_addr().unwrap().port();
    let srv2 = tokio::spawn(async move {
        let (stream, _) = listener2.accept().await.unwrap();
        let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
        while let Some(Ok(Message::Text(txt))) = ws.next().await {
            let v: Value = serde_json::from_str(&txt).unwrap();
            let id = v["id"].as_u64().unwrap();
            let reply = json!({"id": id, "result": {"targetId": "tgt-99"}});
            let _ = ws.send(Message::Text(reply.to_string().into())).await;
        }
    });
    let cdp = CdpChromeClient::connect(&format!("ws://127.0.0.1:{port2}")).await.unwrap();
    assert_eq!(cdp.create_target("https://example.com").await.unwrap(), "tgt-99");
    drop(cdp);
    srv2.abort();
}

#[test]
fn notes_are_encrypted_at_rest_and_round_trip() {
    let dir = TempDir::new("notes");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let note = NoteEntry {
        id: "note-1".into(),
        space_id: "space-personal".into(),
        tab_id: None,
        title: "Scratch".into(),
        content: "- [ ] Secret checklist token 94827".into(),
        updated_ms: Utc::now().timestamp_millis(),
    };
    db.upsert_note(&note).unwrap();
    let list = db.list_notes("space-personal").unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].content, "- [ ] Secret checklist token 94827");

    let raw_db = std::fs::read(db.db_path()).unwrap();
    let needle = b"Secret checklist token 94827";
    assert!(!raw_db.windows(needle.len()).any(|w| w == needle));

    db.delete_note("note-1").unwrap();
    assert!(db.list_notes("space-personal").unwrap().is_empty());
}

#[test]
fn nested_folders_and_color_keys_crud() {
    let dir = TempDir::new("folders");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let root = Folder {
        id: "fld-root".into(),
        space_id: "space-personal".into(),
        parent_folder_id: None,
        name: "Parent".into(),
        color_key: "coral".into(),
        is_collapsed: false,
        sort_order: 10,
    };
    let child = Folder {
        id: "fld-child".into(),
        space_id: "space-personal".into(),
        parent_folder_id: Some("fld-root".into()),
        name: "Child".into(),
        color_key: "sky".into(),
        is_collapsed: false,
        sort_order: 11,
    };
    db.upsert_folder(&root).unwrap();
    db.upsert_folder(&child).unwrap();
    db.update_folder_color("fld-root", "butter").unwrap();
    db.rename_folder("fld-root", "Renamed Parent").unwrap();

    let all = db.list_folders().unwrap();
    let r = all.iter().find(|f| f.id == "fld-root").unwrap();
    assert_eq!(r.name, "Renamed Parent");
    assert_eq!(r.color_key, "butter");

    db.delete_folder("fld-root").unwrap();
    let after = db.list_folders().unwrap();
    assert!(!after.iter().any(|f| f.id == "fld-root"));
    let c = after.iter().find(|f| f.id == "fld-child").unwrap();
    assert_eq!(c.parent_folder_id, None);
}

#[test]
fn auto_archive_stale_today_tabs_and_restore() {
    let dir = TempDir::new("archive");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let now = Utc::now().timestamp_millis();
    let stale_ms = now - 13 * 3_600_000;

    let stale_today = Tab {
        id: "t-stale".into(),
        space_id: "space-personal".into(),
        folder_id: None,
        group_kind: TabGroupKind::Today,
        title: "Old Article".into(),
        url: "https://example.org/old".into(),
        favicon_url: None,
        engine: CoreEngine::Chrome,
        sleep_state: TabSleepState::Hibernated,
        is_playing_audio: false,
        is_pinned_audio: false,
        scroll_y: 0.0,
        last_active_ms: stale_ms,
        sort_order: 50,
    };
    let stale_pinned = Tab {
        id: "t-pinned".into(),
        group_kind: TabGroupKind::Pinned,
        url: "https://example.org/pin".into(),
        title: "Pinned Safe".into(),
        ..stale_today.clone()
    };
    let fresh_today = Tab {
        id: "t-fresh".into(),
        url: "https://example.org/fresh".into(),
        title: "Fresh".into(),
        last_active_ms: now - 30_000,
        ..stale_today.clone()
    };
    db.upsert_tab(&stale_today).unwrap();
    db.upsert_tab(&stale_pinned).unwrap();
    db.upsert_tab(&fresh_today).unwrap();

    let archived = db.archive_stale_today_tabs(now, 12).unwrap();
    assert_eq!(archived.len(), 1);
    assert_eq!(archived[0].url, "https://example.org/old");
    assert_eq!(db.archived_count().unwrap(), 1);

    let tabs_after = db.list_tabs().unwrap();
    assert!(!tabs_after.iter().any(|t| t.id == "t-stale"));
    assert!(tabs_after.iter().any(|t| t.id == "t-pinned"));
    assert!(tabs_after.iter().any(|t| t.id == "t-fresh"));

    let restored = db.restore_archived_tab(&archived[0].id).unwrap().unwrap();
    assert_eq!(restored.url, "https://example.org/old");
    assert_eq!(db.archived_count().unwrap(), 0);
}

#[test]
fn custom_themes_and_default_dust_slant() {
    let dir = TempDir::new("themes");
    let db = VelaDatabase::open(dir.path()).unwrap();
    assert_eq!(RamSettings::default().theme, "dust-slant");
    assert_eq!(RamSettings::default().window_material, "mica");
    assert_eq!(RamSettings::default().auto_archive_hours, 12);

    let ct = CustomTheme {
        id: "custom-sage".into(),
        name: "Sage Slate".into(),
        canvas: "#141d1a".into(),
        panel: "#1c2824".into(),
        poster: "#e4ebe5".into(),
        primary: "#58b09c".into(),
        accent: "#d99152".into(),
        text: "#edf2ee".into(),
        secondary: "#9db0a6".into(),
        is_dark: true,
    };
    db.upsert_custom_theme(&ct).unwrap();
    let list = db.list_custom_themes().unwrap();
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].name, "Sage Slate");

    db.delete_custom_theme("custom-sage").unwrap();
    assert!(db.list_custom_themes().unwrap().is_empty());
}

#[test]
fn extensions_unpacked_xpi_and_userscript_matching() {
    use vela_core::extensions::{
        build_userscript_injection, install_chrome_unpacked, install_firefox_xpi,
        match_userscript_url,
    };
    let dir = TempDir::new("exts");
    let data = dir.path().join("data");
    let chrome_src = dir.path().join("my-ext");
    std::fs::create_dir_all(&chrome_src).unwrap();
    std::fs::write(
        chrome_src.join("manifest.json"),
        r#"{"manifest_version":3,"name":"Test Helper","version":"2.1.0"}"#,
    )
    .unwrap();
    std::fs::write(chrome_src.join("bg.js"), "console.log('ok');").unwrap();

    let installed = install_chrome_unpacked(&chrome_src, &data).unwrap();
    assert_eq!(installed.name, "Test Helper");
    assert_eq!(installed.version, "2.1.0");
    assert_eq!(installed.kind, "chrome_unpacked");
    assert!(std::path::Path::new(installed.install_path.as_ref().unwrap()).join("manifest.json").is_file());

    // Invalid folder without manifest.json must fail cleanly
    let bad_dir = dir.path().join("no-manifest");
    std::fs::create_dir_all(&bad_dir).unwrap();
    assert!(install_chrome_unpacked(&bad_dir, &data).is_err());

    // Valid .xpi copy
    let xpi_src = dir.path().join("sample-addon.xpi");
    std::fs::write(&xpi_src, b"PK\x03\x04fake-xpi").unwrap();
    let xpi = install_firefox_xpi(&xpi_src, &data).unwrap();
    assert_eq!(xpi.kind, "firefox_xpi");
    assert!(std::path::Path::new(xpi.install_path.as_ref().unwrap()).is_file());

    // Reject non-.xpi extension
    let wrong_ext = dir.path().join("not-addon.zip");
    std::fs::write(&wrong_ext, b"zip").unwrap();
    assert!(install_firefox_xpi(&wrong_ext, &data).is_err());

    // Userscript matching & injection payload
    assert!(match_userscript_url("*.example.com", "https://docs.example.com/guide"));
    assert!(!match_userscript_url("*.example.com", "https://other.org/"));
    assert!(match_userscript_url("github.com", "https://github.com/rust-lang/rust"));
    let scripts = vec![UserScriptExtension {
        id: "us-1".into(),
        name: "Tweak".into(),
        match_pattern: "*.example.com".into(),
        js_code: "window.__tweak = 1;".into(),
        css_code: "body { outline: 1px solid red; }".into(),
        enabled: true,
        created_ms: 1,
    }];
    let js = build_userscript_injection(&scripts);
    assert!(js.contains("*.example.com"));
    assert!(js.contains("window.__tweak = 1;"));
}

#[test]
fn domain_routes_and_site_prefs_crud_and_matching() {
    use vela_core::db::match_domain_route;
    let dir = TempDir::new("routes");
    let db = VelaDatabase::open(dir.path()).unwrap();

    let r1 = DomainRouteRule {
        id: "r1".into(),
        pattern: "*.google.com".into(),
        engine: CoreEngine::Chrome,
        space_id: Some("space-work".into()),
        enabled: true,
    };
    let r2 = DomainRouteRule {
        id: "r2".into(),
        pattern: "reddit.com".into(),
        engine: CoreEngine::Firefox,
        space_id: None,
        enabled: true,
    };
    let r_off = DomainRouteRule {
        id: "r3".into(),
        pattern: "disabled.example".into(),
        engine: CoreEngine::Firefox,
        space_id: None,
        enabled: false,
    };
    db.upsert_domain_route(&r1).unwrap();
    db.upsert_domain_route(&r2).unwrap();
    db.upsert_domain_route(&r_off).unwrap();
    let loaded = db.list_domain_routes().unwrap();
    assert_eq!(loaded.len(), 3);

    assert_eq!(match_domain_route("https://docs.google.com/a", &loaded).unwrap().id, "r1");
    assert_eq!(match_domain_route("https://old.reddit.com/r/rust", &loaded).unwrap().engine, CoreEngine::Firefox);
    assert!(match_domain_route("https://disabled.example/", &loaded).is_none());

    db.delete_domain_route("r1").unwrap();
    assert_eq!(db.list_domain_routes().unwrap().len(), 2);

    let prefs = SitePrefs {
        host: "example.com".into(),
        zoom_pct: 120,
        dark_page: true,
        compat_mode: false,
        cookie_reject: true,
        zapped_selectors: vec![".banner".into()],
        ..Default::default()
    };
    db.upsert_site_prefs(&prefs).unwrap();
    let got = db.get_site_prefs("https://www.example.com/path").unwrap().unwrap();
    assert_eq!(got.zoom_pct, 120);
    assert!(got.dark_page);
    assert_eq!(got.zapped_selectors, vec![".banner"]);
}

#[test]
fn adblock_abp_filter_parser_and_cookie_autoconsent() {
    use vela_core::adblock::parse_abp_filter_domains;
    let sample = "! comment\n# hosts comment\n||ads.example.net^\n||tracker.example.org^$third-party\n@@||allow.example.com^\n0.0.0.0 bad.domain.test\n127.0.0.1 localhost\n";
    let parsed = parse_abp_filter_domains(sample);
    assert!(parsed.contains(&"ads.example.net".to_string()));
    assert!(parsed.contains(&"tracker.example.org".to_string()));
    assert!(parsed.contains(&"bad.domain.test".to_string()));
    assert!(!parsed.contains(&"allow.example.com".to_string()));
    assert!(!parsed.contains(&"localhost".to_string()));

    let dir = TempDir::new("filters");
    std::fs::write(dir.path().join("custom.txt"), "||custom-tracker.example^\n").unwrap();
    let blocker = TrackerBlocker::new(true);
    let count = blocker.load_filter_dir(dir.path());
    assert!(count > 100);
    assert!(blocker.should_block("https://sub.custom-tracker.example/x.js", None));

    let js = blocker.cookie_autoconsent_snippet(true);
    assert!(js.contains("onetrust-reject-all-handler"));
    assert!(js.contains("window.__velaCompatMode"));
    assert!(blocker.cookie_autoconsent_snippet(false).is_empty());
}

#[test]
fn crx3_and_store_url_id_and_slug_parsers() {
    use vela_core::extensions::{extract_amo_slug, extract_chrome_store_id, parse_crx_to_zip};
    assert_eq!(
        extract_chrome_store_id("https://chromewebstore.google.com/detail/dark-reader/eimadpbcbfnmbkopoojfekhnkhdbieeh"),
        Some("eimadpbcbfnmbkopoojfekhnkhdbieeh".to_string())
    );
    assert_eq!(
        extract_chrome_store_id("nngceckbapebfimnlniiiahkandclblb"),
        Some("nngceckbapebfimnlniiiahkandclblb".to_string())
    );
    assert_eq!(extract_chrome_store_id("not-an-id"), None);

    assert_eq!(
        extract_amo_slug("https://addons.mozilla.org/en-US/firefox/addon/ublock-origin/"),
        Some("ublock-origin".to_string())
    );
    assert_eq!(extract_amo_slug("privacy-badger17"), Some("privacy-badger17".to_string()));

    // Synthetic CRX3 header wrapping a PK\x03\x04 payload
    let mut crx3 = Vec::new();
    crx3.extend_from_slice(b"Cr24");
    crx3.extend_from_slice(&3u32.to_le_bytes());
    crx3.extend_from_slice(&4u32.to_le_bytes());
    crx3.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);
    crx3.extend_from_slice(b"PK\x03\x04dummy");
    assert_eq!(parse_crx_to_zip(&crx3).unwrap(), b"PK\x03\x04dummy");

    // Synthetic CRX2 header wrapping a PK\x03\x04 payload
    let mut crx2 = Vec::new();
    crx2.extend_from_slice(b"Cr24");
    crx2.extend_from_slice(&2u32.to_le_bytes());
    crx2.extend_from_slice(&2u32.to_le_bytes());
    crx2.extend_from_slice(&3u32.to_le_bytes());
    crx2.extend_from_slice(&[1, 2, 3, 4, 5]);
    crx2.extend_from_slice(b"PK\x03\x04zip2");
    assert_eq!(parse_crx_to_zip(&crx2).unwrap(), b"PK\x03\x04zip2");

    assert!(parse_crx_to_zip(b"NOTCRX").is_err());
}

#[test]
fn toggle_bookmark_and_is_bookmarked_roundtrip() {
    let dir = TempDir::new("bm-toggle");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let url = "https://example.org/vela-bookmark";
    assert!(!db.is_bookmarked(url).unwrap());
    let added = db.toggle_bookmark("Vela Bookmark", url, Some("space-personal")).unwrap();
    assert!(added);
    assert!(db.is_bookmarked(url).unwrap());
    let removed = db.toggle_bookmark("Vela Bookmark", url, Some("space-personal")).unwrap();
    assert!(!removed);
    assert!(!db.is_bookmarked(url).unwrap());
}

#[test]
fn search_engines_crud_and_clear_browsing_data() {
    let dir = TempDir::new("se-clear");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let custom = SearchEngine {
        id: "eng-crates".into(),
        name: "Crates.io".into(),
        keyword: "@crates".into(),
        url_template: "https://crates.io/search?q={q}".into(),
        is_default: false,
    };
    db.upsert_search_engine(&custom).unwrap();
    db.set_default_search_engine("eng-crates").unwrap();
    let list = db.list_search_engines().unwrap();
    assert_eq!(list[0].id, "eng-crates");
    assert!(list[0].is_default);
    db.delete_search_engine("eng-crates").unwrap();
    let after = db.list_search_engines().unwrap();
    assert!(!after.iter().any(|e| e.id == "eng-crates"));
    assert!(after.iter().any(|e| e.is_default));

    db.record_visit("https://example.org/history-item", "History Item", None, None).unwrap();
    assert_eq!(db.list_history("history-item", 10).unwrap().len(), 1);
    db.clear_browsing_data(true, false, false, false).unwrap();
    assert!(db.list_history("history-item", 10).unwrap().is_empty());
}

#[test]
fn encrypted_vela_vault_bundle_roundtrip_and_wrong_passphrase() {
    let dir1 = TempDir::new("bundle-src");
    let db1 = VelaDatabase::open(dir1.path()).unwrap();
    db1.toggle_bookmark("Rust Docs", "https://doc.rust-lang.org/", Some("space-personal")).unwrap();
    db1.upsert_note(&NoteEntry {
        id: "n-bundle-1".into(),
        space_id: "space-personal".into(),
        tab_id: None,
        title: "Secret Bundle Note".into(),
        content: "bundle_plaintext_secret_909".into(),
        updated_ms: 1700000000000,
    }).unwrap();
    db1.save_vault_login(&VaultLoginSecret {
        id: "v-bundle-1".into(),
        origin_url: "https://login.example.org".into(),
        username: "eve".into(),
        password: "vault_bundle_pw_808".into(),
        created_ms: 1700000000000,
        source_browser: Some("Vela".into()),
    }).unwrap();
    db1.upsert_domain_route(&DomainRouteRule {
        id: "dr-b1".into(),
        pattern: "news.ycombinator.com".into(),
        engine: CoreEngine::Firefox,
        space_id: None,
        enabled: true,
    }).unwrap();

    let bundle_path = dir1.path().join("backup.vela-vault");
    assert!(db1.export_encrypted_bundle(&bundle_path, "123", true).is_err());
    let summary = db1.export_encrypted_bundle(&bundle_path, "strong-passphrase", true).unwrap();
    assert_eq!(summary.bookmarks, 1);
    assert_eq!(summary.notes, 1);
    assert_eq!(summary.vault_logins, 1);

    let disk_bytes = std::fs::read(&bundle_path).unwrap();
    let disk_str = String::from_utf8_lossy(&disk_bytes);
    assert!(!disk_str.contains("bundle_plaintext_secret_909"));
    assert!(!disk_str.contains("vault_bundle_pw_808"));
    assert!(!disk_str.contains("doc.rust-lang.org"));

    let dir2 = TempDir::new("bundle-dst");
    let db2 = VelaDatabase::open(dir2.path()).unwrap();
    assert!(db2.import_encrypted_bundle(&bundle_path, "wrong-passphrase").is_err());
    let imported = db2.import_encrypted_bundle(&bundle_path, "strong-passphrase").unwrap();
    assert_eq!(imported.bookmarks, 1);
    assert_eq!(imported.notes, 1);
    assert_eq!(imported.vault_logins, 1);
    assert_eq!(db2.list_notes("space-personal").unwrap()[0].content, "bundle_plaintext_secret_909");
    assert_eq!(db2.reveal_vault_password("v-bundle-1").unwrap().as_deref(), Some("vault_bundle_pw_808"));
    assert!(db2.list_domain_routes().unwrap().iter().any(|r| r.pattern == "news.ycombinator.com"));
}

#[test]
fn distiller_api_key_encrypted_and_offline_distill() {
    let dir = TempDir::new("distill-key");
    let db = VelaDatabase::open(dir.path()).unwrap();
    assert!(!db.has_distiller_api_key());
    db.set_distiller_api_key("sk-test-secret-key-42").unwrap();
    assert!(db.has_distiller_api_key());
    assert_eq!(db.get_distiller_api_key().unwrap().as_deref(), Some("sk-test-secret-key-42"));
    let db_bytes = std::fs::read(dir.path().join("vela_state.db")).unwrap();
    assert!(!String::from_utf8_lossy(&db_bytes).contains("sk-test-secret-key-42"));
    db.set_distiller_api_key("").unwrap();
    assert!(!db.has_distiller_api_key());

    let out = vela_core::distill_text_offline(
        "Dual Core Architecture Guide",
        "https://example.org/guide",
        "The dual core browser architecture allows switching between Chrome and Firefox cleanly. You should verify memory usage after hibernating idle tabs to keep RAM low. Default standby memory stays at 0 MB for Firefox when inactive.",
        "summary",
    );
    assert!(out.contains("## Key Takeaways"));
    assert!(out.contains("## Action Items"));
    assert!(out.contains("- [ ] "));
    assert!(out.contains("Source: https://example.org/guide"));
}

#[test]
fn vault_origin_lookup_permissions_and_settings_geometry() {
    let dir = TempDir::new("vault-perm-geom");
    let db = VelaDatabase::open(dir.path()).unwrap();
    db.save_vault_login(&VaultLoginSecret {
        id: "vl-gh".into(),
        origin_url: "https://github.com/login".into(),
        username: "octo".into(),
        password: "secret_value_1".into(),
        created_ms: 1700000000000,
        source_browser: Some("Vela".into()),
    }).unwrap();
    db.save_vault_login(&VaultLoginSecret {
        id: "vl-other".into(),
        origin_url: "https://example.org/login".into(),
        username: "alice".into(),
        password: "secret_value_2".into(),
        created_ms: 1700000000000,
        source_browser: Some("Vela".into()),
    }).unwrap();
    let matched = db.list_vault_for_origin("https://www.github.com/settings").unwrap();
    assert_eq!(matched.len(), 1);
    assert_eq!(matched[0].username, "octo");

    db.upsert_permission("https://meet.example.com/call", "camera", "allow").unwrap();
    db.upsert_permission("https://meet.example.com/call", "microphone", "deny").unwrap();
    let perms = db.list_permissions(Some("meet.example.com")).unwrap();
    assert_eq!(perms.len(), 2);
    db.upsert_permission("meet.example.com", "camera", "ask").unwrap();
    assert_eq!(db.list_permissions(Some("meet.example.com")).unwrap().len(), 1);

    let mut s = RamSettings::default();
    s.window_width = 1440;
    s.window_height = 900;
    s.window_x = Some(40);
    s.window_y = Some(30);
    s.window_maximized = true;
    s.sidebar_width = 288;
    s.sidebar_collapsed = true;
    s.shortcuts.insert("toggle_sidebar".into(), "Ctrl+Shift+B".into());
    db.save_settings(&s).unwrap();
    let loaded = db.load_settings().unwrap();
    assert_eq!(loaded.window_width, 1440);
    assert_eq!(loaded.window_height, 900);
    assert_eq!(loaded.window_x, Some(40));
    assert_eq!(loaded.window_y, Some(30));
    assert!(loaded.window_maximized);
    assert_eq!(loaded.sidebar_width, 288);
    assert!(loaded.sidebar_collapsed);
    assert_eq!(loaded.shortcuts.get("toggle_sidebar").map(String::as_str), Some("Ctrl+Shift+B"));
}

#[test]
fn site_boost_snapshots_bookmarks_and_space_updates() {
    let dir = TempDir::new("boost-snaps");
    let db = VelaDatabase::open(dir.path()).unwrap();

    let boost = SitePrefs {
        host: "docs.example.org".into(),
        zoom_pct: 110,
        dark_page: false,
        compat_mode: false,
        cookie_reject: true,
        zapped_selectors: vec![],
        font_override: "serif".into(),
        page_tint: "warm".into(),
        custom_css: "article { max-width: 720px; }".into(),
        ..Default::default()
    };
    db.upsert_site_prefs(&boost).unwrap();
    let got = db.get_site_prefs("docs.example.org").unwrap().unwrap();
    assert_eq!(got.font_override, "serif");
    assert_eq!(got.page_tint, "warm");
    assert_eq!(got.custom_css, "article { max-width: 720px; }");
    let snippet = TrackerBlocker::site_prefs_injection_snippet(&got);
    assert!(snippet.contains("vela-boost"));
    assert!(snippet.contains("Georgia"));
    assert!(snippet.contains("sepia(0.18)"));
    assert!(snippet.contains("max-width: 720px"));

    let mut compat = got.clone();
    compat.compat_mode = true;
    assert!(!TrackerBlocker::site_prefs_injection_snippet(&compat).contains("vela-boost"));

    let snap = SessionSnapshot {
        id: "snap-1".into(),
        name: "Morning Research".into(),
        space_id: "space-personal".into(),
        created_ms: 1700000001000,
        tabs: vec![SnapshotTab {
            title: "Rust Docs".into(),
            url: "https://doc.rust-lang.org/".into(),
            engine: CoreEngine::Firefox,
            group_kind: TabGroupKind::Today,
        }],
    };
    db.save_snapshot(&snap).unwrap();
    assert_eq!(db.list_snapshots().unwrap().len(), 1);
    let bpath = dir.path().join("with_snap.vela-vault");
    db.export_encrypted_bundle(&bpath, "snap-pass-123", false).unwrap();
    db.delete_snapshot("snap-1").unwrap();
    assert!(db.list_snapshots().unwrap().is_empty());
    db.import_encrypted_bundle(&bpath, "snap-pass-123").unwrap();
    assert_eq!(db.list_snapshots().unwrap().len(), 1);
    assert_eq!(db.list_snapshots().unwrap()[0].name, "Morning Research");

    db.update_space("space-work", Some("Studio"), Some("spaceDev"), Some(CoreEngine::Firefox)).unwrap();
    let sp = db.list_spaces().unwrap().into_iter().find(|s| s.id == "space-work").unwrap();
    assert_eq!(sp.name, "Studio");
    assert_eq!(sp.icon, "spaceDev");
    assert_eq!(sp.default_engine, CoreEngine::Firefox);

    db.toggle_bookmark("Del Me", "https://example.org/del", Some("space-personal")).unwrap();
    let bms = db.list_bookmarks("del", 10).unwrap();
    assert_eq!(bms.len(), 1);
    db.delete_bookmark(&bms[0].id).unwrap();
    assert!(db.list_bookmarks("del", 10).unwrap().is_empty());
}

#[test]
fn per_site_ram_policy_and_tracker_xray() {
    let dir = TempDir::new("ram-policy-xray");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let settings = RamSettings::default();
    let now = 200_000_i64;
    let ram = RamSnapshot {
        total_ram_mb: 700.0,
        ..Default::default()
    };
    let tabs = vec![
        Tab {
            id: "keep".into(),
            space_id: "space-personal".into(),
            folder_id: None,
            group_kind: TabGroupKind::Pinned,
            title: "Slack".into(),
            url: "https://app.slack.com/client".into(),
            favicon_url: None,
            engine: CoreEngine::Chrome,
            sleep_state: TabSleepState::Active,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: 0,
            sort_order: 0,
        },
        Tab {
            id: "fast".into(),
            space_id: "space-personal".into(),
            folder_id: None,
            group_kind: TabGroupKind::Today,
            title: "Heavy".into(),
            url: "https://heavy.example.com/feed".into(),
            favicon_url: None,
            engine: CoreEngine::Chrome,
            sleep_state: TabSleepState::Active,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: now - 35_000,
            sort_order: 1,
        },
    ];
    let mut policies = std::collections::HashMap::new();
    policies.insert("app.slack.com".to_string(), "never_sleep".to_string());
    policies.insert("heavy.example.com".to_string(), "sleep_fast".to_string());
    let actions = RamGovernor::evaluate_with_policies(
        &tabs,
        &std::collections::HashSet::new(),
        &settings,
        &ram,
        None,
        now,
        &policies,
    );
    assert!(!actions.iter().any(|a| matches!(a, RamGovernorAction::DeepHibernate { tab_id } | RamGovernorAction::SoftSuspend { tab_id } if tab_id == "keep")));
    assert!(actions.iter().any(|a| matches!(a, RamGovernorAction::DeepHibernate { tab_id } if tab_id == "fast")));

    let blocker = TrackerBlocker::new(true);
    assert!(blocker.should_block("https://www.google-analytics.com/analytics.js", Some("https://news.example.org/")));
    let snap = blocker.blocked_hosts_snapshot();
    assert!(snap.get("news.example.org").is_some_and(|v| v.contains(&"google-analytics.com".to_string())));

    db.upsert_site_prefs(&SitePrefs {
        host: "wipe.example.test".into(),
        ram_policy: "never_sleep".into(),
        ..Default::default()
    }).unwrap();
    db.record_visit("https://wipe.example.test/page", "Wipe", None, None).unwrap();
    db.record_visit("https://keep.example.test/page", "Keep", None, None).unwrap();
    db.clear_site_data_for_host("wipe.example.test").unwrap();
    assert!(db.get_site_prefs("wipe.example.test").unwrap().is_none());
    assert!(db.list_history("wipe.example.test", 10).unwrap().is_empty());
    assert_eq!(db.list_history("keep.example.test", 10).unwrap().len(), 1);
}

#[test]
fn workspace_pack_export_import_zero_secrets() {
    let d1 = TempDir::new("pack-src");
    let db1 = VelaDatabase::open(d1.path()).unwrap();
    db1.save_vault_login(&VaultLoginSecret {
        id: "vl-sec".into(),
        origin_url: "https://example.org".into(),
        username: "u".into(),
        password: "TOP_SECRET_PACK_PW_999".into(),
        created_ms: 1,
        source_browser: Some("Vela".into()),
    }).unwrap();
    db1.record_visit("https://private-history.example.org/secret", "Secret History", None, None).unwrap();
    db1.upsert_tab(&Tab {
        id: "pt-1".into(),
        space_id: "space-work".into(),
        folder_id: None,
        group_kind: TabGroupKind::Pinned,
        title: "Rust Docs".into(),
        url: "https://doc.rust-lang.org/".into(),
        favicon_url: None,
        engine: CoreEngine::Firefox,
        sleep_state: TabSleepState::Active,
        is_playing_audio: false,
        is_pinned_audio: false,
        scroll_y: 0.0,
        last_active_ms: 1,
        sort_order: 0,
    }).unwrap();
    db1.upsert_site_prefs(&SitePrefs {
        host: "doc.rust-lang.org".into(),
        font_override: "serif".into(),
        page_tint: "warm".into(),
        ..Default::default()
    }).unwrap();

    let pack_path = d1.path().join("work.vela-pack");
    let sum = db1.export_workspace_pack("space-work", &pack_path, None).unwrap();
    assert_eq!(sum.tabs, 1);
    assert_eq!(sum.boosts, 1);
    let raw = std::fs::read_to_string(&pack_path).unwrap();
    assert!(raw.contains("vela-pack-v1"));
    assert!(!raw.contains("TOP_SECRET_PACK_PW_999"));
    assert!(!raw.contains("private-history.example.org"));

    let d2 = TempDir::new("pack-dst");
    let db2 = VelaDatabase::open(d2.path()).unwrap();
    let imp = db2.import_workspace_pack(&pack_path).unwrap();
    assert_eq!(imp.tabs, 1);
    assert_eq!(imp.boosts, 1);
    let p = db2.get_site_prefs("doc.rust-lang.org").unwrap().unwrap();
    assert_eq!(p.font_override, "serif");
    assert_eq!(p.page_tint, "warm");
}

fn build_stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let name_bytes = name.as_bytes();
        let offset = zip.len() as u32;
        let size = data.len() as u32;

        // Local file header
        zip.extend_from_slice(b"PK\x03\x04");
        zip.extend_from_slice(&20u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(&0u32.to_le_bytes());
        zip.extend_from_slice(&size.to_le_bytes());
        zip.extend_from_slice(&size.to_le_bytes());
        zip.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip.extend_from_slice(name_bytes);
        zip.extend_from_slice(data);

        // Central directory header
        central.extend_from_slice(b"PK\x01\x02");
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&size.to_le_bytes());
        central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(name_bytes);
    }

    let cd_offset = zip.len() as u32;
    let cd_size = central.len() as u32;
    zip.extend_from_slice(&central);

    // End of central directory
    zip.extend_from_slice(b"PK\x05\x06");
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    zip.extend_from_slice(&(entries.len() as u16).to_le_bytes());
    zip.extend_from_slice(&cd_size.to_le_bytes());
    zip.extend_from_slice(&cd_offset.to_le_bytes());
    zip.extend_from_slice(&0u16.to_le_bytes());
    zip
}

#[test]
fn zip_path_traversal_guard_fails_closed() {
    use vela_core::extensions::{install_chrome_crx_bytes, validate_zip_entry_paths};

    let valid = build_stored_zip(&[("manifest.json", br#"{"name":"Safe","version":"1.0"}"#)]);
    let names = validate_zip_entry_paths(&valid).unwrap();
    assert_eq!(names, vec!["manifest.json"]);

    for bad in ["../evil.txt", "sub/../../evil.txt", "/abs/path", "C:\\evil", "a\\b:ads"] {
        let z = build_stored_zip(&[(bad, b"x")]);
        assert!(validate_zip_entry_paths(&z).is_err(), "expected reject for {bad}");
    }

    assert!(validate_zip_entry_paths(&[]).is_err());
    assert!(validate_zip_entry_paths(b"corrupt").is_err());
    let empty_zip = build_stored_zip(&[]);
    assert!(validate_zip_entry_paths(&empty_zip).is_err());

    let dir = TempDir::new("crx-traversal");
    let evil_zip = build_stored_zip(&[
        ("manifest.json", br#"{"name":"Evil","version":"1.0"}"#),
        ("../escape.txt", b"boom"),
    ]);
    let res = install_chrome_crx_bytes(&evil_zip, None, dir.path());
    assert!(res.is_err());
    assert!(!dir.path().join("extensions").join("chrome").exists());
}

#[test]
fn tracker_shield_fallback_uses_set_xhr_and_all_static_domains() {
    use vela_core::adblock::BLOCKED_DOMAINS;
    let blocker = TrackerBlocker::new(true);
    let js = blocker.block_script_snippet();
    assert!(js.contains("new Set("));
    assert!(js.contains("XMLHttpRequest.prototype.open"));
    assert!(js.contains("XMLHttpRequest.prototype.send"));
    assert!(js.contains("window.fetch"));
    assert!(js.contains("navigator.sendBeacon"));
    assert!(js.contains("cur.slice(dot + 1)"));
    for d in BLOCKED_DOMAINS {
        assert!(js.contains(d), "missing static domain {d}");
    }
}

#[test]
fn updater_compare_versions_and_parse_github_release() {
    use std::cmp::Ordering;
    use vela_core::updater::{compare_versions, parse_github_release_json};

    assert_eq!(compare_versions("v0.2.0", "0.1.9"), Ordering::Greater);
    assert_eq!(compare_versions("0.1.0", "v0.1.0"), Ordering::Equal);
    assert_eq!(compare_versions("0.1.0", "0.2.0"), Ordering::Less);
    assert_eq!(compare_versions("1.0.0", "1.0.0-beta.1"), Ordering::Greater);
    assert_eq!(compare_versions("1.0.0-alpha", "1.0.0-beta"), Ordering::Less);

    let newer = parse_github_release_json(
        r#"{"tag_name":"v0.2.0","html_url":"https://github.com/eugmars825/vela-browser/releases/tag/v0.2.0"}"#,
        "0.1.0",
    );
    assert_eq!(newer.status, "update_available");
    assert_eq!(newer.latest_version.as_deref(), Some("v0.2.0"));
    assert_eq!(newer.message, "Update available: v0.2.0 (current v0.1.0)");

    let same = parse_github_release_json(r#"{"tag_name":"v0.1.0"}"#, "0.1.0");
    assert_eq!(same.status, "up_to_date");
    assert_eq!(same.message, "Up to date (v0.1.0)");

    let not_found = parse_github_release_json(r#"{"message":"Not Found"}"#, "0.1.0");
    assert_eq!(not_found.status, "no_release");
    assert_eq!(
        not_found.message,
        "Up to date (v0.1.0, no tagged GitHub Release yet)"
    );

    let invalid = parse_github_release_json("not json", "0.1.0");
    assert_eq!(invalid.status, "offline_or_error");
}

#[test]
fn vault_key_backend_and_roundtrip_crypto() {
    let allowed = [
        "Windows DPAPI",
        "macOS Keychain",
        "Linux Secret Service",
        "Local 0600 File",
    ];
    let dir = TempDir::new("vault-backend");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let backend = db.vault_key_backend();
    assert!(allowed.contains(&backend), "unexpected backend: {backend}");

    let note = NoteEntry {
        id: "note-reopen-1".into(),
        space_id: "space-personal".into(),
        tab_id: None,
        title: "Persisted Note".into(),
        content: "roundtrip_note_secret_5512".into(),
        updated_ms: Utc::now().timestamp_millis(),
    };
    db.upsert_note(&note).unwrap();

    let login = VaultLoginSecret {
        id: "login-reopen-1".into(),
        origin_url: "https://vault.example.org".into(),
        username: "alice".into(),
        password: "roundtrip_pw_secret_8841".into(),
        created_ms: Utc::now().timestamp_millis(),
        source_browser: Some("Vela".into()),
    };
    db.save_vault_login(&login).unwrap();
    drop(db);

    let reopened = VelaDatabase::open(dir.path()).unwrap();
    assert_eq!(reopened.vault_key_backend(), backend);
    let notes = reopened.list_notes("space-personal").unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].content, "roundtrip_note_secret_5512");
    assert_eq!(
        reopened.reveal_vault_password("login-reopen-1").unwrap().as_deref(),
        Some("roundtrip_pw_secret_8841")
    );
}

#[cfg(not(target_os = "windows"))]
#[test]
fn vault_key_legacy_mode600_compat() {
    let dir = TempDir::new("vault-mode600");
    let mut legacy = b"MODE600:".to_vec();
    legacy.extend_from_slice(&[0x42u8; 32]);
    std::fs::write(dir.path().join(".vault.key"), &legacy).unwrap();

    let db = VelaDatabase::open(dir.path()).unwrap();
    assert_eq!(db.vault_key_backend(), "Local 0600 File");

    let note = NoteEntry {
        id: "note-legacy-1".into(),
        space_id: "space-personal".into(),
        tab_id: None,
        title: "Legacy Note".into(),
        content: "legacy_mode600_note_771".into(),
        updated_ms: Utc::now().timestamp_millis(),
    };
    db.upsert_note(&note).unwrap();
    let login = VaultLoginSecret {
        id: "login-legacy-1".into(),
        origin_url: "https://legacy.example.org".into(),
        username: "bob".into(),
        password: "legacy_mode600_pw_339".into(),
        created_ms: Utc::now().timestamp_millis(),
        source_browser: Some("Vela".into()),
    };
    db.save_vault_login(&login).unwrap();
    drop(db);

    let reopened = VelaDatabase::open(dir.path()).unwrap();
    assert_eq!(reopened.vault_key_backend(), "Local 0600 File");
    let notes = reopened.list_notes("space-personal").unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].content, "legacy_mode600_note_771");
    assert_eq!(
        reopened.reveal_vault_password("login-legacy-1").unwrap().as_deref(),
        Some("legacy_mode600_pw_339")
    );
}

#[test]
fn glass_defaults_and_window_material_serde() {
    let defaults = RamSettings::default();
    assert_eq!(defaults.theme, "dust-slant");
    assert_eq!(defaults.window_material, "mica");

    let mut legacy_json = serde_json::to_value(&defaults).unwrap();
    legacy_json.as_object_mut().unwrap().remove("window_material");
    let parsed: RamSettings = serde_json::from_value(legacy_json).unwrap();
    assert_eq!(parsed.window_material, "mica");
}

#[test]
fn command_bar_strips_www_and_ranks_direct_search_first() {
    let dir = TempDir::new("omni-rank");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let tabs = vec![Tab {
        id: "t-wiki".into(),
        space_id: "space-personal".into(),
        folder_id: None,
        group_kind: TabGroupKind::Today,
        title: "Wikipedia".into(),
        url: "https://www.wikipedia.org/".into(),
        favicon_url: None,
        engine: CoreEngine::Chrome,
        sleep_state: TabSleepState::Active,
        is_playing_audio: false,
        is_pinned_audio: false,
        scroll_y: 0.0,
        last_active_ms: 0,
        sort_order: 0,
    }];
    let results = db.search_command_bar("ww", &tabs).unwrap();
    assert!(!results.is_empty());
    assert_eq!(results[0].kind, "url");
    assert!(results[0].title.contains("\"ww\""));
    assert!(!results.iter().any(|r| r.url == "https://www.wikipedia.org/"));

    db.record_visit("https://www.google.com/sorry/index?continue=x", "Sorry", None, None).unwrap();
    let hist = db.search_command_bar("google", &tabs).unwrap();
    assert!(!hist.iter().any(|r| r.url.contains("/sorry/index")));
}

#[test]
fn gecko_profile_disables_webdriver_flag() {
    assert!(vela_core::GeckoProfileManager::USER_JS.contains("user_pref(\"dom.webdriver.enabled\", false);"));
}

#[test]
fn history_title_updates_and_omnibox_dedupes_error_and_raw_url_titles() {
    let dir = TempDir::new("omni-clean");
    let db = VelaDatabase::open(dir.path()).unwrap();

    db.record_visit("https://www.yahoo.com", "yahoo.com", None, None).unwrap();
    db.update_history_title("https://www.yahoo.com", "Yahoo").unwrap();
    let h1 = db.list_history("yahoo", 10).unwrap();
    assert_eq!(h1.len(), 1);
    assert_eq!(h1[0].title, "Yahoo");
    assert_eq!(h1[0].visit_count, 1);

    // Must ignore error titles and raw URL titles without clobbering good titles
    db.update_history_title("https://www.yahoo.com", "Problem loading page").unwrap();
    db.update_history_title("https://www.yahoo.com", "https://www.google.com/search?q=yahoo").unwrap();
    db.record_visit("https://www.yahoo.com", "Problem loading page", None, None).unwrap();
    let h2 = db.list_history("yahoo", 10).unwrap();
    assert_eq!(h2[0].title, "Yahoo");
    assert_eq!(h2[0].visit_count, 2);

    // Trailing slash duplicate URLs and mismatched raw URL titles in history
    db.record_visit("https://www.yahoo.com/", "https://www.google.com/search?sca_esv=123", None, None).unwrap();
    let stale_match = db.search_command_bar("google", &[]).unwrap();
    assert!(!stale_match.iter().any(|r| r.kind == "history" && r.url.contains("yahoo.com")));

    let yahoo_res = db.search_command_bar("yahoo", &[]).unwrap();
    let hist_items: Vec<_> = yahoo_res.iter().filter(|r| r.kind == "history").collect();
    assert_eq!(hist_items.len(), 1);
    assert_eq!(hist_items[0].title, "Yahoo");

    // Duplicate "Problem loading page" tabs hidden unless explicitly searching "problem"
    let tabs = vec![
        Tab {
            id: "t-err-1".into(),
            space_id: "space-personal".into(),
            folder_id: None,
            group_kind: TabGroupKind::Today,
            title: "Problem loading page".into(),
            url: "https://www.yahoo.com.hk/".into(),
            favicon_url: None,
            engine: CoreEngine::Firefox,
            sleep_state: TabSleepState::Active,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: 0,
            sort_order: 0,
        },
        Tab {
            id: "t-err-2".into(),
            space_id: "space-personal".into(),
            folder_id: None,
            group_kind: TabGroupKind::Today,
            title: "Problem loading page".into(),
            url: "https://www.yahoo.com.hk/".into(),
            favicon_url: None,
            engine: CoreEngine::Firefox,
            sleep_state: TabSleepState::Active,
            is_playing_audio: false,
            is_pinned_audio: false,
            scroll_y: 0.0,
            last_active_ms: 0,
            sort_order: 1,
        },
    ];
    let no_err_tabs = db.search_command_bar("yahoo", &tabs).unwrap();
    assert!(!no_err_tabs.iter().any(|r| r.kind == "tab" && r.title == "Problem loading page"));
    let explicit_err = db.search_command_bar("problem", &tabs).unwrap();
    assert_eq!(explicit_err.iter().filter(|r| r.kind == "tab").count(), 1);
}

#[test]
fn ui_zoom_steps_clamp_and_settings_roundtrip() {
    assert_eq!(clamp_ui_zoom_pct(50), 75);
    assert_eq!(clamp_ui_zoom_pct(300), 150);
    assert_eq!(clamp_ui_zoom_pct(115), 115);

    let mut cur = 75;
    let mut up = vec![cur];
    for _ in 0..10 {
        cur = step_ui_zoom(cur, 1);
        up.push(cur);
    }
    assert_eq!(&up[..9], &[75, 80, 90, 100, 110, 120, 130, 140, 150]);
    assert_eq!(up[9], 150);
    assert_eq!(up[10], 150);

    let mut down_cur = 150;
    for expected in [140, 130, 120, 110, 100, 90, 80, 75, 75] {
        down_cur = step_ui_zoom(down_cur, -1);
        assert_eq!(down_cur, expected);
    }
    assert_eq!(step_ui_zoom(100, 0), 100);

    // Backwards compatibility: old settings JSON without ui_zoom_pct defaults to 100.
    let mut legacy = serde_json::to_value(RamSettings::default()).unwrap();
    legacy.as_object_mut().unwrap().remove("ui_zoom_pct");
    let decoded: RamSettings = serde_json::from_value(legacy).unwrap();
    assert_eq!(decoded.ui_zoom_pct, 100);

    let dir = TempDir::new("ui-zoom-settings");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let mut s = RamSettings::default();
    s.ui_zoom_pct = 120;
    db.save_settings(&s).unwrap();
    let loaded = db.load_settings().unwrap();
    assert_eq!(loaded.ui_zoom_pct, 120);
}

#[test]
fn v033_db_exports_time_range_clear_and_empty_title_fallback() {
    let dir = TempDir::new("v033-db");
    let db = VelaDatabase::open(dir.path()).unwrap();

    // Empty/whitespace title falls back to domain
    db.record_visit("https://www.kongsolo.com/detail/1207459", "   ", None, None).unwrap();
    let hist = db.list_history("kongsolo", 10).unwrap();
    assert_eq!(hist.len(), 1);
    assert_eq!(hist[0].title, "kongsolo.com");

    // Permissions reset per host and globally
    db.upsert_permission("alpha.example", "camera", "deny").unwrap();
    db.upsert_permission("beta.example", "microphone", "allow").unwrap();
    assert_eq!(db.clear_permissions(Some("alpha.example")).unwrap(), 1);
    assert_eq!(db.list_permissions(None).unwrap().len(), 1);
    assert_eq!(db.clear_permissions(None).unwrap(), 1);
    assert!(db.list_permissions(None).unwrap().is_empty());

    // Bookmarks HTML & History CSV export
    db.toggle_bookmark("Rust Lang", "https://www.rust-lang.org/", Some("space-personal")).unwrap();
    let bm_path = dir.path().join("bookmarks.html");
    let bm_count = db.export_bookmarks_html(&bm_path).unwrap();
    assert_eq!(bm_count, 1);
    let bm_html = std::fs::read_to_string(&bm_path).unwrap();
    assert!(bm_html.contains("NETSCAPE-Bookmark-file-1"));
    assert!(bm_html.contains("https://www.rust-lang.org/"));

    let csv_path = dir.path().join("history.csv");
    let hist_count = db.export_history_csv(&csv_path).unwrap();
    assert_eq!(hist_count, 1);
    let csv = std::fs::read_to_string(&csv_path).unwrap();
    assert!(csv.contains("title,url,visit_count"));
    assert!(csv.contains("kongsolo.com"));

    // Clear history since timestamp
    let future_ms = chrono::Utc::now().timestamp_millis() + 60_000;
    db.clear_browsing_data_since(Some(future_ms), true, false, false, false).unwrap();
    assert_eq!(db.list_history("kongsolo", 10).unwrap().len(), 1);
    db.clear_browsing_data_since(None, true, false, false, false).unwrap();
    assert!(db.list_history("kongsolo", 10).unwrap().is_empty());
}

#[test]
fn v033_custom_filter_rules_mailto_and_settings_defaults() {
    use vela_core::adblock::build_mailto_web_url;

    let blocker = TrackerBlocker::new(true);
    let count = blocker.load_custom_rules("! comment\n||evil-ad.example^\nnews.example##.paywall-banner\n");
    assert_eq!(count, 2);
    assert!(blocker.should_block("https://sub.evil-ad.example/script.js", None));
    assert_eq!(blocker.cosmetic_css_for_host("news.example"), ".paywall-banner { display: none !important; }");

    // Strict tracking protection blocks third-party analytics/beacons while allowing first-party
    assert!(!blocker.should_block("https://metrics.tracker.example/v1/hit", Some("https://news.example/article")));
    blocker.set_strict(true);
    assert!(blocker.should_block("https://metrics.tracker.example/v1/hit", Some("https://news.example/article")));
    assert!(blocker.should_block("https://cdn.other.example/beacon/ping", Some("https://news.example/article")));
    assert!(!blocker.should_block("https://metrics.news.example/v1/hit", Some("https://news.example/article")));
    assert!(blocker.block_script_snippet().contains("const strict = true;"));

    assert_eq!(
        build_mailto_web_url("gmail", "mailto:hi@example.com?subject=Test"),
        Some("https://mail.google.com/mail/?view=cm&fs=1&to=hi%40example.com&su=Test&body=&cc=&bcc=".to_string())
    );
    assert_eq!(build_mailto_web_url("system", "mailto:hi@example.com"), None);

    let legacy = serde_json::json!({});
    let s: RamSettings = serde_json::from_value(legacy).unwrap();
    assert_eq!(s.startup_behavior, "home");
    assert!(!s.ask_download_location);
    assert!(!s.https_first);
    assert!(!s.strict_tracking_protection);
    assert!(s.password_offer_save);
    assert!(s.password_autofill);
    assert!(!s.auto_update_check);
    assert!(!s.vault_require_os_auth);
    assert_eq!(s.default_page_zoom_pct, 100);
    assert_eq!(s.autoplay_policy, "allow");
    assert!(!s.auto_pip_on_tab_switch);
    assert!(!s.external_links_mini);
    assert_eq!(s.mailto_handler, "system");
}

#[test]
fn test_p0_1_webview2_fallback_selects_healthy_sibling_and_handles_none() {
    use vela_core::{is_healthy_webview2_dir, parse_dotted_version, select_healthy_webview2_folder};

    assert_eq!(parse_dotted_version("159.0.4402.72"), Some(vec![159, 0, 4402, 72]));
    assert_eq!(parse_dotted_version("not-a-version"), None);
    assert_eq!(parse_dotted_version("159"), None);

    let dir = TempDir::new("wv2-probe");
    let app = dir.path().join("Application");
    std::fs::create_dir_all(&app).unwrap();

    // Broken preferred version: missing msedgewebview2.exe (matches real host 159.0.4402.78 failure)
    let broken_pref = app.join("159.0.4402.78");
    std::fs::create_dir_all(broken_pref.join("EBWebView/x64")).unwrap();
    std::fs::write(broken_pref.join("EBWebView/x64/EmbeddedBrowserWebView.dll"), b"dll").unwrap();
    assert!(!is_healthy_webview2_dir(&broken_pref));

    // Broken sibling: has exe, missing DLL
    let broken_dll = app.join("159.0.4402.75");
    std::fs::create_dir_all(&broken_dll).unwrap();
    std::fs::write(broken_dll.join("msedgewebview2.exe"), b"exe").unwrap();
    assert!(!is_healthy_webview2_dir(&broken_dll));

    // Older healthy sibling
    let healthy_old = app.join("158.0.1.0");
    std::fs::create_dir_all(healthy_old.join("EBWebView/x64")).unwrap();
    std::fs::write(healthy_old.join("msedgewebview2.exe"), b"exe").unwrap();
    std::fs::write(healthy_old.join("EBWebView/x64/EmbeddedBrowserWebView.dll"), b"dll").unwrap();

    // Newer healthy sibling
    let healthy_new = app.join("159.0.4402.72");
    std::fs::create_dir_all(healthy_new.join("EBWebView/x64")).unwrap();
    std::fs::write(healthy_new.join("msedgewebview2.exe"), b"exe").unwrap();
    std::fs::write(healthy_new.join("EBWebView/x64/EmbeddedBrowserWebView.dll"), b"dll").unwrap();

    let picked = select_healthy_webview2_folder(&app, Some("159.0.4402.78"));
    assert_eq!(picked, Some(healthy_new.clone()));

    let empty = dir.path().join("EmptyApp");
    std::fs::create_dir_all(&empty).unwrap();
    assert_eq!(select_healthy_webview2_folder(&empty, Some("159.0.4402.78")), None);
}

#[test]
fn test_p0_2_password_save_rejects_failed_login_and_accepts_success() {
    use vela_core::{LoginOutcomeObservation, LoginOutcomeVerdict, evaluate_login_outcome};

    // Failed login with flash error message on /login
    let failed_flash = LoginOutcomeObservation {
        submitted_url: "https://the-internet.herokuapp.com/login".to_string(),
        current_url: "https://the-internet.herokuapp.com/login".to_string(),
        has_visible_password_input: true,
        visible_error_text: "Your username is invalid!".to_string(),
    };
    assert_eq!(evaluate_login_outcome(&failed_flash), LoginOutcomeVerdict::Failed);

    // Failed SPA login on same URL
    let failed_spa = LoginOutcomeObservation {
        submitted_url: "https://app.example.com/signin".to_string(),
        current_url: "https://app.example.com/signin".to_string(),
        has_visible_password_input: true,
        visible_error_text: "Invalid password".to_string(),
    };
    assert_eq!(evaluate_login_outcome(&failed_spa), LoginOutcomeVerdict::Failed);

    // Successful redirect /login -> /secure with no visible password input
    let success_redir = LoginOutcomeObservation {
        submitted_url: "https://the-internet.herokuapp.com/login".to_string(),
        current_url: "https://the-internet.herokuapp.com/secure".to_string(),
        has_visible_password_input: false,
        visible_error_text: String::new(),
    };
    assert_eq!(evaluate_login_outcome(&success_redir), LoginOutcomeVerdict::Success);

    // In-flight auth endpoints (e.g. POST /authenticate or parsing /login) must never trigger save.
    let mid_auth_post = LoginOutcomeObservation {
        submitted_url: "https://the-internet.herokuapp.com/login".to_string(),
        current_url: "https://the-internet.herokuapp.com/authenticate".to_string(),
        has_visible_password_input: false,
        visible_error_text: String::new(),
    };
    assert_eq!(evaluate_login_outcome(&mid_auth_post), LoginOutcomeVerdict::Uncertain);

    let mid_login_reload = LoginOutcomeObservation {
        submitted_url: "https://the-internet.herokuapp.com/login".to_string(),
        current_url: "https://the-internet.herokuapp.com/login".to_string(),
        has_visible_password_input: false,
        visible_error_text: String::new(),
    };
    assert_eq!(evaluate_login_outcome(&mid_login_reload), LoginOutcomeVerdict::Uncertain);

    // Successful SPA transition to non-auth path with password input removed and no error text
    let success_spa = LoginOutcomeObservation {
        submitted_url: "https://app.example.com/login".to_string(),
        current_url: "https://app.example.com/dashboard".to_string(),
        has_visible_password_input: false,
        visible_error_text: String::new(),
    };
    assert_eq!(evaluate_login_outcome(&success_spa), LoginOutcomeVerdict::Success);

    // Exact case and 20-char password preservation in Vault
    let dir = TempDir::new("wv2-probe");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let secret = VaultLoginSecret {
        id: "vl-test-1".to_string(),
        origin_url: "https://the-internet.herokuapp.com/login".to_string(),
        username: "tomsmith".to_string(),
        password: "SuperSecretPassword!".to_string(),
        created_ms: chrono::Utc::now().timestamp_millis(),
        source_browser: Some("Vela".to_string()),
    };
    db.save_vault_login(&secret).unwrap();
    let found = db.list_vault_for_origin("the-internet.herokuapp.com").unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].username, "tomsmith");
    let pw = db.reveal_vault_password("vl-test-1").unwrap().unwrap();
    assert_eq!(pw, "SuperSecretPassword!");
    assert_eq!(pw.len(), 20);
}

#[test]
fn test_p0_3_migrate_firefox_tabs_clears_stale_firefox_tags() {
    let dir = TempDir::new("wv2-probe");
    let db = VelaDatabase::open(dir.path()).unwrap();
    let before = db.list_tabs().unwrap();
    assert!(
        before.iter().any(|t| t.title == "GitHub" && t.engine == CoreEngine::Firefox),
        "expected seeded GitHub tab to start tagged firefox"
    );
    let moved = db.migrate_firefox_tabs_to_primary().unwrap();
    assert!(moved >= 2, "expected at least 2 seeded firefox tabs migrated, got {moved}");

    let after_tabs = db.list_tabs().unwrap();
    assert!(after_tabs.iter().all(|t| t.engine != CoreEngine::Firefox));
    let gh = after_tabs.iter().find(|t| t.title == "GitHub").unwrap();
    assert_eq!(gh.engine, CoreEngine::Chrome);
    assert_eq!(gh.sleep_state, TabSleepState::Hibernated);

    let after_spaces = db.list_spaces().unwrap();
    assert!(after_spaces.iter().all(|s| s.default_engine != CoreEngine::Firefox));
}

#[test]
fn test_adblock_parser_rejects_path_rules_for_wikipedia_github_google() {
    use vela_core::adblock::parse_abp_filter_domains;

    let sample = "\
! EasyPrivacy sample
||wikipedia.org/beacon/
||github.com/_private/browser/stats
||google.com/gen_204?
||example.com^$domain=~allow.example.com
||doubleclick.net^
||adservice.google.com^$third-party
0.0.0.0 tracker.evil.example
";
    let parsed = parse_abp_filter_domains(sample);
    assert!(!parsed.contains(&"wikipedia.org".to_string()));
    assert!(!parsed.contains(&"github.com".to_string()));
    assert!(!parsed.contains(&"google.com".to_string()));
    assert!(!parsed.contains(&"example.com".to_string()));
    assert!(parsed.contains(&"doubleclick.net".to_string()));
    assert!(parsed.contains(&"adservice.google.com".to_string()));
    assert!(parsed.contains(&"tracker.evil.example".to_string()));

    // Poisoned v0.3.3 easylist_domains.txt without ! vela-filters-v2 header is skipped & deleted
    let dir = TempDir::new("poisoned-filters");
    let poisoned = dir.path().join("easylist_domains.txt");
    std::fs::write(&poisoned, "||wikipedia.org^\n||github.com^\n").unwrap();
    let blocker = TrackerBlocker::new(true);
    let _ = blocker.load_filter_dir(dir.path());
    assert!(!poisoned.exists(), "stale poisoned easylist_domains.txt should be deleted");
    assert!(!blocker.should_block("https://en.wikipedia.org/wiki/Main_Page", None));
    assert!(!blocker.should_block("https://github.com/eugmars825/vela-browser/archive/v0.3.3.zip", None));
}

#[test]
fn test_wk_content_rule_list_chunks_third_party_and_valid_json() {
    let blocker = TrackerBlocker::new(true);
    let chunks = blocker.export_wk_content_rule_list_chunks(120, true);
    assert!(chunks.len() >= 2, "expected chunked output for >120 domains");
    let mut total = 0usize;
    for (json_str, cnt) in &chunks {
        let val: serde_json::Value = serde_json::from_str(json_str).expect("valid WebKit JSON");
        let arr = val.as_array().expect("array of rules");
        assert_eq!(arr.len(), *cnt);
        assert_eq!(arr[0]["action"]["type"], "block");
        assert_eq!(arr[0]["trigger"]["load-type"][0], "third-party");
        total += *cnt;
    }
    assert!(total >= 120);
}

#[test]
fn test_main_frame_commit_url_guard_ignores_subframe_about_blank() {
    use vela_core::is_committable_main_frame_url;

    assert!(!is_committable_main_frame_url("https://www.cnn.com/", "about:blank"));
    assert!(!is_committable_main_frame_url("https://www.cnn.com/", "about:srcdoc"));
    assert!(!is_committable_main_frame_url("https://www.cnn.com/", "javascript:void(0)"));
    assert!(!is_committable_main_frame_url("https://www.cnn.com/", ""));
    assert!(is_committable_main_frame_url("", "about:blank"));
    assert!(is_committable_main_frame_url("https://www.cnn.com/", "https://en.wikipedia.org/wiki/Main_Page"));
}

#[test]
fn test_ram_governor_evicts_multiple_background_tabs_over_target() {
    let now = chrono::Utc::now().timestamp_millis();
    let mk_tab = |id: &str, age_ms: i64| Tab {
        id: id.to_string(),
        space_id: "space-personal".to_string(),
        folder_id: None,
        group_kind: TabGroupKind::Today,
        title: id.to_string(),
        url: format!("https://{id}.example.com/"),
        favicon_url: None,
        engine: CoreEngine::Chrome,
        sleep_state: TabSleepState::Active,
        is_playing_audio: false,
        is_pinned_audio: false,
        scroll_y: 0.0,
        last_active_ms: now - age_ms,
        sort_order: 0,
    };
    let tabs = vec![mk_tab("fg", 0), mk_tab("bg1", 5000), mk_tab("bg2", 4000), mk_tab("bg3", 3000)];
    let mut active = std::collections::HashSet::new();
    active.insert("fg".to_string());
    let settings = RamSettings {
        max_total_ram_mb: 550,
        max_awake_tabs: 10,
        soft_sleep_sec: 300,
        deep_hibernate_sec: 600,
        ..Default::default()
    };
    let ram = RamSnapshot { total_ram_mb: 1200.0, awake_tabs: 4, ..Default::default() };
    let actions = RamGovernor::evaluate(&tabs, &active, &settings, &ram, None, now);
    let evicted: Vec<&str> = actions
        .iter()
        .filter_map(|a| match a {
            RamGovernorAction::DeepHibernate { tab_id } => Some(tab_id.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(evicted.len(), 3, "expected all 3 idle background tabs evicted over target: {evicted:?}");
    assert!(!evicted.contains(&"fg"));
}
