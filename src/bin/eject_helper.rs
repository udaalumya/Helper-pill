#![windows_subsystem = "windows"]

use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::mem::size_of;
use std::os::windows::io::AsRawHandle;
use std::path::Path;

use windows::core::{w, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, DUPLICATE_HANDLE_OPTIONS,
    ERROR_INSUFFICIENT_BUFFER, HANDLE, MAX_PATH,
};
use windows::Win32::Storage::FileSystem::{
    GetFileType, GetFinalPathNameByHandleW, FILE_TYPE_DISK, VOLUME_NAME_DOS,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Module32NextW, Process32FirstW, Process32NextW,
    MODULEENTRY32W, PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, QueryFullProcessImageNameW, PROCESS_DUP_HANDLE,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};

const SYSTEM_EXTENDED_HANDLE_INFORMATION: u32 = 64;
const STATUS_INFO_LENGTH_MISMATCH: i32 = 0xC0000004u32 as i32;

type NtQuerySystemInformationFn =
    unsafe extern "system" fn(u32, *mut c_void, u32, *mut u32) -> i32;

#[repr(C)]
#[derive(Clone, Copy)]
struct SystemHandleTableEntryInfoEx {
    object: usize,
    unique_process_id: usize,
    handle_value: usize,
    granted_access: u32,
    creator_backtrace_index: u16,
    object_type_index: u16,
    handle_attributes: u32,
    reserved: u32,
}

#[repr(C)]
struct SystemHandleInformationEx {
    number_of_handles: usize,
    reserved: usize,
}

const PIPE_PREFIX: &str = r"\\.\pipe\helper_pill_eject_";

fn main() {
    let mut drive_letter: Option<char> = None;
    let mut pipe_name: Option<String> = None;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--drive" => {
                if let Some(val) = args.next() {
                    if val.len() == 1 && val.as_bytes()[0].is_ascii_alphabetic() {
                        drive_letter = Some(val.as_bytes()[0].to_ascii_uppercase() as char);
                    }
                }
            }
            "--pipe" => {
                pipe_name = args.next();
            }
            _ => {}
        }
    }

    let Some(pipe) = pipe_name.filter(|p| is_valid_pipe_name(p)) else {
        std::process::exit(1);
    };

    let Some(drive) = drive_letter else {
        let _ = write_pipe_payload(&pipe, &format_err_response("invalid drive letter"));
        std::process::exit(1);
    };

    let findings = inspect_drive_usage(drive);
    let payload = format_ok_response(&findings);
    if write_pipe_payload(&pipe, &payload).is_err() {
        std::process::exit(1);
    }
}

/// Accepts only our exact named-pipe prefix with strictly alphanumeric/underscore suffix.
fn is_valid_pipe_name(name: &str) -> bool {
    let Some(suffix) = name.strip_prefix(PIPE_PREFIX) else {
        return false;
    };
    !suffix.is_empty()
        && suffix.len() <= 64
        && suffix
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn format_ok_response(findings: &[(String, u32, String)]) -> String {
    let mut out = String::from("OK\n");
    for (exe_name, pid, detail) in findings {
        let clean_exe = exe_name.replace(['\t', '\r', '\n'], " ");
        let clean_detail = detail.replace(['\t', '\r', '\n'], " ");
        out.push_str(&format!("{clean_exe}\t{pid}\t{clean_detail}\n"));
    }
    out
}

fn format_err_response(reason: &str) -> String {
    let clean = reason.replace(['\t', '\r', '\n'], " ");
    format!("ERR\t{clean}\n")
}

fn write_pipe_payload(pipe_name: &str, payload: &str) -> io::Result<()> {
    let mut f = OpenOptions::new().write(true).open(pipe_name)?;
    f.write_all(payload.as_bytes())?;
    f.flush()
}

fn inspect_drive_usage(drive: char) -> Vec<(String, u32, String)> {
    let prefix = format!("{}:\\", drive.to_ascii_uppercase());
    let mut by_pid: HashMap<u32, (String, String)> = HashMap::new();

    collect_processes_and_modules_on_drive(&prefix, &mut by_pid);
    collect_open_file_handles_on_drive(&prefix, &mut by_pid);

    let mut list: Vec<(String, u32, String)> = by_pid
        .into_iter()
        .map(|(pid, (exe, path))| (exe, pid, path))
        .collect();
    list.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()).then(a.1.cmp(&b.1)));
    list
}

