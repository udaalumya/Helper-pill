use std::env;
use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use windows::core::{w, PCWSTR, PWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_Locate_DevNodeW, CM_Request_Device_EjectW,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS, PNP_VETO_TYPE,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE};
use windows::Win32::Foundation::{CloseHandle, ERROR_MORE_DATA, MAX_PATH};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDriveTypeW, GetLogicalDriveStringsW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::EventLog::{
    EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryReverseDirection, EvtRender,
    EvtRenderEventXml, EVT_HANDLE,
};
use windows::Win32::System::Ioctl::{
    GUID_DEVINTERFACE_DISK, IOCTL_STORAGE_GET_DEVICE_NUMBER, STORAGE_DEVICE_NUMBER,
};
use windows::Win32::System::RestartManager::{
    RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY,
    RM_PROCESS_INFO,
};
use windows::Win32::System::IO::DeviceIoControl;

const DRIVE_REMOVABLE: u32 = 2;

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

fn list_removable_drives() -> Vec<String> {
    unsafe {
        let mut buf = vec![0u16; 256];
        let len = GetLogicalDriveStringsW(Some(&mut buf));
        if len == 0 {
            return Vec::new();
        }
        let mut drives = Vec::new();
        let mut start = 0;
        for i in 0..(len as usize) {
            if buf[i] == 0 {
                if i > start {
                    let s = String::from_utf16_lossy(&buf[start..i]);
                    let w = to_wide_null(&s);
                    if GetDriveTypeW(PCWSTR(w.as_ptr())) == DRIVE_REMOVABLE {
                        drives.push(s);
                    }
                }
                start = i + 1;
            }
        }
        drives
    }
}

