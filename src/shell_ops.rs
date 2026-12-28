use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use windows::core::{implement, w, BOOL, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_IDW, CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
    CM_Get_Device_Interface_PropertyW, CM_Get_Parent, CM_Locate_DevNodeW, CM_Request_Device_EjectW,
    CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS, PNP_VETO_TYPE,
};
use windows::Win32::Devices::Properties::{DEVPKEY_Device_InstanceId, DEVPROPTYPE};
use windows::Win32::Foundation::{
    CloseHandle, GetLastError, LocalFree, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP,
    DRAGDROP_S_USEDEFAULTCURSORS, ERROR_ALREADY_EXISTS, ERROR_BROKEN_PIPE, ERROR_FILE_NOT_FOUND,
    ERROR_IO_PENDING, ERROR_MORE_DATA, ERROR_PIPE_CONNECTED, ERROR_SUCCESS, HANDLE, HLOCAL, HWND,
    LPARAM, MAX_PATH, S_OK, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, TokenUser, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY,
    TOKEN_USER,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDriveTypeW, GetLogicalDriveStringsW, GetVolumeInformationW, ReadFile,
    FILE_ATTRIBUTE_NORMAL, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING, PIPE_ACCESS_INBOUND,
};
use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::System::EventLog::{
    EvtClose, EvtNext, EvtQuery, EvtQueryChannelPath, EvtQueryReverseDirection, EvtRender,
    EvtRenderEventXml, EVT_HANDLE,
};
use windows::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageDeviceProperty, GUID_DEVINTERFACE_DISK,
    IOCTL_STORAGE_GET_DEVICE_NUMBER, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR,
    STORAGE_DEVICE_NUMBER, STORAGE_PROPERTY_QUERY,
};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK,
    DROPEFFECT_NONE,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};
use windows::Win32::System::RestartManager::{
    RmEndSession, RmGetList, RmRegisterResources, RmStartSession, CCH_RM_SESSION_KEY,
    RM_PROCESS_INFO,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::System::Threading::{
    CreateEventW, CreateMutexW, GetCurrentProcess, GetExitCodeProcess, OpenProcess,
    OpenProcessToken, QueryFullProcessImageNameW, ResetEvent, WaitForMultipleObjects,
    WaitForSingleObject, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::System::IO::{CancelIoEx, DeviceIoControl, GetOverlappedResult, OVERLAPPED};
use windows::Win32::UI::Shell::{
    SHGetFileInfoW, FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Screenshots, ILCreateFromPathW,
    ILFree, IShellFolder, SHBindToParent, SHFILEINFOW, SHGetKnownFolderPath, ShellExecuteExW,
    ShellExecuteW, KF_FLAG_DEFAULT, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHGFI_ICON,
    SHGFI_SMALLICON, SHGFI_USEFILEATTRIBUTES,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, EnumWindows, GetIconInfo, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
    PostMessageW, GW_OWNER, ICONINFO, SW_SHOWNORMAL, WM_CLOSE,
};

use crate::eject_check::{
    build_eject_failure_summary, build_eject_summary, build_eject_summary_with_admin,
    is_clean_eject_result, is_ejectable_bus_and_media, make_blocker, matches_eject_attempt,
    parse_helper_pipe_response, parse_kernel_pnp_225_event, EjectBlocker, EjectCheckResult,
    RemovableDrive,
};
use crate::recent_files::FolderSource;

/// Discovers Downloads, Desktop, and Screenshots via the Windows Known Folders API.
pub fn discover_known_folders() -> Vec<(FolderSource, PathBuf)> {
    let candidates = [
        (FolderSource::Downloads, &FOLDERID_Downloads),
        (FolderSource::Desktop, &FOLDERID_Desktop),
        (FolderSource::Screenshots, &FOLDERID_Screenshots),
    ];

    let mut result = Vec::new();
    for (source, folder_id) in candidates {
        if let Some(path) = get_known_folder_path(folder_id) {
            if path.is_dir() && !result.iter().any(|(_, existing): &(_, PathBuf)| *existing == path) {
                result.push((source, path));
            }
        }
    }
    result
}

fn get_known_folder_path(folder_id: *const GUID) -> Option<PathBuf> {
    unsafe {
        let Ok(pwstr) = SHGetKnownFolderPath(folder_id, KF_FLAG_DEFAULT, None) else {
            return None;
        };
        let path_str = pwstr.to_string().ok();
        CoTaskMemFree(Some(pwstr.0 as *const c_void));
        path_str.map(PathBuf::from)
    }
}

/// Opens a file with its default Windows association.
pub fn open_file(path: &Path) {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}

#[implement(IDropSource)]
struct PillDropSource;

impl IDropSource_Impl for PillDropSource_Impl {
    fn QueryContinueDrag(
        &self,
        f_escape_pressed: BOOL,
        grf_key_state: MODIFIERKEYS_FLAGS,
    ) -> HRESULT {
        if f_escape_pressed.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if (grf_key_state.0 & MK_LBUTTON.0) == 0 {
            return DRAGDROP_S_DROP;
        }
        S_OK
    }

    fn GiveFeedback(&self, _dw_effect: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

/// Allowed OLE drag-and-drop effects when dragging from Recent (never Move).
pub const RECENT_DRAG_ALLOWED_EFFECTS: DROPEFFECT =
    DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_LINK.0);

/// Starts a native Windows Shell OLE drag-and-drop operation for `path`.
pub fn drag_drop_file(path: &Path) -> windows::core::Result<()> {
    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();

    unsafe {
        let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
        if pidl.is_null() {
            return Err(windows::core::Error::from_thread());
        }

        let mut child_pidl = std::ptr::null_mut();
        let parent_res: windows::core::Result<IShellFolder> =
            SHBindToParent(pidl, Some(&mut child_pidl));
        let data_obj = match parent_res {
            Ok(parent) if !child_pidl.is_null() => {
                parent.GetUIObjectOf::<IDataObject>(HWND::default(), &[child_pidl as *const _], None)
            }
            Ok(_) => Err(windows::core::Error::from_thread()),
            Err(e) => Err(e),
        };
        ILFree(Some(pidl));

        let data_obj = data_obj?;
        let drop_source: IDropSource = PillDropSource.into();
        let mut effect = DROPEFFECT_NONE;
        let _ = DoDragDrop(
            &data_obj,
            &drop_source,
            RECENT_DRAG_ALLOWED_EFFECTS,
            &mut effect,
        );
        Ok(())
    }
}

/// Watches all discovered known folders and posts `notify_msg` to `hwnd` on changes.
pub fn start_folder_watcher(
    roots: &[(FolderSource, PathBuf)],
    hwnd: HWND,
    notify_msg: u32,
) -> Option<RecommendedWatcher> {
    let hwnd_raw = hwnd.0 as usize;
    let mut watcher = notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
        if let Ok(event) = res {
            if matches!(
                event.kind,
                notify::EventKind::Create(_)
                    | notify::EventKind::Modify(_)
                    | notify::EventKind::Remove(_)
            ) {
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(hwnd_raw as *mut c_void)),
                        notify_msg,
                        windows::Win32::Foundation::WPARAM(0),
                        windows::Win32::Foundation::LPARAM(0),
                    );
                }
            }
        }
    })
    .ok()?;

    for (_, dir) in roots {
        let _ = watcher.watch(dir, RecursiveMode::NonRecursive);
    }

    Some(watcher)
}

