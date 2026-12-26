use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use windows::core::{implement, w, BOOL, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, S_OK};
use windows::Win32::System::Com::{CoTaskMemFree, IDataObject};
use windows::Win32::System::Ole::{
    DoDragDrop, IDropSource, IDropSource_Impl, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK,
    DROPEFFECT_MOVE, DROPEFFECT_NONE,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{
    FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_Screenshots, ILCreateFromPathW, ILFree,
    IShellFolder, SHBindToParent, SHGetKnownFolderPath, ShellExecuteW, KF_FLAG_DEFAULT,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};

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
            DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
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
