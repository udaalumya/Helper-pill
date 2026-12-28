use std::path::{Path, PathBuf};

use crate::slow_pc::{friendly_app_name, is_windows_system_process};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovableDrive {
    pub letter: char,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjectBlocker {
    pub app_name: String,
    pub exe_path: Option<PathBuf>,
    pub pid: Option<u32>,
    pub detail: String,
    pub is_system: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjectCheckResult {
    pub drive_letter: char,
    pub ejected: bool,
    pub message: String,
    pub blockers: Vec<EjectBlocker>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelPnp225Event {
    pub pid: Option<u32>,
    pub process_name: String,
    pub device_instance: Option<String>,
    pub system_time: Option<String>,
}

/// Extracts structured fields from a Kernel-PnP Event 225 XML string.
pub fn parse_kernel_pnp_225_event(xml: &str) -> Option<KernelPnp225Event> {
    let pid = extract_xml_data(xml, "ProcessId").and_then(|s| s.trim().parse::<u32>().ok());
    let proc_path = extract_xml_data(xml, "ProcessName")?;
    let trimmed = proc_path.trim();
    if trimmed.is_empty() {
        return None;
    }
    let file_name = Path::new(trimmed)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(trimmed);
    let device_instance = extract_xml_data(xml, "DeviceInstance")
        .map(|s| s.trim().replace("&amp;", "&"))
        .filter(|s| !s.is_empty());
    let system_time = extract_xml_attr(xml, "TimeCreated", "SystemTime")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    Some(KernelPnp225Event {
        pid,
        process_name: file_name.to_string(),
        device_instance,
        system_time,
    })
}

/// Returns `true` only if `event` occurred at or after `attempt_start_utc` and
/// its `DeviceInstance` matches one of `target_instance_ids` (case-insensitive).
pub fn matches_eject_attempt(
    event: &KernelPnp225Event,
    target_instance_ids: &[String],
    attempt_start_utc: &str,
) -> bool {
    if target_instance_ids.is_empty() {
        return false;
    }
    let Some(dev) = event.device_instance.as_deref() else {
        return false;
    };
    if !target_instance_ids
        .iter()
        .any(|id| id.eq_ignore_ascii_case(dev))
    {
        return false;
    }
    let Some(ev_time) = event.system_time.as_deref().and_then(parse_utc_timestamp) else {
        return false;
    };
    let Some(start_time) = parse_utc_timestamp(attempt_start_utc) else {
        return false;
    };
    ev_time >= start_time
}

/// Eject is only considered safe when `CM_Request_Device_EjectW` returns `CR_SUCCESS`
/// with no veto type (`PNP_VetoTypeUnknown` == 0) and an empty veto name.
pub fn is_clean_eject_result(
    cr_is_success: bool,
    veto_type_raw: i32,
    veto_name_empty: bool,
) -> bool {
    cr_is_success && veto_type_raw == 0 && veto_name_empty
}

fn parse_utc_timestamp(s: &str) -> Option<(u32, u32, u32, u32, u32, u32, u32)> {
    // Expected: YYYY-MM-DDTHH:MM:SS[.fffffff]Z
    let s = s.trim().strip_suffix('Z')?;
    let (date_part, time_part) = s.split_once('T')?;
    let mut dp = date_part.split('-');
    let year: u32 = dp.next()?.parse().ok()?;
    let month: u32 = dp.next()?.parse().ok()?;
    let day: u32 = dp.next()?.parse().ok()?;
    if dp.next().is_some() {
        return None;
    }
    let (hms, frac) = match time_part.split_once('.') {
        Some((h, f)) => (h, f),
        None => (time_part, ""),
    };
    let mut tp = hms.split(':');
    let hour: u32 = tp.next()?.parse().ok()?;
    let min: u32 = tp.next()?.parse().ok()?;
    let sec: u32 = tp.next()?.parse().ok()?;
    if tp.next().is_some() {
        return None;
    }
    let mut subsec = 0u32;
    let mut mult = 1_000_000u32;
    for b in frac.bytes().take(7) {
        if !b.is_ascii_digit() {
            return None;
        }
        subsec += ((b - b'0') as u32) * mult;
        mult /= 10;
    }
    Some((year, month, day, hour, min, sec, subsec))
}

fn extract_xml_attr<'a>(xml: &'a str, tag: &str, attr: &str) -> Option<&'a str> {
    let tag_open = format!("<{tag}");
    let tag_start = xml.find(&tag_open)?;
    let rest = &xml[tag_start + tag_open.len()..];
    let tag_end = rest.find('>')?;
    let attrs = &rest[..tag_end];
    for quote in ['\'', '"'] {
        let pat = format!("{attr}={quote}");
        if let Some(pos) = attrs.find(&pat) {
            let val_start = pos + pat.len();
            if let Some(end) = attrs[val_start..].find(quote) {
                return Some(&attrs[val_start..val_start + end]);
            }
        }
    }
    None
}

fn extract_xml_data<'a>(xml: &'a str, name_attr: &str) -> Option<&'a str> {
    let single = format!("Name='{name_attr}'>");
    let double = format!("Name=\"{name_attr}\">");
    let start = xml
        .find(&single)
        .map(|i| i + single.len())
        .or_else(|| xml.find(&double).map(|i| i + double.len()))?;
    let rest = &xml[start..];
    let end = rest.find("</Data>")?;
    Some(&rest[..end])
}