struct CloseTarget<'a> {
    pids: &'a [u32],
    posted: usize,
}

unsafe extern "system" fn enum_windows_close_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let target = &mut *(lparam.0 as *mut CloseTarget<'_>);
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid != 0 && target.pids.contains(&pid) && IsWindowVisible(hwnd).as_bool() {
            let has_owner = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.0.is_null());
            if !has_owner {
                if PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)).is_ok() {
                    target.posted += 1;
                }
            }
        }
        BOOL(1)
    }
}

/// Asks an app's visible top-level windows to close normally via `WM_CLOSE`.
/// Never force-kills; apps with unsaved work (like Notepad) will show their save prompt.
pub fn close_app_gracefully(pids: &[u32]) -> usize {
    if pids.is_empty() {
        return 0;
    }
    let mut target = CloseTarget { pids, posted: 0 };
    unsafe {
        let _ = EnumWindows(
            Some(enum_windows_close_proc),
            LPARAM(&mut target as *mut CloseTarget<'_> as isize),
        );
    }
    target.posted
}

fn to_wide_null(s: &str) -> Vec<u16> {
    std::ffi::OsStr::new(s)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect()
}

/// Lists currently attached removable (USB) drives.
/// Lists mounted external/removable drives (e.g. USB drives and card readers with media)
/// based on storage bus type and volume presence, excluding internal drives and empty slots.
pub fn list_removable_drives() -> Vec<RemovableDrive> {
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
                    let drive_type = GetDriveTypeW(PCWSTR(w.as_ptr()));
                    if let Some(ch) = s.chars().next() {
                        if let Some(bus_type) = get_storage_bus_type(&format!(r"\\.\{ch}:")) {
                            let vol_name = get_mounted_volume_label(&w);
                            if is_ejectable_bus_and_media(
                                drive_type,
                                bus_type,
                                vol_name.is_some(),
                            ) {
                                let label = match vol_name {
                                    Some(name) if !name.is_empty() => format!("{name} ({ch}:)"),
                                    _ => format!("USB Drive ({ch}:)"),
                                };
                                drives.push(RemovableDrive { letter: ch, label });
                            }
                        }
                    }
                }
                start = i + 1;
            }
        }
        drives
    }
}

fn get_mounted_volume_label(root_wide: &[u16]) -> Option<String> {
    unsafe {
        let mut name_buf = [0u16; MAX_PATH as usize];
        let ok = GetVolumeInformationW(
            PCWSTR(root_wide.as_ptr()),
            Some(&mut name_buf),
            None,
            None,
            None,
            None,
        )
        .is_ok();
        if !ok {
            return None;
        }
        let len = name_buf.iter().position(|&c| c == 0).unwrap_or(name_buf.len());
        Some(String::from_utf16_lossy(&name_buf[..len]))
    }
}

fn get_storage_bus_type(device_path: &str) -> Option<i32> {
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
        let query = STORAGE_PROPERTY_QUERY {
            PropertyId: StorageDeviceProperty,
            QueryType: PropertyStandardQuery,
            AdditionalParameters: [0],
        };
        let mut desc_buf = [0u8; 512];
        let mut bytes_returned = 0u32;
        let ok = DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            Some(&query as *const _ as *const c_void),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            Some(desc_buf.as_mut_ptr() as *mut c_void),
            desc_buf.len() as u32,
            Some(&mut bytes_returned),
            None,
        );
        let _ = CloseHandle(handle);
        if ok.is_err() || (bytes_returned as usize) < size_of::<STORAGE_DEVICE_DESCRIPTOR>() {
            return None;
        }
        let desc = &*(desc_buf.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR);
        Some(desc.BusType.0)
    }
}

/// Checks for files locked on `drive_letter:` via Restart Manager, optionally attempts
/// a safe `CM_Request_Device_EjectW`, and checks Kernel-PnP Event 225 if vetoed.
pub fn check_and_try_eject(drive_letter: char, try_eject: bool) -> EjectCheckResult {
    let mut blockers = find_open_file_blockers(drive_letter);
    let mut ejected = false;

    if try_eject {
        let attempt_start_utc = current_utc_iso8601();
        let (clean_eject, target_instance_ids) = request_cm_eject(drive_letter);
        ejected = clean_eject;
        if !ejected {
            for b in query_recent_kernel_pnp_blockers(&target_instance_ids, &attempt_start_utc) {
                if !blockers
                    .iter()
                    .any(|existing| existing.pid == b.pid && existing.app_name == b.app_name)
                {
                    blockers.push(b);
                }
            }
        }
    }

    for b in &mut blockers {
        if b.exe_path.is_none() {
            b.exe_path = b.pid.and_then(get_process_exe_path);
        }
    }

    let message = build_eject_summary(drive_letter, ejected, &blockers);
    EjectCheckResult {
        drive_letter,
        ejected,
        message,
        blockers,
    }
}

