use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind,
};

use crate::recent_files::format_size;

#[derive(Debug, Clone)]
pub struct ProcessSample {
    pub pid: u32,
    pub name: String,
    pub exe_path: Option<PathBuf>,
    pub memory_bytes: u64,
    pub cpu_percent: f32,
}

#[derive(Debug, Clone)]
pub struct AppUsage {
    pub display_name: String,
    pub exe_path: Option<PathBuf>,
    pub memory_bytes: u64,
    pub cpu_percent: f32,
    pub pids: Vec<u32>,
    pub is_system: bool,
}

#[derive(Debug, Clone)]
pub struct SlowPcReport {
    pub summary: String,
    pub top_memory: Vec<AppUsage>,
    pub top_cpu: Vec<AppUsage>,
}

/// Returns true for Windows system/core processes that must never be offered a Close button.
pub fn is_windows_system_process(name: &str, _exe_path: Option<&Path>, pid: u32) -> bool {
    if pid <= 4 {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "system"
            | "system idle process"
            | "idle"
            | "registry"
            | "memory compression"
            | "smss.exe"
            | "csrss.exe"
            | "wininit.exe"
            | "services.exe"
            | "lsass.exe"
            | "lsm.exe"
            | "svchost.exe"
            | "winlogon.exe"
            | "dwm.exe"
            | "fontdrvhost.exe"
            | "sihost.exe"
            | "taskhostw.exe"
            | "ctfmon.exe"
            | "conhost.exe"
            | "audiodg.exe"
            | "spoolsv.exe"
            | "searchindexer.exe"
            | "securityhealthservice.exe"
            | "msmpeng.exe"
            | "nissrv.exe"
            | "explorer.exe"
            | "shellexperiencehost.exe"
            | "startmenuexperiencehost.exe"
            | "searchhost.exe"
            | "runtimebroker.exe"
            | "dllhost.exe"
            | "wudfhost.exe"
            | "dashost.exe"
            | "smartscreen.exe"
            | "helper-pill.exe"
    )
}

pub fn friendly_app_name(exe_name: &str) -> String {
    let lower = exe_name.to_ascii_lowercase();
    match lower.as_str() {
        "chrome.exe" => "Google Chrome".to_string(),
        "msedge.exe" => "Microsoft Edge".to_string(),
        "firefox.exe" => "Mozilla Firefox".to_string(),
        "brave.exe" => "Brave".to_string(),
        "code.exe" => "VS Code".to_string(),
        "notepad.exe" => "Notepad".to_string(),
        "windowsterminal.exe" => "Windows Terminal".to_string(),
        "powershell.exe" | "pwsh.exe" => "PowerShell".to_string(),
        "devenv.exe" => "Visual Studio".to_string(),
        "discord.exe" => "Discord".to_string(),
        "slack.exe" => "Slack".to_string(),
        "teams.exe" | "ms-teams.exe" => "Microsoft Teams".to_string(),
        "spotify.exe" => "Spotify".to_string(),
        "winword.exe" => "Microsoft Word".to_string(),
        "excel.exe" => "Microsoft Excel".to_string(),
        "outlook.exe" | "olk.exe" => "Outlook".to_string(),
        "antigravity.exe" => "Antigravity".to_string(),
        _ => {
            let stripped = exe_name
                .strip_suffix(".exe")
                .or_else(|| exe_name.strip_suffix(".EXE"))
                .unwrap_or(exe_name);
            let mut chars = stripped.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => exe_name.to_string(),
            }
        }
    }
}

/// Groups individual processes by application executable name.
pub fn group_processes(samples: &[ProcessSample]) -> Vec<AppUsage> {
    let mut map: HashMap<String, AppUsage> = HashMap::new();

    for s in samples {
        let key = s.name.to_ascii_lowercase();
        let sys = is_windows_system_process(&s.name, s.exe_path.as_deref(), s.pid);
        let entry = map.entry(key).or_insert_with(|| AppUsage {
            display_name: friendly_app_name(&s.name),
            exe_path: s.exe_path.clone(),
            memory_bytes: 0,
            cpu_percent: 0.0,
            pids: Vec::new(),
            is_system: sys,
        });
        if entry.exe_path.is_none() {
            entry.exe_path = s.exe_path.clone();
        }
        entry.memory_bytes = entry.memory_bytes.saturating_add(s.memory_bytes);
        entry.cpu_percent += s.cpu_percent;
        entry.pids.push(s.pid);
        entry.is_system = entry.is_system || sys;
    }

    map.into_values().collect()
}

