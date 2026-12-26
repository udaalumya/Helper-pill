# Milestone 5 Prototype Findings: "Why can't I eject?" (Non-Admin)

Prototype binary: [src/bin/eject_proto.rs](../src/bin/eject_proto.rs)  
Tested as a standard non-administrator user on Windows 11.

## Summary Verdict

**No single non-admin Windows API reliably identifies every app blocking a USB drive.**  
- **Individual open files** can be identified reliably without admin rights via **Restart Manager** (`RmGetList`), provided we know which file(s) to check.
- **Directory handles** (e.g., a terminal `cd` into `X:\folder` or an Explorer window) and **volume-level handles** cannot be reliably attributed without admin rights (enumerating all system handles via `NtQuerySystemInformation(SystemHandleInformation)` requires elevated/debug privileges for other processes' handles or fails to resolve paths reliably without elevation).
- Therefore, if we add this feature to the pill, we should combine **Restart Manager** (for open files we find) + **Kernel-PnP Event 225** (when an eject was just vetoed) and explicitly phrase uncertain matches as **"may be in use by ..."** (or offer a safe "Try Eject" + best-effort list rather than claiming certainty).

---

## Candidate Verification Results

### 1. Configuration Manager API (`CM_Request_Device_EjectW`)
- **Non-admin access:** **Works.** `CreateFileW` (with `0` access) + `IOCTL_STORAGE_GET_DEVICE_NUMBER`, `CM_Get_Device_Interface_ListW`, `CM_Locate_DevNodeW`, and `CM_Get_Parent` all succeeded without admin rights (`DeviceNumber = 2`, `devinst = 1`, `parent = 2`).
- **Limitation:** `CM_Request_Device_EjectW` actually attempts an eject (cannot be used passively without attempting removal), and when vetoed (`CR_REMOVE_VETOED`), `PNP_VETO_TYPE` + `VetoName` typically report the device/volume string (e.g., `PNP_VetoOutstandingOpen` with the device instance path) rather than the user-facing app name/PID holding a file handle.

### 2. System Event Log (`Microsoft-Windows-Kernel-PnP`, Event ID `225`)
- **Non-admin access:** **Works.** `EvtQuery` on the `System` channel with XPath `*[System[Provider[@Name='Microsoft-Windows-Kernel-PnP'] and EventID=225]]` succeeded without administrator rights (`EvtNext` returned `0x80070103` only because 0 Event 225 entries existed on this machine).
- **Limitation:** Event 225 is **reactive** — it is only written *after* an eject attempt is vetoed. It can surface `ProcessId` / `ProcessName` when Kernel-PnP attributes the veto, but does not always fire for every handle type before an eject is attempted.

### 3. Restart Manager (`RmStartSession`, `RmRegisterResources`, `RmGetList`)
- **Non-admin access on files:** **Works reliably.** Tested against `scratch\locked_test.txt` held open exclusively by another non-admin `powershell.exe` process:
  `RmGetList succeeded: 1 locking process(es): PID 31732 | AppName="Windows PowerShell 5.1" | AppType=RM_APP_TYPE(5)`.
- **Limitation on directories:** **Fails.** Tested against a directory path (`scratch\`), `RmGetList` failed with `WIN32_ERROR(5)` (`ERROR_ACCESS_DENIED`). Restart Manager only tracks individual file paths, not open directory handles or raw volume handles, and checking every file on a large USB drive would be slow.

---

## Recommendation for Pill Integration
If approved to add to the pill:
1. Detect removable drives (`GetDriveTypeW == DRIVE_REMOVABLE`).
2. Offer **Check / Eject**:
   - Check recent/top-level files on the drive with **Restart Manager** (`RmGetList`) for exact file locks, and check recent **Kernel-PnP Event 225** entries after an eject veto.
   - Present results honestly as **"may be in use by ..."** (with a **Close** + confirmation option for non-system user apps, never force-killing).
   - If nothing specific is found after a veto, state clearly that a background handle or open folder on the drive may be preventing eject.