const EJECT_PIPE_PREFIX: &str = r"\\.\pipe\helper_pill_eject_";
const EJECT_HELPER_TIMEOUT_MS: u32 = 15_000;
const EJECT_PIPE_MAX_BYTES: usize = 1024 * 1024;

/// Resolves the elevated helper executable strictly as an absolute path in the
/// same directory as `current_exe`. Never returns a bare filename.
pub fn resolve_eject_helper_path(current_exe: Option<&Path>) -> Option<PathBuf> {
    let exe = current_exe?;
    let dir = exe.parent()?;
    let candidate = dir.join("eject_helper.exe");
    if candidate.is_absolute() && candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

fn current_user_sid_string() -> Option<String> {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return None;
        }
        let mut needed = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut needed);
        if needed == 0 {
            let _ = CloseHandle(token);
            return None;
        }
        let mut buf = vec![0u8; needed as usize];
        let ok = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr() as *mut c_void),
            needed,
            &mut needed,
        )
        .is_ok();
        let _ = CloseHandle(token);
        if !ok {
            return None;
        }
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut sid_pwstr = PWSTR::null();
        if ConvertSidToStringSidW(user.User.Sid, &mut sid_pwstr).is_err() || sid_pwstr.is_null() {
            return None;
        }
        let sid_str = sid_pwstr.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(sid_pwstr.0 as *mut c_void)));
        sid_str
    }
}

fn make_eject_pipe_name() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    let seq = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{EJECT_PIPE_PREFIX}{}_{:x}_{seq}", std::process::id(), nanos)
}

fn create_secured_eject_pipe(pipe_name: &str) -> windows::core::Result<HANDLE> {
    let user_sid = current_user_sid_string()
        .ok_or_else(|| windows::core::Error::from_thread())?;
    // Protected DACL: current user, SYSTEM, and Built-in Administrators only.
    let sddl = format!("D:P(A;;GA;;;{user_sid})(A;;GA;;;SY)(A;;GA;;;BA)");
    let w_sddl = to_wide_null(&sddl);
    let w_pipe = to_wide_null(pipe_name);

    unsafe {
        let mut psd = PSECURITY_DESCRIPTOR::default();
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            PCWSTR(w_sddl.as_ptr()),
            SDDL_REVISION_1,
            &mut psd,
            None,
        )?;
        let sa = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: psd.0,
            bInheritHandle: BOOL(0),
        };
        let handle = CreateNamedPipeW(
            PCWSTR(w_pipe.as_ptr()),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            65_536,
            0,
            Some(&sa),
        );
        let _ = LocalFree(Some(HLOCAL(psd.0)));
        if handle.is_invalid() {
            return Err(windows::core::Error::from_thread());
        }
        Ok(handle)
    }
}

fn begin_pipe_connect(
    pipe: HANDLE,
    event: HANDLE,
) -> std::result::Result<(Box<OVERLAPPED>, bool), String> {
    unsafe {
        let _ = ResetEvent(event);
        let mut ov = Box::new(OVERLAPPED {
            hEvent: event,
            ..Default::default()
        });
        match ConnectNamedPipe(pipe, Some(&mut *ov)) {
            Ok(()) => Ok((ov, true)),
            Err(_) => {
                let err = GetLastError();
                if err == ERROR_PIPE_CONNECTED {
                    Ok((ov, true))
                } else if err == ERROR_IO_PENDING {
                    Ok((ov, false))
                } else {
                    Err(format!("pipe connect failed ({})", err.0))
                }
            }
        }
    }
}