fn record_match(by_pid: &mut HashMap<u32, (String, String)>, pid: u32, exe_name: String, path: String) {
    by_pid
        .entry(pid)
        .and_modify(|(_, existing_path)| {
            // Prefer a more specific file/subfolder path over bare drive root "X:\"
            if existing_path.len() <= 3 && path.len() > 3 {
                *existing_path = path.clone();
            }
        })
        .or_insert((exe_name, path));
}

fn normalize_dos_path(raw: &str) -> String {
    raw.strip_prefix(r"\\?\").unwrap_or(raw).to_string()
}

fn starts_with_drive_prefix(path: &str, prefix_upper: &str) -> bool {
    path.len() >= 3 && path[..3].eq_ignore_ascii_case(prefix_upper)
}

fn query_process_exe_name(pid: u32) -> Option<(String, String)> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize * 2];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            h,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(h);
        if !ok || len == 0 {
            return None;
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        let name = Path::new(&full)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(&full)
            .to_string();
        Some((name, full))
    }
}

fn collect_processes_and_modules_on_drive(
    prefix_upper: &str,
    by_pid: &mut HashMap<u32, (String, String)>,
) {
    let current_pid = std::process::id();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return;
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                let pid = pe.th32ProcessID;
                if pid > 4 && pid != current_pid {
                    let proc_len = pe
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(pe.szExeFile.len());
                    let fallback_name = String::from_utf16_lossy(&pe.szExeFile[..proc_len]);

                    if let Some((exe_name, full_exe)) = query_process_exe_name(pid) {
                        if starts_with_drive_prefix(&full_exe, prefix_upper) {
                            record_match(by_pid, pid, exe_name.clone(), full_exe);
                        }
                        if let Some(mod_path) = find_loaded_module_on_drive(pid, prefix_upper) {
                            record_match(by_pid, pid, exe_name, mod_path);
                        }
                    } else if let Some(mod_path) = find_loaded_module_on_drive(pid, prefix_upper) {
                        record_match(by_pid, pid, fallback_name, mod_path);
                    }
                }
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
}

