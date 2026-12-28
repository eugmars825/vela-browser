use crate::models::{CoreEngine, RamSettings, RamSnapshot, Tab, TabSleepState};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RamGovernorAction {
    SoftSuspend { tab_id: String },
    LowMemoryTarget { tab_id: String },
    DeepHibernate { tab_id: String },
    TeardownFirefoxCore,
}

pub struct RamGovernor;

impl RamGovernor {
    /// Evaluates 4-tier memory policy against tabs and current RAM telemetry.
    /// Guarantees we never emit both SoftSuspend and LowMemoryTarget for the same tab.
    pub fn evaluate(
        tabs: &[Tab],
        active_tab_ids: &HashSet<String>,
        settings: &RamSettings,
        ram: &RamSnapshot,
        firefox_idle_since_ms: Option<i64>,
        now_ms: i64,
    ) -> Vec<RamGovernorAction> {
        Self::evaluate_with_policies(
            tabs,
            active_tab_ids,
            settings,
            ram,
            firefox_idle_since_ms,
            now_ms,
            &HashMap::new(),
        )
    }

    pub fn evaluate_with_policies(
        tabs: &[Tab],
        active_tab_ids: &HashSet<String>,
        settings: &RamSettings,
        ram: &RamSnapshot,
        firefox_idle_since_ms: Option<i64>,
        now_ms: i64,
        host_policies: &HashMap<String, String>,
    ) -> Vec<RamGovernorAction> {
        let mut actions = Vec::new();
        let soft_ms = (settings.soft_sleep_sec as i64) * 1000;
        let deep_ms = (settings.deep_hibernate_sec as i64) * 1000;

        let policy_for = |tab: &Tab| -> &str {
            let h = crate::adblock::normalize_host(&tab.url);
            host_policies.get(&h).map(String::as_str).unwrap_or("default")
        };

        // Track awake non-active tabs sorted oldest-first for budget/count eviction
        let mut awake_candidates: Vec<&Tab> = tabs
            .iter()
            .filter(|t| {
                !active_tab_ids.contains(&t.id)
                    && t.sleep_state != TabSleepState::Hibernated
                    && policy_for(t) != "never_sleep"
            })
            .collect();
        awake_candidates.sort_by_key(|t| t.last_active_ms);

        let mut hibernated_set: HashSet<&str> = HashSet::new();

        // Tier 2a: Exceeded max_awake_tabs cap -> deep hibernate oldest non-active (non-audio if protected)
        let mut current_awake = tabs
            .iter()
            .filter(|t| t.sleep_state != TabSleepState::Hibernated)
            .count();

        if current_awake > settings.max_awake_tabs {
            for tab in &awake_candidates {
                if current_awake <= settings.max_awake_tabs {
                    break;
                }
                if settings.protect_audio_tabs && tab.is_playing_audio {
                    continue;
                }
                hibernated_set.insert(&tab.id);
                actions.push(RamGovernorAction::DeepHibernate {
                    tab_id: tab.id.clone(),
                });
                current_awake -= 1;
            }
        }

        // Tier 2b: Over total RAM target -> deep hibernate up to 4 oldest non-active silent tabs per tick
        if ram.total_ram_mb > settings.max_total_ram_mb as f64 {
            let mut evicted = 0usize;
            for tab in &awake_candidates {
                if evicted >= 4 {
                    break;
                }
                if hibernated_set.contains(tab.id.as_str()) {
                    continue;
                }
                if settings.protect_audio_tabs && tab.is_playing_audio {
                    continue;
                }
                hibernated_set.insert(&tab.id);
                actions.push(RamGovernorAction::DeepHibernate {
                    tab_id: tab.id.clone(),
                });
                evicted += 1;
            }
        }

        // Tier 1 & 2c: Idle time thresholds (respecting per-host sleep_fast policy)
        for tab in awake_candidates {
            if hibernated_set.contains(tab.id.as_str()) {
                continue;
            }
            let (tab_soft_ms, tab_deep_ms) = if policy_for(tab) == "sleep_fast" {
                (15_000_i64, 30_000_i64)
            } else {
                (soft_ms, deep_ms)
            };
            let idle = now_ms.saturating_sub(tab.last_active_ms);
            if tab.is_playing_audio && settings.protect_audio_tabs {
                // Keep audio alive, drop memory target to Low only (never TrySuspend)
                if tab.engine == CoreEngine::Chrome && tab.sleep_state == TabSleepState::Active && idle >= tab_soft_ms {
                    actions.push(RamGovernorAction::LowMemoryTarget {
                        tab_id: tab.id.clone(),
                    });
                }
                continue;
            }
            if idle >= tab_deep_ms {
                hibernated_set.insert(&tab.id);
                actions.push(RamGovernorAction::DeepHibernate {
                    tab_id: tab.id.clone(),
                });
            } else if idle >= tab_soft_ms && tab.sleep_state == TabSleepState::Active {
                actions.push(RamGovernorAction::SoftSuspend {
                    tab_id: tab.id.clone(),
                });
            }
        }

        // Tier 3: Idle Firefox Core teardown to 0 MB
        if ram.firefox_running {
            let any_ff_awake = tabs.iter().any(|t| {
                t.engine == CoreEngine::Firefox
                    && t.sleep_state != TabSleepState::Hibernated
                    && !hibernated_set.contains(t.id.as_str())
            });
            if !any_ff_awake
                && let Some(idle_since) = firefox_idle_since_ms
                && now_ms.saturating_sub(idle_since) >= (settings.firefox_idle_teardown_sec as i64) * 1000
            {
                actions.push(RamGovernorAction::TeardownFirefoxCore);
            }
        }

        actions
    }
}

