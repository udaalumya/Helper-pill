# Helper Pill

A small pill at the top of your Windows 11 screen for everyday PC annoyances. Written in Rust. Early version (0.2.0).

## Features

- **Recent:** newest files from Downloads, Desktop and Screenshots. Click to open, or drag into another app.
- **Tidy-up:** finds `.exe`/`.msi` installers older than 30 days and exact duplicates. Nothing is ticked by default. Ticked files move to `Downloads\To review`.
- **Slow PC:** shows the apps using the most memory and processor, and can ask an app to close after you confirm.
- **Eject:** lists each connected USB or removable drive on its own row with an **Eject** button, and updates automatically when drives are plugged in or removed. Ejects without admin rights first; if blocked and no app can be named, **Find what's using it** launches a separate read-only elevated helper (`eject_helper.exe`) to check open files, folders, running programs, and loaded modules on that drive.
- **Settings:** right-click the tray icon and choose **Settings** to configure **General** (Start with Windows), **Behaviour** (open on Hover or Click, delay, hide in fullscreen), and **Appearance** (Theme, Accent, Size, Opacity).

The pill uses Windows 11 backdrop blur (with a solid fallback when transparency effects are off), expands on hover by default, and hides during fullscreen apps. To quit, right-click its tray icon.

## Limitations

- **Undo** reverses only the last move, and only until you quit. After that, move files back from `To review` yourself. Moves are recorded in `move-log.txt` there.
- **Eject** cannot always tell what is using a drive, especially an open folder. See [the findings](docs/eject-findings.md). Don't unplug a drive unless it was ejected.

## Run

Download `helper-pill.exe` from the Releases page, if a release is available, and run it. The app is not code-signed, so Windows may warn you. Only run a copy you got from this repository.

## Build from source

You need [Rust](https://rustup.rs) and Visual Studio Build Tools with **Desktop development with C++**.

```powershell
git clone https://github.com/udaalumya/Helper-pill.git
cd Helper-pill
cargo test
cargo build --release
```

The program is created at `target\release\helper-pill.exe` (alongside `target\release\eject_helper.exe` for optional read-only admin eject checks).