pub fn make_blocker(raw_name: &str, pid: Option<u32>, detail: &str) -> EjectBlocker {
    let is_system = is_windows_system_process(raw_name, None, pid.unwrap_or(9999));
    EjectBlocker {
        app_name: friendly_app_name(raw_name),
        exe_path: None,
        pid,
        detail: detail.to_string(),
        is_system,
    }
}

pub fn has_resolved_file_or_folder(detail: &str) -> bool {
    let trimmed = detail.trim();
    !trimmed.is_empty() && trimmed != "Open file on drive" && trimmed != "Eject veto log"
}

pub fn is_ejectable_bus_and_media(
    drive_type: u32,
    bus_type: i32,
    has_mounted_volume: bool,
) -> bool {
    const DRIVE_REMOVABLE_VAL: u32 = 2;
    const DRIVE_FIXED_VAL: u32 = 3;
    const BUS_1394: i32 = 4;
    const BUS_USB: i32 = 7;
    const BUS_SD: i32 = 12;
    const BUS_MMC: i32 = 13;

    if !has_mounted_volume {
        return false;
    }
    if drive_type != DRIVE_REMOVABLE_VAL && drive_type != DRIVE_FIXED_VAL {
        return false;
    }
    matches!(bus_type, BUS_USB | BUS_SD | BUS_MMC | BUS_1394)
}

pub fn parse_eject_helper_output(raw: &str) -> Vec<EjectBlocker> {
    let mut out = Vec::new();
    for line in raw.lines() {
        let mut parts = line.splitn(3, '\t');
        let Some(exe) = parts.next().map(str::trim).filter(|s| !s.is_empty()) else {
            continue;
        };
        let pid = parts.next().and_then(|s| s.trim().parse::<u32>().ok());
        let detail = parts.next().map(str::trim).unwrap_or("");
        if !out
            .iter()
            .any(|b: &EjectBlocker| b.pid == pid && b.app_name == friendly_app_name(exe))
        {
            out.push(make_blocker(exe, pid, detail));
        }
    }
    out
}

/// Parses the framed response sent over the named pipe by `eject_helper.exe`.
/// Returns `Ok(blockers)` only when the helper exited with code `0` and sent the `OK` header.
/// Any missing header, `ERR` header, or non-zero exit code returns `Err(reason)`.
pub fn parse_helper_pipe_response(
    raw: &str,
    exit_code: Option<u32>,
) -> Result<Vec<EjectBlocker>, String> {
    if let Some(code) = exit_code {
        if code != 0 {
            return Err(format!("helper exited with code {code}"));
        }
    }
    let normalized = raw.replace("\r\n", "\n");
    let Some((first_line, body)) = normalized.split_once('\n').or_else(|| {
        if normalized == "OK" {
            Some(("OK", ""))
        } else {
            None
        }
    }) else {
        return Err("incomplete response".to_string());
    };
    if first_line == "OK" {
        Ok(parse_eject_helper_output(body))
    } else if let Some(msg) = first_line.strip_prefix("ERR\t") {
        let clean = msg.trim();
        if clean.is_empty() {
            Err("helper reported an error".to_string())
        } else {
            Err(clean.to_string())
        }
    } else {
        Err("invalid response".to_string())
    }
}

pub fn build_eject_failure_summary(reason: &str) -> String {
    format!("Admin check failed ({reason}). Don't unplug.")
}

pub fn build_eject_summary_with_admin(
    drive_letter: char,
    ejected: bool,
    blockers: &[EjectBlocker],
    admin_checked: bool,
) -> String {
    if ejected {
        format!("Ejected {drive_letter}: safely.")
    } else if !blockers.is_empty() {
        format!("{drive_letter}: may be in use by:")
    } else if admin_checked {
        "Windows is using it, but no app could be identified. Don't unplug.".to_string()
    } else {
        format!("{drive_letter}: couldn't be ejected. Find what's using it to check open files.")
    }
}