fn read_pipe_with_timeout(
    pipe: HANDLE,
    event: HANDLE,
    connect_ov: Box<OVERLAPPED>,
    already_connected: bool,
    proc_handle: Option<HANDLE>,
    timeout_ms: u32,
) -> std::result::Result<String, String> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(timeout_ms as u64);

    unsafe {
        if !already_connected {
            let rem = deadline
                .saturating_duration_since(std::time::Instant::now())
                .as_millis() as u32;
            if rem == 0 {
                let _ = CancelIoEx(pipe, Some(&*connect_ov));
                let mut ignored = 0u32;
                let _ = GetOverlappedResult(pipe, &*connect_ov, &mut ignored, true);
                return Err("timed out".to_string());
            }
            let wait_res = if let Some(hp) = proc_handle {
                let handles = [event, hp];
                WaitForMultipleObjects(&handles, false, rem)
            } else {
                WaitForSingleObject(event, rem)
            };
            if wait_res == WAIT_OBJECT_0 {
                let mut dummy = 0u32;
                if GetOverlappedResult(pipe, &*connect_ov, &mut dummy, false).is_err() {
                    return Err("pipe connect interrupted".to_string());
                }
            } else if proc_handle.is_some() && wait_res.0 == WAIT_OBJECT_0.0 + 1 {
                let _ = CancelIoEx(pipe, Some(&*connect_ov));
                let mut ignored = 0u32;
                let _ = GetOverlappedResult(pipe, &*connect_ov, &mut ignored, true);
                return Err("helper exited without reporting".to_string());
            } else if wait_res == WAIT_TIMEOUT {
                let _ = CancelIoEx(pipe, Some(&*connect_ov));
                let mut ignored = 0u32;
                let _ = GetOverlappedResult(pipe, &*connect_ov, &mut ignored, true);
                return Err("timed out".to_string());
            } else {
                let _ = CancelIoEx(pipe, Some(&*connect_ov));
                let mut ignored = 0u32;
                let _ = GetOverlappedResult(pipe, &*connect_ov, &mut ignored, true);
                return Err("pipe wait failed".to_string());
            }
        }
        drop(connect_ov);

        let mut data = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            if data.len() >= EJECT_PIPE_MAX_BYTES {
                return Err("response exceeded size limit".to_string());
            }
            let _ = ResetEvent(event);
            let mut ov = OVERLAPPED {
                hEvent: event,
                ..Default::default()
            };
            let mut bytes_read = 0u32;
            let read_res = ReadFile(
                pipe,
                Some(&mut chunk),
                Some(&mut bytes_read),
                Some(&mut ov),
            );
            match read_res {
                Ok(()) => {
                    if bytes_read == 0 {
                        break;
                    }
                    data.extend_from_slice(&chunk[..bytes_read as usize]);
                }
                Err(_) => {
                    let err = GetLastError();
                    if err == ERROR_BROKEN_PIPE {
                        break;
                    } else if err == ERROR_IO_PENDING {
                        let rem = deadline
                            .saturating_duration_since(std::time::Instant::now())
                            .as_millis() as u32;
                        if rem == 0 {
                            let _ = CancelIoEx(pipe, Some(&ov));
                            let mut ignored = 0u32;
                            let _ = GetOverlappedResult(pipe, &ov, &mut ignored, true);
                            return Err("timed out".to_string());
                        }
                        let wait_res = WaitForSingleObject(event, rem);
                        if wait_res == WAIT_TIMEOUT {
                            let _ = CancelIoEx(pipe, Some(&ov));
                            let mut ignored = 0u32;
                            let _ = GetOverlappedResult(pipe, &ov, &mut ignored, true);
                            return Err("timed out".to_string());
                        } else if wait_res != WAIT_OBJECT_0 {
                            let _ = CancelIoEx(pipe, Some(&ov));
                            return Err("pipe read wait failed".to_string());
                        }
                        match GetOverlappedResult(pipe, &ov, &mut bytes_read, false) {
                            Ok(()) => {
                                if bytes_read == 0 {
                                    break;
                                }
                                data.extend_from_slice(&chunk[..bytes_read as usize]);
                            }
                            Err(_) => {
                                let g_err = GetLastError();
                                if g_err == ERROR_BROKEN_PIPE {
                                    break;
                                }
                                return Err(format!("pipe read failed ({})", g_err.0));
                            }
                        }
                    } else {
                        return Err(format!("pipe read failed ({})", err.0));
                    }
                }
            }
        }

        String::from_utf8(data).map_err(|_| "invalid UTF-8 in helper response".to_string())
    }
}

/// Launches the separate read-only `eject_helper.exe` with UAC elevation to inspect
/// open file/folder handles, running executables, and loaded modules on `drive_letter:`.
/// Results are returned over a secured single-instance named pipe with a timeout.
pub fn run_elevated_eject_helper(drive_letter: char) -> EjectCheckResult {
    let Some(helper_path) = resolve_eject_helper_path(std::env::current_exe().ok().as_deref())
    else {
        return EjectCheckResult {
            drive_letter,
            ejected: false,
            message: "Eject helper not found next to Helper Pill. Don't unplug.".to_string(),
            blockers: Vec::new(),
        };
    };

    let pipe_name = make_eject_pipe_name();
    let pipe = match create_secured_eject_pipe(&pipe_name) {
        Ok(h) => h,
        Err(_) => {
            return EjectCheckResult {
                drive_letter,
                ejected: false,
                message: build_eject_failure_summary("could not create result pipe"),
                blockers: Vec::new(),
            };
        }
    };

    let event = match unsafe { CreateEventW(None, true, false, None) } {
        Ok(ev) => ev,
        Err(_) => {
            unsafe {
                let _ = CloseHandle(pipe);
            }
            return EjectCheckResult {
                drive_letter,
                ejected: false,
                message: build_eject_failure_summary("could not create pipe event"),
                blockers: Vec::new(),
            };
        }
    };

    let (connect_ov, already_connected) = match begin_pipe_connect(pipe, event) {
        Ok(state) => state,
        Err(reason) => {
            unsafe {
                let _ = CloseHandle(event);
                let _ = CloseHandle(pipe);
            }
            return EjectCheckResult {
                drive_letter,
                ejected: false,
                message: build_eject_failure_summary(&reason),
                blockers: Vec::new(),
            };
        }
    };

    let w_exe = to_wide_null(&helper_path.to_string_lossy());
    let params = format!("--drive {drive_letter} --pipe {pipe_name}");
    let w_params = to_wide_null(&params);

    let proc_handle = unsafe {
        let mut sei = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS,
            lpVerb: w!("runas"),
            lpFile: PCWSTR(w_exe.as_ptr()),
            lpParameters: PCWSTR(w_params.as_ptr()),
            nShow: 0, // SW_HIDE
            ..Default::default()
        };
        if ShellExecuteExW(&mut sei).is_ok() {
            if sei.hProcess.is_invalid() {
                Some(HANDLE::default())
            } else {
                Some(sei.hProcess)
            }
        } else {
            None
        }
    };

    let Some(hproc_raw) = proc_handle else {
        unsafe {
            let _ = CancelIoEx(pipe, Some(&*connect_ov));
            let mut ignored = 0u32;
            let _ = GetOverlappedResult(pipe, &*connect_ov, &mut ignored, true);
            let _ = CloseHandle(event);
            let _ = CloseHandle(pipe);
        }
        return EjectCheckResult {
            drive_letter,
            ejected: false,
            message: "Admin check cancelled or unavailable. Don't unplug.".to_string(),
            blockers: Vec::new(),
        };
    };

    let valid_hproc = if hproc_raw.0.is_null() {
        None
    } else {
        Some(hproc_raw)
    };

    let read_res = read_pipe_with_timeout(
        pipe,
        event,
        connect_ov,
        already_connected,
        valid_hproc,
        EJECT_HELPER_TIMEOUT_MS,
    );

    let exit_code = if let Some(hp) = valid_hproc {
        unsafe {
            let wait_exit = WaitForSingleObject(hp, 3000);
            let mut code = 0u32;
            let got = if wait_exit == WAIT_OBJECT_0
                && GetExitCodeProcess(hp, &mut code).is_ok()
            {
                Some(code)
            } else {
                None
            };
            let _ = CloseHandle(hp);
            got
        }
    } else {
        None
    };

    unsafe {
        let _ = DisconnectNamedPipe(pipe);
        let _ = CloseHandle(event);
        let _ = CloseHandle(pipe);
    }

    let raw = match read_res {
        Ok(text) => text,
        Err(reason) => {
            return EjectCheckResult {
                drive_letter,
                ejected: false,
                message: build_eject_failure_summary(&reason),
                blockers: Vec::new(),
            };
        }
    };

    match parse_helper_pipe_response(&raw, exit_code) {
        Ok(mut blockers) => {
            for b in &mut blockers {
                if b.exe_path.is_none() {
                    b.exe_path = b.pid.and_then(get_process_exe_path);
                }
            }
            let message = build_eject_summary_with_admin(drive_letter, false, &blockers, true);
            EjectCheckResult {
                drive_letter,
                ejected: false,
                message,
                blockers,
            }
        }
        Err(reason) => EjectCheckResult {
            drive_letter,
            ejected: false,
            message: build_eject_failure_summary(&reason),
            blockers: Vec::new(),
        },
    }
}

