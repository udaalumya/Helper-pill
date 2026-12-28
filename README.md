<div align="center">

<img src="docs/images/logo.png" width="88" alt="Helper Pill logo">

# Helper Pill

**A small always-on-top pill at the top of your Windows 11 screen for everyday PC annoyances.<br>Written in Rust.**

[![Latest release](https://img.shields.io/github/v/release/udaalumya/Helper-pill)](https://github.com/udaalumya/Helper-pill/releases/latest)
[![Stars](https://img.shields.io/github/stars/udaalumya/Helper-pill?style=flat&color=EAB308)](https://github.com/udaalumya/Helper-pill/stargazers)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE)
![Windows 11 x64](https://img.shields.io/badge/Windows-11%20%C2%B7%20x64-0078D4)

### [⬇ Download](https://github.com/udaalumya/Helper-pill/releases/latest/download/helper-pill.exe) · [What's new](https://github.com/udaalumya/Helper-pill/releases/latest)

</div>

Helper Pill sits quietly at the top centre of your screen. Point at it (or click it) to reach your newest files, clean up Downloads, see what is slowing your PC down, or safely eject USB drives.

- **Light & quiet.** Built in Rust with Win32, Direct2D, DirectWrite, and `Windows.UI.Composition`. Uses near-zero CPU when idle.
- **Private & offline.** No internet access, no accounts, and no telemetry.
- **Out of the way.** Never steals keyboard focus, hides over fullscreen apps, and shrinks to a thin line when a window is maximised on the same monitor.
- **Safe by design.** Tidy-up never deletes files (it moves them to `Downloads\To review` with Undo), Slow PC never force-kills apps, and Eject never claims a drive is safe to unplug unless `CM_Request_Device_EjectW` succeeds with no veto.

<table>
<tr>
<td width="50%"><img src="docs/images/recent.png?v=0.3.1" alt="Recent files — click to open or drag to drop"></td>
<td width="50%"><img src="docs/images/tidy-up.png?v=0.3.1" alt="Downloads tidy-up showing old installers and duplicates with pill switches and Undo"></td>
</tr>
<tr>
<td width="50%"><img src="docs/images/slow-pc.png?v=0.3.1" alt="Slow PC view showing grouped memory and CPU usage with app icons"></td>
<td width="50%"><img src="docs/images/eject.png?v=0.3.1" alt="Eject tab showing removable drives and the blocker reported by the secured elevated helper"></td>
</tr>
</table>

<p align="center">
<img src="docs/images/settings-preview.png?v=0.3.1" width="90%" alt="Helper Pill Settings window with Appearance options and live pill preview">
</p>

<p align="center">
<img src="docs/images/thin-line.png?v=0.3.1" width="90%" alt="Closed pill shrunk to a thin line over a maximised window">
</p>

## Features

- **Recent:** Lists the newest files from Downloads, Desktop, and Screenshots with real Windows file icons. Click any row to open it, or drag it straight into an email or editor (copy and link only, never move). Unfinished downloads are ignored.
- **Tidy-up:** Finds `.exe`/`.msi` installers older than 30 days and exact duplicates (by size, then BLAKE3 hash, ignoring empty files and preferring to keep original names over `(1)` or `copy`). Nothing is ticked by default. Ticked files move to `Downloads\To review` without overwriting existing files or leaving partial copies, with Undo.
- **Slow PC:** Groups processes by app with real app icons, explains CPU and memory usage in one plain sentence, and lets you ask an app to close normally (with confirmation). System processes are protected.
- **Eject:** Lists connected USB and removable drives on their own rows and updates automatically when drives are plugged in or removed. Ejects without admin rights first; if blocked and no app can be named, **Find what's using it** launches a separate read-only elevated helper (`eject_helper.exe`) from beside `helper-pill.exe` and returns results over a secured, user-restricted named pipe with a timeout (never `%TEMP%`). Failures and cancellations are reported separately from "nothing found".
- **Popups & closed status:** Briefly shows non-focusing status or one-action popups for genuinely new finished downloads and newly plugged USB drives (can be toggled off in Settings).
- **Settings:** Right-click the tray icon and choose **Settings** for **General** (Start with Windows), **Behaviour** (Open on Hover/Click, Delay, Hide in fullscreen, Popups), and **Appearance** (Theme, Accent, Size, Opacity, and a live preview).

## Install & Run

1. Download `helper-pill.exe` (and `eject_helper.exe` into the same folder if you want the optional elevated **Find what's using it** check) from the [Releases](https://github.com/udaalumya/Helper-pill/releases/latest) page.
2. Run `helper-pill.exe`. Only one instance runs at a time.

> **Note:** The app is not code-signed, so Windows SmartScreen may warn you on first run. Only run a copy downloaded from this repository.

## Your data

Everything stays local on your PC:

| What | Where |
|---|---|
| Settings | `%LOCALAPPDATA%\HelperPill\settings.txt` |
| Tidy-up moved files & log | `Downloads\To review\` and `Downloads\To review\move-log.txt` |

## Limitations

- **Undo** reverses the last tidy-up move while the app stays open (and keeps any un-restored entries for retry if a restore fails). After you quit, move files back from `Downloads\To review` using `move-log.txt`.
- **Eject** cannot always identify what is holding a drive without admin rights, especially an open folder. See [the findings](docs/eject-findings.md). Never unplug a drive unless it was safely ejected.

## Build from source

You need [Rust](https://rustup.rs) and Visual Studio Build Tools with **Desktop development with C++**.

```powershell
git clone https://github.com/udaalumya/Helper-pill.git
cd Helper-pill
cargo test
cargo build --release
```

The binaries are built at `target\release\helper-pill.exe` and `target\release\eject_helper.exe`.

## License

[MIT](LICENSE).