fn find_loaded_module_on_drive(pid: u32, prefix_upper: &str) -> Option<String> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid).ok()?;
        let mut me = MODULEENTRY32W {
            dwSize: size_of::<MODULEENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if Module32FirstW(snap, &mut me).is_ok() {
            loop {
                let len = me
                    .szExePath
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(me.szExePath.len());
                let mod_path = String::from_utf16_lossy(&me.szExePath[..len]);
                if starts_with_drive_prefix(&mod_path, prefix_upper) {
                    found = Some(mod_path);
                    break;
                }
                if Module32NextW(snap, &mut me).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

fn collect_open_file_handles_on_drive(
    prefix_upper: &str,
    by_pid: &mut HashMap<u32, (String, String)>,
) {
    unsafe {
        let Ok(ntdll) = GetModuleHandleW(w!("ntdll.dll")) else {
            return;
        };
        let Some(proc_addr) = GetProcAddress(ntdll, windows::core::s!("NtQuerySystemInformation"))
        else {
            return;
        };
        let nt_query: NtQuerySystemInformationFn = std::mem::transmute(proc_addr);

        // Open our own exe briefly to identify the OS-specific File object_type_index.
        let Ok(probe_file) = std::env::current_exe().and_then(File::open) else {
            return;
        };
        let probe_handle_val = probe_file.as_raw_handle() as usize;
        let current_pid = std::process::id() as usize;

        let mut buf_size: usize = 1024 * 1024;
        let mut buf: Vec<u8> = vec![0u8; buf_size];
        loop {
            let mut needed: u32 = 0;
            let status = nt_query(
                SYSTEM_EXTENDED_HANDLE_INFORMATION,
                buf.as_mut_ptr() as *mut c_void,
                buf.len() as u32,
                &mut needed,
            );
            if status == STATUS_INFO_LENGTH_MISMATCH {
                buf_size = (needed as usize).max(buf_size * 2).saturating_add(65536);
                buf.resize(buf_size, 0);
                continue;
            }
            if status < 0 {
                return;
            }
            break;
        }

        if buf.len() < size_of::<SystemHandleInformationEx>() {
            return;
        }
        let header = &*(buf.as_ptr() as *const SystemHandleInformationEx);
        let entries_ptr = buf
            .as_ptr()
            .add(size_of::<SystemHandleInformationEx>())
            as *const SystemHandleTableEntryInfoEx;
        let max_entries = (buf.len() - size_of::<SystemHandleInformationEx>())
            / size_of::<SystemHandleTableEntryInfoEx>();
        let count = header.number_of_handles.min(max_entries);
        let entries = std::slice::from_raw_parts(entries_ptr, count);

        let Some(file_type_index) = entries
            .iter()
            .find(|e| e.unique_process_id == current_pid && e.handle_value == probe_handle_val)
            .map(|e| e.object_type_index)
        else {
            return;
        };
        drop(probe_file);

        let current_proc = GetCurrentProcess();
        let mut proc_cache: HashMap<u32, Option<(HANDLE, String)>> = HashMap::new();
        let mut path_buf = [0u16; 1024];

        for entry in entries {
            if entry.object_type_index != file_type_index {
                continue;
            }
            let pid = entry.unique_process_id as u32;
            if pid <= 4 || pid == current_pid as u32 {
                continue;
            }

            let cached = proc_cache.entry(pid).or_insert_with(|| {
                let h = OpenProcess(
                    PROCESS_DUP_HANDLE | PROCESS_QUERY_LIMITED_INFORMATION,
                    false,
                    pid,
                )
                .ok()?;
                let exe_name = query_process_exe_name(pid)
                    .map(|(n, _)| n)
                    .unwrap_or_else(|| format!("PID {pid}"));
                Some((h, exe_name))
            });

            let Some((proc_handle, exe_name)) = cached.as_ref() else {
                continue;
            };

            let mut dup = HANDLE::default();
            if DuplicateHandle(
                *proc_handle,
                HANDLE(entry.handle_value as *mut c_void),
                current_proc,
                &mut dup,
                0,
                false,
                DUPLICATE_HANDLE_OPTIONS(0),
            )
            .is_err()
            {
                continue;
            }

            // Only inspect disk file/directory handles (never named pipes, which can hang).
            if GetFileType(dup) == FILE_TYPE_DISK {
                let len = GetFinalPathNameByHandleW(dup, &mut path_buf, VOLUME_NAME_DOS);
                if len > 0 && (len as usize) < path_buf.len() {
                    let raw = String::from_utf16_lossy(&path_buf[..len as usize]);
                    let clean = normalize_dos_path(&raw);
                    if starts_with_drive_prefix(&clean, prefix_upper) {
                        record_match(by_pid, pid, exe_name.clone(), clean);
                    }
                } else {
                    let _ = GetLastError() == ERROR_INSUFFICIENT_BUFFER;
                }
            }
            let _ = CloseHandle(dup);
        }

        for (_, cached) in proc_cache {
            if let Some((h, _)) = cached {
                let _ = CloseHandle(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_pipe_name_and_formats_framed_response() {
        assert!(is_valid_pipe_name(r"\\.\pipe\helper_pill_eject_1234_abcd0123"));
        assert!(!is_valid_pipe_name(r"\\.\pipe\helper_pill_eject_"));
        assert!(!is_valid_pipe_name(r"\\.\pipe\helper_pill_eject_..\evil"));
        assert!(!is_valid_pipe_name(r"C:\Temp\helper_pill_eject_1234.txt"));
        assert!(!is_valid_pipe_name(r"\\.\pipe\other_1234"));

        let ok_empty = format_ok_response(&[]);
        assert_eq!(ok_empty, "OK\n");

        let ok_rows = format_ok_response(&[("vlc.exe".into(), 42, r"I:\a\clip.mp4".into())]);
        assert_eq!(ok_rows, "OK\nvlc.exe\t42\tI:\\a\\clip.mp4\n");

        let err_resp = format_err_response("bad\ndrive");
        assert_eq!(err_resp, "ERR\tbad drive\n");
    }
}