fn find_open_file_blockers(drive_letter: char) -> Vec<EjectBlocker> {
    let root = PathBuf::from(format!("{drive_letter}:\\"));
    let mut paths = Vec::new();
    collect_shallow_files(&root, 0, 4, 500, &mut paths);
    if paths.is_empty() {
        return Vec::new();
    }

    let raw_blockers = rm_query_pids(&paths);
    if raw_blockers.is_empty() {
        return Vec::new();
    }

    let mut pid_to_file = std::collections::HashMap::new();
    find_locked_files_for_pids(&paths, &mut pid_to_file);

    let mut result = Vec::new();
    for (pid, app) in raw_blockers {
        if !result.iter().any(|b: &EjectBlocker| b.pid == Some(pid)) {
            let detail = pid_to_file
                .get(&pid)
                .map(String::as_str)
                .unwrap_or("Open file on drive");
            result.push(make_blocker(&app, Some(pid), detail));
        }
    }
    result
}

fn find_locked_files_for_pids(
    paths: &[PathBuf],
    pid_to_file: &mut std::collections::HashMap<u32, String>,
) {
    if paths.is_empty() {
        return;
    }
    let hits = rm_query_pids(paths);
    if hits.is_empty() {
        return;
    }
    if paths.len() == 1 {
        let name = paths[0]
            .file_name()
            .and_then(|n| n.to_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| paths[0].to_string_lossy().into_owned());
        for (pid, _) in hits {
            pid_to_file.entry(pid).or_insert_with(|| name.clone());
        }
        return;
    }
    let mid = paths.len() / 2;
    find_locked_files_for_pids(&paths[..mid], pid_to_file);
    find_locked_files_for_pids(&paths[mid..], pid_to_file);
}

fn rm_query_pids(paths: &[PathBuf]) -> Vec<(u32, String)> {
    unsafe {
        let mut session = 0u32;
        let mut key_buf = [0u16; (CCH_RM_SESSION_KEY as usize) + 1];
        if RmStartSession(&mut session, None, PWSTR(key_buf.as_mut_ptr())).0 != 0 {
            return Vec::new();
        }

        let wide_paths: Vec<Vec<u16>> = paths
            .iter()
            .map(|p| to_wide_null(&p.to_string_lossy()))
            .collect();
        let pcwstrs: Vec<PCWSTR> = wide_paths.iter().map(|w| PCWSTR(w.as_ptr())).collect();
        if RmRegisterResources(session, Some(&pcwstrs), None, None).0 != 0 {
            let _ = RmEndSession(session);
            return Vec::new();
        }

        let mut needed = 0u32;
        let mut count = 0u32;
        let mut reasons = 0u32;
        let mut result = Vec::new();
        let err = RmGetList(session, &mut needed, &mut count, None, &mut reasons);
        if err == ERROR_MORE_DATA && needed > 0 {
            let mut infos = vec![RM_PROCESS_INFO::default(); needed as usize];
            count = needed;
            if RmGetList(
                session,
                &mut needed,
                &mut count,
                Some(infos.as_mut_ptr()),
                &mut reasons,
            )
            .0 == 0
            {
                for info in &infos[..count as usize] {
                    let app = String::from_utf16_lossy(
                        &info.strAppName[..info
                            .strAppName
                            .iter()
                            .position(|&c| c == 0)
                            .unwrap_or(info.strAppName.len())],
                    );
                    result.push((info.Process.dwProcessId, app));
                }
            }
        }
        let _ = RmEndSession(session);
        result
    }
}

fn collect_shallow_files(
    dir: &Path,
    depth: usize,
    max_depth: usize,
    limit: usize,
    out: &mut Vec<PathBuf>,
) {
    if out.len() >= limit || depth > max_depth {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= limit {
            break;
        }
        let path = entry.path();
        if path.is_file() {
            out.push(path);
        } else if path.is_dir() && depth < max_depth {
            collect_shallow_files(&path, depth + 1, max_depth, limit, out);
        }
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
        ok.ok().map(|()| sdn.DeviceNumber)
    }
}