fn get_device_number(device_path: &str) -> Option<u32> {
    unsafe {
        let wide = to_wide_null(device_path);
        let handle = CreateFileW(
            PCWSTR(wide.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_ATTRIBUTE_NORMAL,
            None,
        )
        .ok()?;

        let mut sdn = STORAGE_DEVICE_NUMBER::default();
        let mut bytes_returned = 0u32;
        let ok = DeviceIoControl(
            handle,
            IOCTL_STORAGE_GET_DEVICE_NUMBER,
            None,
            0,
            Some(&mut sdn as *mut _ as *mut c_void),
            size_of::<STORAGE_DEVICE_NUMBER>() as u32,
            Some(&mut bytes_returned),
            None,
        );
        let _ = CloseHandle(handle);
        if ok.is_ok() {
            Some(sdn.DeviceNumber)
        } else {
            None
        }
    }
}

fn test_candidate_1_cm_eject(drive_letter: char, do_eject: bool) {
    println!("\n=== Candidate 1: Configuration Manager (CM_Request_Device_EjectW) ===");
    let vol_path = format!(r"\\.\{}:", drive_letter);
    let Some(target_num) = get_device_number(&vol_path) else {
        println!("Could not get STORAGE_DEVICE_NUMBER for {vol_path}");
        return;
    };
    println!("Volume {drive_letter}: has Storage DeviceNumber = {target_num}");

    unsafe {
        let mut list_len = 0u32;
        let cr = CM_Get_Device_Interface_List_SizeW(
            &mut list_len,
            &GUID_DEVINTERFACE_DISK,
            None,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        );
        if cr != CR_SUCCESS || list_len == 0 {
            println!("CM_Get_Device_Interface_List_SizeW failed: {:?}", cr);
            return;
        }

        let mut buf = vec![0u16; list_len as usize];
        let cr = CM_Get_Device_Interface_ListW(
            &GUID_DEVINTERFACE_DISK,
            None,
            &mut buf,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        );
        if cr != CR_SUCCESS {
            println!("CM_Get_Device_Interface_ListW failed: {:?}", cr);
            return;
        }

        let mut matched_iface: Option<String> = None;
        let mut start = 0;
        for i in 0..buf.len() {
            if buf[i] == 0 {
                if i == start {
                    break;
                }
                let iface = String::from_utf16_lossy(&buf[start..i]);
                if get_device_number(&iface) == Some(target_num) {
                    matched_iface = Some(iface);
                    break;
                }
                start = i + 1;
            }
        }

        let Some(iface) = matched_iface else {
            println!("No matching disk interface found for DeviceNumber {target_num}");
            return;
        };
        println!("Matched disk interface: {iface}");

        let w_iface = to_wide_null(&iface);
        let mut prop_type = DEVPROPTYPE::default();
        let mut size = 0u32;
        let _ = CM_Get_Device_Interface_PropertyW(
            PCWSTR(w_iface.as_ptr()),
            &DEVPKEY_Device_InstanceId,
            &mut prop_type,
            None,
            &mut size,
            0,
        );
        let mut id_buf = vec![0u8; size as usize];
        let cr_prop = CM_Get_Device_Interface_PropertyW(
            PCWSTR(w_iface.as_ptr()),
            &DEVPKEY_Device_InstanceId,
            &mut prop_type,
            Some(id_buf.as_mut_ptr()),
            &mut size,
            0,
        );
        if cr_prop == CR_SUCCESS && size > 0 {
            let u16s: Vec<u16> = id_buf
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|&ch| ch != 0)
                .collect();
            let instance_id = String::from_utf16_lossy(&u16s);
            println!("Property Disk DevInst ID: {instance_id}");
            let w_id = to_wide_null(&instance_id);
            let mut disk_devinst = 0u32;
            let cr = CM_Locate_DevNodeW(
                &mut disk_devinst,
                PCWSTR(w_id.as_ptr()),
                CM_LOCATE_DEVNODE_NORMAL,
            );
            if cr == CR_SUCCESS {
                let mut parent_devinst = 0u32;
                let p_cr = CM_Get_Parent(&mut parent_devinst, disk_devinst, 0);
                println!(
                    "CM_Locate_DevNodeW OK (devinst={disk_devinst}), CM_Get_Parent={:?} (parent={parent_devinst})",
                    p_cr
                );
                if do_eject {
                    let eject_node = if p_cr == CR_SUCCESS {
                        parent_devinst
                    } else {
                        disk_devinst
                    };
                    let mut veto_type = PNP_VETO_TYPE::default();
                    let mut veto_name = [0u16; MAX_PATH as usize];
                    let ej_cr = CM_Request_Device_EjectW(
                        eject_node,
                        Some(&mut veto_type),
                        Some(&mut veto_name),
                        0,
                    );
                    let name_str = String::from_utf16_lossy(
                        &veto_name[..veto_name.iter().position(|&c| c == 0).unwrap_or(0)],
                    );
                    println!(
                        "CM_Request_Device_EjectW -> CR={:?}, VetoType={:?}, VetoName={:?}",
                        ej_cr, veto_type, name_str
                    );
                } else {
                    println!("(Pass --eject {drive_letter}: to actually invoke CM_Request_Device_EjectW)");
                }
            } else {
                println!("CM_Locate_DevNodeW failed: {:?}", cr);
            }
        } else {
            println!("CM_Get_Device_Interface_PropertyW failed: {:?}", cr_prop);
        }
    }
}

fn test_candidate_2_event_log() {
    println!("\n=== Candidate 2: System Event Log (Kernel-PnP Event ID 225) ===");
    unsafe {
        let query = w!("*[System[Provider[@Name='Microsoft-Windows-Kernel-PnP'] and EventID=225]]");
        let flags = EvtQueryChannelPath.0 | EvtQueryReverseDirection.0;
        let handle = match EvtQuery(None, w!("System"), query, flags) {
            Ok(h) => h,
            Err(e) => {
                println!("EvtQuery failed (non-admin): {e:?}");
                return;
            }
        };

        let mut events = [0isize; 5];
        let mut returned = 0u32;
        if let Err(e) = EvtNext(handle, &mut events, 2000, 0, &mut returned) {
            println!("EvtNext returned: {e:?} (0 events or end of stream)");
            let _ = EvtClose(handle);
            return;
        }

        println!("EvtQuery succeeded without admin! Found {returned} recent Event 225 entries:");
        for &raw_evt in &events[..returned as usize] {
            let evt = EVT_HANDLE(raw_evt);
            let mut used = 0u32;
            let mut prop_count = 0u32;
            let _ = EvtRender(
                None,
                evt,
                EvtRenderEventXml.0,
                0,
                None,
                &mut used,
                &mut prop_count,
            );
            if used > 0 {
                let mut buf = vec![0u16; (used as usize / 2) + 2];
                if EvtRender(
                    None,
                    evt,
                    EvtRenderEventXml.0,
                    used,
                    Some(buf.as_mut_ptr() as *mut c_void),
                    &mut used,
                    &mut prop_count,
                )
                .is_ok()
                {
                    let xml = String::from_utf16_lossy(
                        &buf[..buf.iter().position(|&c| c == 0).unwrap_or(buf.len())],
                    );
                    println!("--- Event 225 XML ---\n{xml}");
                }
            }
            let _ = EvtClose(evt);
        }
        let _ = EvtClose(handle);
    }
}

