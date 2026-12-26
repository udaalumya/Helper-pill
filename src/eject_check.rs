use std::path::Path;

use crate::slow_pc::{friendly_app_name, is_windows_system_process};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovableDrive {
    pub letter: char,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EjectBlocker {
    pub app_name: String,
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

/// Extracts `(Option<pid>, process_name)` from a Kernel-PnP Event 225 XML string.
pub fn parse_kernel_pnp_225_xml(xml: &str) -> Option<(Option<u32>, String)> {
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
    Some((pid, file_name.to_string()))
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
        pid,
        detail: detail.to_string(),
        is_system,
    }
}

pub fn build_eject_summary(
    drive_letter: char,
    ejected: bool,
    blockers: &[EjectBlocker],
) -> String {
    if ejected {
        format!("Ejected {drive_letter}: safely.")
    } else if !blockers.is_empty() {
        format!("{drive_letter}: may be in use by:")
    } else {
        format!("{drive_letter}: may be in use by an open folder or background handle.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_kernel_pnp_225_xml() {
        let xml = r#"<Event><EventData><Data Name='ProcessId'>4128</Data><Data Name='ProcessName'>\Device\HarddiskVolume3\Windows\System32\notepad.exe</Data></EventData></Event>"#;
        let parsed = parse_kernel_pnp_225_xml(xml).unwrap();
        assert_eq!(parsed.0, Some(4128));
        assert_eq!(parsed.1, "notepad.exe");
    }

    #[test]
    fn builds_honest_summary_messages() {
        assert_eq!(
            build_eject_summary('F', true, &[]),
            "Ejected F: safely."
        );
        assert_eq!(
            build_eject_summary('F', false, &[]),
            "F: may be in use by an open folder or background handle."
        );
        let b = vec![make_blocker("notepad.exe", Some(1234), "Open file")];
        assert!(!b[0].is_system);
        assert_eq!(build_eject_summary('F', false, &b), "F: may be in use by:");
    }
}