fn current_utc_iso8601() -> String {
    let dur = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let total_secs = dur.as_secs();
    let subsec_100ns = dur.subsec_nanos() / 100;
    let days = (total_secs / 86_400) as i64;
    let rem = total_secs % 86_400;
    let hour = rem / 3600;
    let min = (rem % 3600) / 60;
    let sec = rem % 60;

    // Howard Hinnant's civil-from-days algorithm (UTC).
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = (yoe as i64) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = y + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}.{subsec_100ns:07}Z")
}

fn get_devnode_instance_id(devinst: u32) -> Option<String> {
    unsafe {
        let mut buf = [0u16; MAX_PATH as usize];
        if CM_Get_Device_IDW(devinst, &mut buf, 0) != CR_SUCCESS {
            return None;
        }
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..len]);
        if s.is_empty() { None } else { Some(s) }
    }
}

fn request_cm_eject(drive_letter: char) -> (bool, Vec<String>) {
    let Some(target_num) = get_device_number(&format!(r"\\.\{drive_letter}:")) else {
        return (false, Vec::new());
    };
    unsafe {
        let mut list_len = 0u32;
        if CM_Get_Device_Interface_List_SizeW(
            &mut list_len,
            &GUID_DEVINTERFACE_DISK,
            None,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
            || list_len == 0
        {
            return (false, Vec::new());
        }
        let mut buf = vec![0u16; list_len as usize];
        if CM_Get_Device_Interface_ListW(
            &GUID_DEVINTERFACE_DISK,
            None,
            &mut buf,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
        ) != CR_SUCCESS
        {
            return (false, Vec::new());
        }
        let mut start = 0;
        for i in 0..buf.len() {
            if buf[i] == 0 {
                if i == start {
                    break;
                }
                let iface = String::from_utf16_lossy(&buf[start..i]);
                if get_device_number(&iface) == Some(target_num) {
                    if let Some(instance_id) = get_interface_instance_id(&iface) {
                        let mut target_ids = vec![instance_id.clone()];
                        let w_id = to_wide_null(&instance_id);
                        let mut disk_devinst = 0u32;
                        if CM_Locate_DevNodeW(
                            &mut disk_devinst,
                            PCWSTR(w_id.as_ptr()),
                            CM_LOCATE_DEVNODE_NORMAL,
                        ) == CR_SUCCESS
                        {
                            let mut parent_devinst = 0u32;
                            let eject_node =
                                if CM_Get_Parent(&mut parent_devinst, disk_devinst, 0)
                                    == CR_SUCCESS
                                {
                                    if let Some(pid_str) = get_devnode_instance_id(parent_devinst) {
                                        target_ids.push(pid_str);
                                    }
                                    parent_devinst
                                } else {
                                    disk_devinst
                                };
                            let mut veto_type = PNP_VETO_TYPE::default();
                            let mut veto_name = [0u16; MAX_PATH as usize];
                            let cr = CM_Request_Device_EjectW(
                                eject_node,
                                Some(&mut veto_type),
                                Some(&mut veto_name),
                                0,
                            );
                            let clean = is_clean_eject_result(
                                cr == CR_SUCCESS,
                                veto_type.0,
                                veto_name[0] == 0,
                            );
                            return (clean, target_ids);
                        }
                        return (false, target_ids);
                    }
                    break;
                }
                start = i + 1;
            }
        }
        (false, Vec::new())
    }
}

fn get_interface_instance_id(iface: &str) -> Option<String> {
    unsafe {
        let w_iface = to_wide_null(iface);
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
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        let cr = CM_Get_Device_Interface_PropertyW(
            PCWSTR(w_iface.as_ptr()),
            &DEVPKEY_Device_InstanceId,
            &mut prop_type,
            Some(buf.as_mut_ptr()),
            &mut size,
            0,
        );
        if cr != CR_SUCCESS {
            return None;
        }
        let u16s: Vec<u16> = buf
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .take_while(|&ch| ch != 0)
            .collect();
        Some(String::from_utf16_lossy(&u16s))
    }
}

fn query_recent_kernel_pnp_blockers(
    target_instance_ids: &[String],
    attempt_start_utc: &str,
) -> Vec<EjectBlocker> {
    if target_instance_ids.is_empty() {
        return Vec::new();
    }
    unsafe {
        let query = w!("*[System[Provider[@Name='Microsoft-Windows-Kernel-PnP'] and EventID=225]]");
        let flags = EvtQueryChannelPath.0 | EvtQueryReverseDirection.0;
        let Ok(handle) = EvtQuery(None, w!("System"), query, flags) else {
            return Vec::new();
        };

        let mut events = [0isize; 10];
        let mut returned = 0u32;
        let mut blockers = Vec::new();
        if EvtNext(handle, &mut events, 1000, 0, &mut returned).is_ok() {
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
                        if let Some(ev) = parse_kernel_pnp_225_event(&xml) {
                            if matches_eject_attempt(&ev, target_instance_ids, attempt_start_utc) {
                                blockers.push(make_blocker(
                                    &ev.process_name,
                                    ev.pid,
                                    "Eject veto log",
                                ));
                            }
                        }
                    }
                }
                let _ = EvtClose(evt);
            }
        }
        let _ = EvtClose(handle);
        blockers
    }
}

const RUN_SUBKEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE_NAME: PCWSTR = w!("HelperPill");

/// Checks whether `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\HelperPill` exists.
pub fn is_start_with_windows_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, None, KEY_READ, &mut hkey) != ERROR_SUCCESS
        {
            return false;
        }
        let res = RegQueryValueExW(hkey, RUN_VALUE_NAME, None, None, None, None);
        let _ = RegCloseKey(hkey);
        res == ERROR_SUCCESS
    }
}