fn test_candidate_3_restart_manager(target_path: &Path) {
    println!(
        "\n=== Candidate 3: Restart Manager for {:?} ===",
        target_path
    );
    unsafe {
        let mut session = 0u32;
        let mut key_buf = [0u16; (CCH_RM_SESSION_KEY as usize) + 1];
        let err = RmStartSession(&mut session, None, PWSTR(key_buf.as_mut_ptr()));
        if err.0 != 0 {
            println!("RmStartSession failed: {:?}", err);
            return;
        }

        let wide = to_wide_null(&target_path.to_string_lossy());
        let files = [PCWSTR(wide.as_ptr())];
        let err = RmRegisterResources(session, Some(&files), None, None);
        if err.0 != 0 {
            println!("RmRegisterResources failed: {:?}", err);
            let _ = RmEndSession(session);
            return;
        }

        let mut needed = 0u32;
        let mut count = 0u32;
        let mut reboot_reasons = 0u32;
        let err = RmGetList(
            session,
            &mut needed,
            &mut count,
            None,
            &mut reboot_reasons,
        );
        if err == ERROR_MORE_DATA && needed > 0 {
            let mut infos = vec![RM_PROCESS_INFO::default(); needed as usize];
            count = needed;
            let err2 = RmGetList(
                session,
                &mut needed,
                &mut count,
                Some(infos.as_mut_ptr()),
                &mut reboot_reasons,
            );
            if err2.0 == 0 {
                println!("RmGetList succeeded: {count} locking process(es):");
                for info in &infos[..count as usize] {
                    let app_name = String::from_utf16_lossy(
                        &info.strAppName[..info
                            .strAppName
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(info.strAppName.len())],
                    );
                    println!(
                        "  - PID {} | AppName={:?} | AppType={:?}",
                        info.Process.dwProcessId, app_name, info.ApplicationType
                    );
                }
            } else {
                println!("RmGetList(2) failed: {:?}", err2);
            }
        } else if err.0 == 0 {
            println!("RmGetList succeeded: 0 locking processes (file is not locked or directory handle not tracked).");
        } else {
            println!("RmGetList failed: {:?}", err);
        }

        let _ = RmEndSession(session);
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    println!("Helper Pill — Milestone 5 Eject Prototype (non-admin)");

    let drives = list_removable_drives();
    println!("Removable drives detected: {:?}", drives);

    let do_eject = args.iter().any(|a| a == "--eject");
    if let Some(d) = drives.first() {
        if let Some(ch) = d.chars().next() {
            test_candidate_1_cm_eject(ch, do_eject);
        }
    } else if let Some(idx) = args.iter().position(|a| a == "--drive") {
        if let Some(ch) = args.get(idx + 1).and_then(|s| s.chars().next()) {
            test_candidate_1_cm_eject(ch, do_eject);
        }
    } else {
        println!("\n=== Candidate 1: Configuration Manager ===");
        println!("No removable USB drive currently attached (pass --drive X: to test a specific drive).");
    }

    test_candidate_2_event_log();

    if let Some(idx) = args.iter().position(|a| a == "--file") {
        if let Some(path_str) = args.get(idx + 1) {
            test_candidate_3_restart_manager(Path::new(path_str));
        }
    } else {
        println!("\n=== Candidate 3: Restart Manager ===");
        println!("Pass --file <path> to test Restart Manager on a locked file or directory.");
    }
}