pub fn build_eject_summary(
    drive_letter: char,
    ejected: bool,
    blockers: &[EjectBlocker],
) -> String {
    build_eject_summary_with_admin(drive_letter, ejected, blockers, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kernel_pnp_225_xml() {
        let xml = r#"<Event><EventData><Data Name='ProcessId'>4128</Data><Data Name='ProcessName'>\Device\HarddiskVolume3\Windows\System32\notepad.exe</Data></EventData></Event>"#;
        let parsed = parse_kernel_pnp_225_event(xml).unwrap();
        assert_eq!(parsed.pid, Some(4128));
        assert_eq!(parsed.process_name, "notepad.exe");
    }

    #[test]
    fn builds_honest_summary_messages() {
        assert_eq!(
            build_eject_summary('F', true, &[]),
            "Ejected F: safely."
        );
        assert_eq!(
            build_eject_summary('F', false, &[]),
            "F: couldn't be ejected. Find what's using it to check open files."
        );
        assert_eq!(
            build_eject_summary_with_admin('F', false, &[], true),
            "Windows is using it, but no app could be identified. Don't unplug."
        );
        let parsed = parse_eject_helper_output("Code.exe\t1234\tM:\\notes.txt\n");
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].pid, Some(1234));
        assert_eq!(parsed[0].detail, "M:\\notes.txt");
        let b = vec![make_blocker("notepad.exe", Some(1234), "Open file")];
        assert!(!b[0].is_system);
        assert_eq!(build_eject_summary('F', false, &b), "F: may be in use by:");
    }

    #[test]
    fn kernel_pnp_225_only_matches_current_attempt_and_selected_device() {
        let xml = r#"<Event><System><TimeCreated SystemTime='2026-12-27T11:45:12.5000000Z'/></System><EventData><Data Name='ProcessId'>4128</Data><Data Name='ProcessName'>\Device\HarddiskVolume3\Windows\System32\notepad.exe</Data><Data Name='DeviceInstance'>USBSTOR\DISK&amp;VEN_SANDISK\1234&amp;0</Data></EventData></Event>"#;
        let ev = parse_kernel_pnp_225_event(xml).unwrap();
        let targets = vec![r"USBSTOR\DISK&VEN_SANDISK\1234&0".to_string()];

        // Matches when timestamp >= attempt start and device matches (case-insensitive)
        assert!(matches_eject_attempt(&ev, &targets, "2026-12-27T11:45:12.0Z"));

        // Rejects stale event from before the current attempt
        assert!(!matches_eject_attempt(
            &ev,
            &targets,
            "2026-12-27T11:45:13.0000000Z"
        ));

        // Rejects event for a different device
        let other = vec![r"USBSTOR\DISK&amp;VEN_KINGSTON\9999&amp;0".to_string()];
        assert!(!matches_eject_attempt(&ev, &other, "2026-12-27T11:45:10.0Z"));

        // Rejects event when device instance is missing
        let mut no_dev = ev.clone();
        no_dev.device_instance = None;
        assert!(!matches_eject_attempt(
            &no_dev,
            &targets,
            "2026-12-27T11:45:10.0Z"
        ));
    }

    #[test]
    fn eject_success_requires_cr_success_and_no_veto() {
        assert!(is_clean_eject_result(true, 0, true));
        assert!(!is_clean_eject_result(false, 0, true));
        assert!(!is_clean_eject_result(true, 6, true));
        assert!(!is_clean_eject_result(true, 0, false));
        // When unsure/not cleanly ejected, summary must never say safe to unplug.
        let msg = build_eject_summary('E', false, &[]);
        assert!(!msg.to_lowercase().contains("safely"));
    }

    #[test]
    fn filters_drives_by_connection_type_and_mounted_media() {
        // Camera card (removable + USB + media present) -> shown
        assert!(is_ejectable_bus_and_media(2, 7, true));
        // External USB HDD/SSD (fixed + USB + media present) -> shown
        assert!(is_ejectable_bus_and_media(3, 7, true));
        // Built-in SD/MMC card reader with card -> shown
        assert!(is_ejectable_bus_and_media(2, 12, true));
        // Internal SATA / NVMe drives -> hidden
        assert!(!is_ejectable_bus_and_media(3, 11, true));
        assert!(!is_ejectable_bus_and_media(3, 17, true));
        // Empty USB card reader slots -> hidden
        assert!(!is_ejectable_bus_and_media(2, 7, false));
    }

    #[test]
    fn recognizes_unresolved_vs_resolved_blocker_details() {
        assert!(!has_resolved_file_or_folder("Open file on drive"));
        assert!(!has_resolved_file_or_folder("Eject veto log"));
        assert!(!has_resolved_file_or_folder(""));
        assert!(has_resolved_file_or_folder("Video-75730.mp4"));
        assert!(has_resolved_file_or_folder(r"I:\DCIM\100EOS7D\clip.mp4"));
    }

    #[test]
    fn helper_pipe_response_distinguishes_failed_from_nothing_found() {
        let empty_ok = parse_helper_pipe_response("OK\n", Some(0)).unwrap();
        assert!(empty_ok.is_empty());

        let found = parse_helper_pipe_response("OK\nvlc.exe\t1234\tI:\\clip.mp4\n", Some(0)).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].detail, r"I:\clip.mp4");

        // Missing header / truncated -> failed, NOT nothing found
        assert!(parse_helper_pipe_response("", Some(0)).is_err());
        assert!(parse_helper_pipe_response("vlc.exe\t1234\tI:\\clip.mp4\n", Some(0)).is_err());

        // Non-zero exit code -> failed even if OK header was written
        assert!(parse_helper_pipe_response("OK\n", Some(1)).is_err());

        // Explicit ERR header -> preserves reason
        assert_eq!(
            parse_helper_pipe_response("ERR\tinvalid drive\n", Some(0)).unwrap_err(),
            "invalid drive"
        );

        let fail_msg = build_eject_failure_summary("timed out");
        assert!(fail_msg.to_lowercase().contains("failed"));
        assert!(!fail_msg.to_lowercase().contains("safely"));
    }
}
