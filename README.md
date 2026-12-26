# Helper Pill

First early release of Helper Pill for Windows 11.

- Recent files from Downloads, Desktop and Screenshots
- Downloads tidy-up (old installers and duplicates)
- See which apps use the most memory and CPU
- USB eject helper

Note: the app is not code-signed, so Windows may warn you.  
Undo only reverses the last tidy-up move, until you quit.

## Build from source

Requires Rust (MSVC toolchain) and Visual Studio C++ Build Tools on Windows 11:

```powershell
cargo build --release
.\target\release\helper-pill.exe
```
