# Aether Pulse — Native Rust GUI + Android ADB Display

Lightweight landscape Clock, Real-Time Hardware Monitor, Optional Widgets, and Remote Task Manager linking a **100% Native Rust Desktop App** (Windows `.exe`, Linux binary, macOS `.app`) with an **Android Phone (`AetherPulse.apk`)** over USB ADB (`adb reverse tcp:7878 tcp:7878`).

## Zero Browser Dependency & Low RAM
- **No Edge / Chrome / WebView2 / Electron**: Desktop control panel renders natively via Rust `eframe`/`egui` + OpenGL (`glow`).
- **RAM Usage**: ~15–30 MB with native control window open; ~5–8 MB in `--headless` mode.
- **No Console Window on Windows**: Built with `#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]` and embedded `app_icon.ico`.
- **Persistent Detached ADB**: `adb start-server` spawns detached (`DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW`) so ADB keeps running even if you close the desktop app.

## Features
- **Appearance, Borders & Tiles**: Neutral Stone / Warm Neutral / Cool Neutral / Graphite palettes, Custom Accent, 3D Flip or Digital Clock, 4 fonts (`Bahnschrift Condensed` default), Border width (`0–3px`), style (`solid`/`dashed`/`dotted`) & color, Tile surface (`Match Background` / `Soft Elevated` / `Custom Color`), padding, gap, and opacity.
- **Optional Features & Widgets**: Toggle screens (`Clock`, `Monitor`, `Widgets`, `Tasks`), cards (`CPU`, `GPU`, `RAM`, `NET`), and widgets (`Focus Timer`, `World Clock`, `Mini Tasks`, `Power/Thermal`, `Storage`, `Host`, `Battery`, `Media & PC Controls`, `Quick Note`).
- **Native 19:9 Wallpaper Cropper**: Native OS file picker (`rfd`) + `image` crate cropping to `1520×720` JPEG with Zoom, Pan X/Y, Dim, and Blur.
- **Staged Preview → Apply on `Reload APK` + `Reverse Change`**: Edits preview live in the native 19:9 Redmi 8 frame; phone updates only when you click **Reload APK (Apply)**. **Reverse Change** reverts draft edits or undoes the last applied APK config.
- **Dedicated GPU Priority & 2 Hz Telemetry**: Prioritizes discrete GPUs (`nvidia-smi`, WMI/CIM, `lspci`, `system_profiler`), streaming 500ms telemetry + 40-sample graphs and Top 20 Task Manager over WebSocket.
- **Notch-Aware Android APK**: Uses `LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES` + `DisplayCutout` insets.

## Build & Run
### GitHub Actions (Automatic)
Push to `main`/`master` or run **Build Native AetherPulse** in Actions to download:
- `AetherPulse-Windows-EXE` (`AetherPulseControl.exe`)
- `AetherPulse-Linux` (`aether-pulse-linux`)
- `AetherPulse-macOS` (`AetherPulseControl-macOS.zip`)
- `AetherPulse-Android-APK` (`AetherPulse.apk`)

### Local Rust Build
```bash
# Ubuntu/Debian prerequisite:
sudo apt-get install -y pkg-config libgtk-3-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libxkbcommon-dev libgl1-mesa-dev

cd rust-host
cargo build --release
```

### CLI Flags
- `--port 7878` — Custom HTTP/WS/ADB port (default `7878`)
- `--headless` — Run telemetry + ADB daemon only (~5–8 MB RAM, no GUI window)