/// Produces top-3 memory, top-3 CPU, and one plain-English summary sentence.
pub fn analyze_slow_pc(
    samples: &[ProcessSample],
    total_memory: u64,
    used_memory: u64,
) -> SlowPcReport {
    let grouped = group_processes(samples);

    let mut by_mem = grouped.clone();
    by_mem.sort_by(|a, b| {
        b.memory_bytes
            .cmp(&a.memory_bytes)
            .then_with(|| a.display_name.cmp(&b.display_name))
    });
    by_mem.truncate(3);

    let mut by_cpu = grouped;
    by_cpu.sort_by(|a, b| {
        b.cpu_percent
            .total_cmp(&a.cpu_percent)
            .then_with(|| b.memory_bytes.cmp(&a.memory_bytes))
    });
    by_cpu.truncate(3);

    let mem_pct = if total_memory > 0 {
        ((used_memory as f64 / total_memory as f64) * 100.0).round() as u64
    } else {
        0
    };

    let summary = match (by_cpu.first(), by_mem.first()) {
        (Some(top_c), Some(_top_m)) if top_c.cpu_percent >= 25.0 => format!(
            "{} is using the most CPU ({:.0}%), and {}% of memory is in use.",
            top_c.display_name, top_c.cpu_percent, mem_pct
        ),
        (_, Some(top_m)) if mem_pct >= 80 => format!(
            "{}% of memory is in use, led by {} ({}).",
            mem_pct,
            top_m.display_name,
            format_size(top_m.memory_bytes)
        ),
        (Some(top_c), Some(top_m)) => format!(
            "{} uses the most memory ({}) and {} leads CPU ({:.1}%).",
            top_m.display_name,
            format_size(top_m.memory_bytes),
            top_c.display_name,
            top_c.cpu_percent
        ),
        _ => "No active apps found.".to_string(),
    };

    SlowPcReport {
        summary,
        top_memory: by_mem,
        top_cpu: by_cpu,
    }
}

/// Captures two sysinfo snapshots 350ms apart so CPU % is accurate and normalized
/// to 0..100% across all logical cores (matching Windows Task Manager).
pub fn sample_slow_pc() -> SlowPcReport {
    let Ok(mut sys) = System::new() else {
        return SlowPcReport {
            summary: "Unable to read system processes.".to_string(),
            top_memory: Vec::new(),
            top_cpu: Vec::new(),
        };
    };
    sys.refresh_cpu_list(CpuRefreshKind::nothing());
    let kind = ProcessRefreshKind::nothing()
        .with_memory()
        .with_cpu()
        .with_exe(UpdateKind::OnlyIfNotSet);
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    std::thread::sleep(std::time::Duration::from_millis(350));
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    sys.refresh_memory_specifics(MemoryRefreshKind::nothing().with_ram());

    let num_cpus = sys.cpus().len().max(1) as f32;
    let samples: Vec<ProcessSample> = sys
        .processes()
        .values()
        .filter(|p| p.pid().as_u32() > 0)
        .map(|p| ProcessSample {
            pid: p.pid().as_u32(),
            name: p.name().to_string_lossy().into_owned(),
            exe_path: p.exe().map(|e| e.to_path_buf()),
            memory_bytes: p.memory(),
            cpu_percent: (p.cpu_usage() / num_cpus).clamp(0.0, 100.0),
        })
        .collect();

    analyze_slow_pc(&samples, sys.total_memory(), sys.used_memory())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_multi_process_apps_and_picks_top_three() {
        let samples = vec![
            ProcessSample {
                pid: 100,
                name: "chrome.exe".into(),
                exe_path: None,
                memory_bytes: 400 * 1024 * 1024,
                cpu_percent: 4.0,
            },
            ProcessSample {
                pid: 101,
                name: "chrome.exe".into(),
                exe_path: None,
                memory_bytes: 600 * 1024 * 1024,
                cpu_percent: 8.5,
            },
            ProcessSample {
                pid: 200,
                name: "Code.exe".into(),
                exe_path: None,
                memory_bytes: 700 * 1024 * 1024,
                cpu_percent: 3.0,
            },
            ProcessSample {
                pid: 300,
                name: "notepad.exe".into(),
                exe_path: None,
                memory_bytes: 40 * 1024 * 1024,
                cpu_percent: 0.2,
            },
            ProcessSample {
                pid: 400,
                name: "svchost.exe".into(),
                exe_path: None,
                memory_bytes: 200 * 1024 * 1024,
                cpu_percent: 30.0,
            },
        ];

        let report = analyze_slow_pc(&samples, 16 * 1024 * 1024 * 1024, 8 * 1024 * 1024 * 1024);
        assert_eq!(report.top_memory.len(), 3);
        assert_eq!(report.top_memory[0].display_name, "Google Chrome");
        assert_eq!(report.top_memory[0].pids, vec![100, 101]);
        assert_eq!(report.top_memory[1].display_name, "VS Code");
        assert_eq!(report.top_memory[2].display_name, "Svchost");
        assert!(report.top_memory[2].is_system);

        assert_eq!(report.top_cpu.len(), 3);
        assert_eq!(report.top_cpu[0].display_name, "Svchost");
        assert_eq!(report.top_cpu[1].display_name, "Google Chrome");
        assert!(report.summary.contains("Svchost"));
    }

    #[test]
    fn system_processes_are_protected_while_user_apps_are_not() {
        assert!(is_windows_system_process("System", None, 4));
        assert!(is_windows_system_process("svchost.exe", None, 1200));
        assert!(is_windows_system_process("dwm.exe", None, 900));
        assert!(is_windows_system_process("explorer.exe", None, 2200));
        assert!(!is_windows_system_process("notepad.exe", None, 4500));
        assert!(!is_windows_system_process("chrome.exe", None, 5500));
    }
}