/// Cross-platform OS process-tree memory inspector.
pub struct ProcessMemoryInspector;

impl ProcessMemoryInspector {
    pub fn sample(
        host_pid: u32,
        chrome_root_pids: &[u32],
        firefox_root_pids: &[u32],
        tabs: &[Tab],
        blocked_requests: u64,
        firefox_running: bool,
    ) -> RamSnapshot {
        #[cfg(target_os = "macos")]
        let (host_bytes, chrome_bytes, chrome_count) = macos_host_and_webkit_memory(host_pid);
        #[cfg(not(target_os = "macos"))]
        let (host_bytes, chrome_bytes, chrome_count) = {
            let hb = process_private_bytes(host_pid);
            let (cb, cc) = tree_memory_bytes(host_pid, chrome_root_pids, "msedgewebview2");
            (hb, cb, cc)
        };
        #[cfg(target_os = "macos")]
        let _ = chrome_root_pids;
        let (ff_bytes, ff_count) = if firefox_running && !firefox_root_pids.is_empty() {
            tree_memory_bytes(0, firefox_root_pids, "firefox")
        } else {
            (0, 0)
        };

        let host_mb = bytes_to_mb(host_bytes);
        let chrome_mb = bytes_to_mb(chrome_bytes);
        let ff_mb = bytes_to_mb(ff_bytes);

        let mut awake = 0usize;
        let mut suspended = 0usize;
        let mut hibernated = 0usize;
        for t in tabs {
            match t.sleep_state {
                TabSleepState::Active => awake += 1,
                TabSleepState::Suspended => suspended += 1,
                TabSleepState::Hibernated => hibernated += 1,
            }
        }

        #[cfg(target_os = "macos")]
        let primary_ram_available = chrome_count > 0 || awake == 0;
        #[cfg(not(target_os = "macos"))]
        let primary_ram_available = true;

        RamSnapshot {
            host_ram_mb: round2(host_mb),
            chrome_ram_mb: round2(chrome_mb),
            firefox_ram_mb: round2(ff_mb),
            total_ram_mb: round2(host_mb + chrome_mb + ff_mb),
            chrome_process_count: chrome_count,
            firefox_process_count: ff_count,
            awake_tabs: awake,
            suspended_tabs: suspended,
            hibernated_tabs: hibernated,
            firefox_running: firefox_running && ff_count > 0,
            blocked_requests,
            timestamp_ms: chrono::Utc::now().timestamp_millis(),
            primary_ram_available,
        }
    }

    pub fn collect_descendants(root_pids: &[u32]) -> Vec<u32> {
        let procs = snapshot_processes();
        let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
        for (pid, ppid, _) in &procs {
            children_map.entry(*ppid).or_default().push(*pid);
        }
        let mut visited = HashSet::new();
        let mut stack: Vec<u32> = root_pids.iter().copied().filter(|p| *p != 0).collect();
        while let Some(pid) = stack.pop() {
            if visited.insert(pid)
                && let Some(kids) = children_map.get(&pid)
            {
                stack.extend_from_slice(kids);
            }
        }
        visited.into_iter().collect()
    }

    pub fn trim_working_set(pids: &[u32]) -> usize {
        #[cfg(target_os = "windows")]
        {
            use windows::Win32::Foundation::CloseHandle;
            use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
            use windows::Win32::System::Threading::{
                OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
            };
            let mut trimmed = 0usize;
            for &pid in pids {
                if pid == 0 {
                    continue;
                }
                unsafe {
                    if let Ok(h) = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                        false,
                        pid,
                    ) {
                        if EmptyWorkingSet(h).is_ok() {
                            trimmed += 1;
                        }
                        let _ = CloseHandle(h);
                    }
                }
            }
            trimmed
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = pids;
            0
        }
    }
}

fn tree_memory_bytes(host_pid: u32, explicit_roots: &[u32], fallback_name_substr: &str) -> (u64, usize) {
    let procs = snapshot_processes();
    let mut children_map: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut roots: HashSet<u32> = explicit_roots.iter().copied().filter(|p| *p != 0).collect();

    for (pid, ppid, name) in &procs {
        children_map.entry(*ppid).or_default().push(*pid);
        if host_pid != 0 && *ppid == host_pid && name.to_ascii_lowercase().contains(fallback_name_substr) {
            roots.insert(*pid);
        }
    }

    let mut visited = HashSet::new();
    let mut stack: Vec<u32> = roots.into_iter().collect();
    while let Some(pid) = stack.pop() {
        if visited.insert(pid)
            && let Some(kids) = children_map.get(&pid)
        {
            stack.extend_from_slice(kids);
        }
    }

    let mut total = 0u64;
    let mut alive = 0usize;
    for pid in visited {
        let b = process_private_bytes(pid);
        if b > 0 {
            total += b;
            alive += 1;
        }
    }
    (total, alive)
}