/// Adds or removes `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\HelperPill`
/// without requiring administrator rights.
pub fn set_start_with_windows(enabled: bool) -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, RUN_SUBKEY, None, KEY_SET_VALUE, &mut hkey)
            != ERROR_SUCCESS
        {
            return false;
        }
        let ok = if enabled {
            if let Ok(exe) = std::env::current_exe() {
                let quoted = format!("\"{}\"", exe.display());
                let wide = to_wide_null(&quoted);
                let bytes = std::slice::from_raw_parts(
                    wide.as_ptr() as *const u8,
                    wide.len() * size_of::<u16>(),
                );
                RegSetValueExW(hkey, RUN_VALUE_NAME, None, REG_SZ, Some(bytes)) == ERROR_SUCCESS
            } else {
                false
            }
        } else {
            let res = RegDeleteValueW(hkey, RUN_VALUE_NAME);
            res == ERROR_SUCCESS || res == ERROR_FILE_NOT_FOUND
        };
        let _ = RegCloseKey(hkey);
        ok
    }
}

/// Reads `HKCU\...\Personalize\AppsUseLightTheme` (returns true when Windows apps use Light theme).
pub fn is_windows_light_theme() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, None, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return false;
        }
        let mut val: u32 = 0;
        let mut size: u32 = size_of::<u32>() as u32;
        let res = RegQueryValueExW(
            hkey,
            w!("AppsUseLightTheme"),
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        res == ERROR_SUCCESS && val != 0
    }
}

/// Reads `HKCU\...\Personalize\EnableTransparency` (defaults to true if missing).
pub fn is_windows_transparency_enabled() -> bool {
    unsafe {
        let mut hkey = HKEY::default();
        let subkey = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, None, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return true;
        }
        let mut val: u32 = 1;
        let mut size: u32 = size_of::<u32>() as u32;
        let res = RegQueryValueExW(
            hkey,
            w!("EnableTransparency"),
            None,
            None,
            Some(&mut val as *mut u32 as *mut u8),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if res == ERROR_SUCCESS {
            val != 0
        } else {
            true
        }
    }
}

/// Reads `HKCU\Software\Microsoft\Windows\DWM\AccentColor` (`0xAABBGGRR`) as normalized `(r, g, b)`.
pub fn get_windows_accent_rgb() -> Option<(f32, f32, f32)> {
    unsafe {
        let mut hkey = HKEY::default();
        let subkey = w!("Software\\Microsoft\\Windows\\DWM");
        if RegOpenKeyExW(HKEY_CURRENT_USER, subkey, None, KEY_READ, &mut hkey) != ERROR_SUCCESS {
            return None;
        }
        let mut abgr: u32 = 0;
        let mut size: u32 = size_of::<u32>() as u32;
        let res = RegQueryValueExW(
            hkey,
            w!("AccentColor"),
            None,
            None,
            Some(&mut abgr as *mut u32 as *mut u8),
            Some(&mut size),
        );
        let _ = RegCloseKey(hkey);
        if res == ERROR_SUCCESS {
            let r = (abgr & 0xFF) as f32 / 255.0;
            let g = ((abgr >> 8) & 0xFF) as f32 / 255.0;
            let b = ((abgr >> 16) & 0xFF) as f32 / 255.0;
            Some((r, g, b))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone)]
pub struct DecodedIcon {
    pub width: u32,
    pub height: u32,
    pub bgra_premul: Vec<u8>,
}

/// Returns the executable path for a running `pid`, if accessible without elevation.
pub fn get_process_exe_path(pid: u32) -> Option<PathBuf> {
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
        if ok && len > 0 {
            Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
        } else {
            None
        }
    }
}

/// Extracts the small Windows Shell icon for `path` as premultiplied 32-bit BGRA pixels.
pub fn extract_icon_bgra(path: &Path) -> Option<DecodedIcon> {
    unsafe {
        let wide = to_wide_null(&path.to_string_lossy());
        let mut shfi = SHFILEINFOW::default();
        let mut flags = SHGFI_ICON | SHGFI_SMALLICON;
        if !path.exists() {
            flags |= SHGFI_USEFILEATTRIBUTES;
        }
        let res = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            flags,
        );
        if res == 0 || shfi.hIcon.0.is_null() {
            return None;
        }
        let hicon = shfi.hIcon;

        let mut ii = ICONINFO::default();
        if GetIconInfo(hicon, &mut ii).is_err() {
            let _ = DestroyIcon(hicon);
            return None;
        }

        let mut decoded = None;
        if !ii.hbmColor.0.is_null() {
            let mut bmp = BITMAP::default();
            if GetObjectW(
                ii.hbmColor.into(),
                size_of::<BITMAP>() as i32,
                Some(&mut bmp as *mut _ as *mut c_void),
            ) > 0
                && bmp.bmWidth > 0
                && bmp.bmHeight != 0
            {
                let w = bmp.bmWidth as u32;
                let h = bmp.bmHeight.unsigned_abs();
                let mut bmi = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: w as i32,
                        biHeight: -(h as i32), // top-down
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let mut pixels = vec![0u8; (w * h * 4) as usize];
                let hdc = GetDC(None);
                if !hdc.0.is_null() {
                    let lines = GetDIBits(
                        hdc,
                        ii.hbmColor,
                        0,
                        h,
                        Some(pixels.as_mut_ptr() as *mut c_void),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    );
                    let _ = ReleaseDC(None, hdc);
                    if lines > 0 {
                        let any_alpha = pixels.chunks_exact(4).any(|px| px[3] != 0);
                        for px in pixels.chunks_exact_mut(4) {
                            let a = if any_alpha {
                                px[3]
                            } else if px[0] != 0 || px[1] != 0 || px[2] != 0 {
                                255
                            } else {
                                0
                            };
                            px[3] = a;
                            let af = a as u16;
                            px[0] = ((px[0] as u16 * af + 127) / 255) as u8;
                            px[1] = ((px[1] as u16 * af + 127) / 255) as u8;
                            px[2] = ((px[2] as u16 * af + 127) / 255) as u8;
                        }
                        decoded = Some(DecodedIcon {
                            width: w,
                            height: h,
                            bgra_premul: pixels,
                        });
                    }
                }
            }
        }

        if !ii.hbmColor.0.is_null() {
            let _ = DeleteObject(ii.hbmColor.into());
        }
        if !ii.hbmMask.0.is_null() {
            let _ = DeleteObject(ii.hbmMask.into());
        }
        let _ = DestroyIcon(hicon);
        decoded
    }
}