fn bytes_to_mb(b: u64) -> f64 {
    b as f64 / (1024.0 * 1024.0)
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

#[cfg(target_os = "windows")]
fn snapshot_processes() -> Vec<(u32, u32, String)> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                out.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

#[cfg(target_os = "windows")]
fn process_private_bytes(pid: u32) -> u64 {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    unsafe {
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return 0;
        };
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let ok = GetProcessMemoryInfo(
            h,
            &mut pmc as *mut _ as *mut _,
            std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if ok {
            // PrivateUsage reflects committed private memory (avoids double-counting
            // shared OS DLL pages like msedge.dll across WebView2/Firefox child processes).
            pmc.PrivateUsage as u64
        } else {
            0
        }
    }
}

#[cfg(target_os = "linux")]
fn snapshot_processes() -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir("/proc") else {
        return out;
    };
    for entry in rd.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Ok(pid) = name.parse::<u32>() else {
            continue;
        };
        let stat_path = entry.path().join("stat");
        if let Ok(stat) = std::fs::read_to_string(stat_path)
            && let (Some(lp), Some(rp)) = (stat.find('('), stat.rfind(')'))
        {
            let comm = stat[lp + 1..rp].to_string();
            let rest: Vec<&str> = stat[rp + 2..].split_whitespace().collect();
            let ppid = rest.get(1).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
            out.push((pid, ppid, comm));
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn process_private_bytes(pid: u32) -> u64 {
    if let Ok(s) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup")) {
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("Pss:")
                && let Some(kb) = rest.split_whitespace().next().and_then(|v| v.parse::<u64>().ok())
            {
                return kb * 1024;
            }
        }
    }
    if let Ok(s) = std::fs::read_to_string(format!("/proc/{pid}/status")) {
        for line in s.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:")
                && let Some(kb) = rest.split_whitespace().next().and_then(|v| v.parse::<u64>().ok())
            {
                return kb * 1024;
            }
        }
    }
    0
}

#[cfg(target_os = "macos")]
fn macos_responsible_pid_fn() -> Option<unsafe extern "C" fn(libc::pid_t) -> libc::pid_t> {
    let sym = unsafe {
        libc::dlsym(
            libc::RTLD_NEXT,
            b"responsibility_get_pid_responsible_for_pid\0".as_ptr() as *const libc::c_char,
        )
    };
    if sym.is_null() {
        None
    } else {
        Some(unsafe {
            std::mem::transmute::<
                *mut libc::c_void,
                unsafe extern "C" fn(libc::pid_t) -> libc::pid_t,
            >(sym)
        })
    }
}

#[cfg(target_os = "macos")]
fn macos_host_and_webkit_memory(host_pid: u32) -> (u64, u64, usize) {
    let get_rpid = macos_responsible_pid_fn();
    let mut host_bytes = 0u64;
    let mut wk_bytes = 0u64;
    let mut wk_count = 0usize;
    if let Ok(output) = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,rss=,comm="])
        .output()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let (Some(p), Some(pp), Some(rss_s), Some(comm)) =
                (parts.next(), parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let (Ok(pid), Ok(ppid), Ok(rss_kb)) =
                (p.parse::<u32>(), pp.parse::<u32>(), rss_s.parse::<u64>())
            else {
                continue;
            };
            if pid == host_pid {
                host_bytes = rss_kb * 1024;
                continue;
            }
            if !comm.to_ascii_lowercase().contains("webkit") {
                continue;
            }
            let responsible_matches = get_rpid
                .map(|f| unsafe { f(pid as libc::pid_t) } == host_pid as libc::pid_t)
                .unwrap_or(false);
            if responsible_matches || ppid == host_pid {
                wk_bytes += rss_kb * 1024;
                wk_count += 1;
            }
        }
    }
    if host_bytes == 0 {
        host_bytes = process_private_bytes(host_pid);
    }
    (host_bytes, wk_bytes, wk_count)
}

#[cfg(target_os = "macos")]
fn snapshot_processes() -> Vec<(u32, u32, String)> {
    let mut out = Vec::new();
    if let Ok(output) = std::process::Command::new("ps")
        .args(["-axo", "pid=,ppid=,comm="])
        .output()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            if let (Some(p), Some(pp), Some(comm)) = (parts.next(), parts.next(), parts.next())
                && let (Ok(pid), Ok(ppid)) = (p.parse::<u32>(), pp.parse::<u32>())
            {
                out.push((pid, ppid, comm.to_string()));
            }
        }
    }
    out
}

#[cfg(target_os = "macos")]
fn process_private_bytes(pid: u32) -> u64 {
    if let Ok(output) = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &pid.to_string()])
        .output()
    {
        let text = String::from_utf8_lossy(&output.stdout);
        if let Ok(kb) = text.trim().parse::<u64>() {
            return kb * 1024;
        }
    }
    0
}