pub struct SingleInstanceGuard(HANDLE);

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// Acquires the app-wide single-instance mutex (`Local\HelperPillSingleInstance`).
/// Returns `None` if another instance is already running.
pub fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    acquire_named_single_instance(w!("Local\\HelperPillSingleInstance"))
}

fn acquire_named_single_instance(name: PCWSTR) -> Option<SingleInstanceGuard> {
    unsafe {
        let handle = CreateMutexW(None, false, name).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_instance_mutex_blocks_second_instance_until_dropped() {
        let name = format!("Local\\HelperPillTestMutex_{}", std::process::id());
        let w_name = to_wide_null(&name);
        let guard = acquire_named_single_instance(PCWSTR(w_name.as_ptr()));
        assert!(guard.is_some());
        assert!(acquire_named_single_instance(PCWSTR(w_name.as_ptr())).is_none());
        drop(guard);
        let guard2 = acquire_named_single_instance(PCWSTR(w_name.as_ptr()));
        assert!(guard2.is_some());
    }

    #[test]
    fn extracts_icon_bgra_for_current_exe() {
        let exe = std::env::current_exe().unwrap();
        let icon = extract_icon_bgra(&exe).unwrap();
        assert!(icon.width > 0 && icon.height > 0);
        assert_eq!(icon.bgra_premul.len(), (icon.width * icon.height * 4) as usize);
        assert!(icon.bgra_premul.iter().any(|&b| b != 0));
    }

    #[test]
    fn list_removable_drives_runs_without_error() {
        let drives = list_removable_drives();
        println!("LIVE_DETECTED_DRIVES={drives:?}");
        for d in &drives {
            assert!(d.letter.is_ascii_alphabetic());
            assert!(!d.label.is_empty());
        }
    }

    #[test]
    fn drag_allows_copy_and_link_only_not_move() {
        use windows::Win32::System::Ole::DROPEFFECT_MOVE;
        assert_ne!(RECENT_DRAG_ALLOWED_EFFECTS.0 & DROPEFFECT_COPY.0, 0);
        assert_ne!(RECENT_DRAG_ALLOWED_EFFECTS.0 & DROPEFFECT_LINK.0, 0);
        assert_eq!(RECENT_DRAG_ALLOWED_EFFECTS.0 & DROPEFFECT_MOVE.0, 0);
    }

    #[test]
    fn resolve_eject_helper_path_requires_absolute_file_beside_app() {
        // Missing app path -> None (never bare filename)
        assert!(resolve_eject_helper_path(None).is_none());
        // Relative path -> None
        assert!(resolve_eject_helper_path(Some(Path::new("helper-pill.exe"))).is_none());

        let dir = std::env::temp_dir().join(format!("helper_pill_res_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let fake_app = dir.join("helper-pill.exe");
        std::fs::write(&fake_app, b"").unwrap();

        // Helper missing beside app -> None
        assert!(resolve_eject_helper_path(Some(&fake_app)).is_none());

        // Helper present beside app -> Some(absolute path)
        let helper = dir.join("eject_helper.exe");
        std::fs::write(&helper, b"").unwrap();
        let resolved = resolve_eject_helper_path(Some(&fake_app)).unwrap();
        assert!(resolved.is_absolute());
        assert_eq!(resolved, helper);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn secured_pipe_receives_framed_payload_and_times_out_when_no_client() {
        // 1. Timeout when no client connects
        let pipe_name_timeout = make_eject_pipe_name();
        let pipe_t = create_secured_eject_pipe(&pipe_name_timeout).unwrap();
        let ev_t = unsafe { CreateEventW(None, true, false, None).unwrap() };
        let (ov_t, conn_t) = begin_pipe_connect(pipe_t, ev_t).unwrap();
        let err = read_pipe_with_timeout(pipe_t, ev_t, ov_t, conn_t, None, 120).unwrap_err();
        assert_eq!(err, "timed out");
        unsafe {
            let _ = DisconnectNamedPipe(pipe_t);
            let _ = CloseHandle(ev_t);
            let _ = CloseHandle(pipe_t);
        }

        // 2. Round-trip payload from same-user client thread
        let pipe_name_ok = make_eject_pipe_name();
        let pipe_ok = create_secured_eject_pipe(&pipe_name_ok).unwrap();
        let ev_ok = unsafe { CreateEventW(None, true, false, None).unwrap() };
        let (ov_ok, conn_ok) = begin_pipe_connect(pipe_ok, ev_ok).unwrap();

        let client_pipe = pipe_name_ok.clone();
        let writer = std::thread::spawn(move || {
            use std::io::Write;
            let mut f = std::fs::OpenOptions::new()
                .write(true)
                .open(&client_pipe)
                .unwrap();
            f.write_all(b"OK\nvlc.exe\t4242\tI:\\clip.mp4\n").unwrap();
            f.flush().unwrap();
        });

        let raw = read_pipe_with_timeout(pipe_ok, ev_ok, ov_ok, conn_ok, None, 3000).unwrap();
        writer.join().unwrap();
        unsafe {
            let _ = DisconnectNamedPipe(pipe_ok);
            let _ = CloseHandle(ev_ok);
            let _ = CloseHandle(pipe_ok);
        }

        let blockers = parse_helper_pipe_response(&raw, Some(0)).unwrap();
        assert_eq!(blockers.len(), 1);
        assert_eq!(blockers[0].pid, Some(4242));
        assert_eq!(blockers[0].detail, r"I:\clip.mp4");
    }
}
