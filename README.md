# Aether Pulse

**Aether Pulse** turns an Android phone (tuned for **Xiaomi Redmi 8** `19:9` landscape displays with notch cutout support) into an ultra-low-RAM secondary clock, hardware monitor, and remote Task Manager linked to your **Windows, Linux, or macOS** host over **ADB USB** (`adb reverse tcp:7878 tcp:7878`).

---

## Highlights

- **Ultra-Low-RAM Native Rust Host (`rust-host/`)**: Single-threaded Tokio + `sysinfo` + embedded HTML/CSS assets (`include_bytes!`). Runs in **~4–8 MB RAM** (no Python runtime, no heavy web frameworks, no terminal window on Windows, pauses polling when no phone is connected).
- **Separate Native Builds**: Compiles natively for **Windows (`.exe` with embedded icon)**, **Linux (`aether-pulse-linux`)**, **macOS (`AetherPulseControl.app` + binary)**, and **Android (`AetherPulse.apk`)**.
- **Tile & Border Customization**: Choose **Match Background**, **Soft Elevated**, or **Custom Color** tiles with adjustable padding (`4–14px`), grid gap (`2–12px`), opacity (`25–100%`), and customizable **Border Width (`0–3px`)**, **Style (`solid`, `dashed`, `dotted`)**, and **Color**.
- **Optional Widgets & Features**: Toggle **Watch/Timer**, **Tasks ↗**, **Focus Counter**, **World Clocks**, **Quick Tasks**, **System Power**, **Storage Health**, **Host Link**, **Laptop Battery**, **Media & PC Controls** (Play/Pause, Next, Prev, Mute, Lock PC), and **Quick Note** individually from the control panel.
- **Neutral Theme & Custom Borders**: Soft neutral stone/slate/graphite palettes with merged typography, seamless background-matched tiles, and customizable **Border Width (`0px` borderless up to `3px`)**, **Border Style (`solid`, `dashed`, `dotted`)**, and **Border Color**.
- **3D Flip Clock & Real-Time Graphs**: GPU-composited `320ms` 3D flip clock (`Bahnschrift` condensed default) plus `2 Hz` (`500ms`) 40-sample SVG graphs with guide lines, area fill, and exact `KB/s`–`MB/s` network scaling.
- **Dedicated GPU Detection**: Prioritizes discrete GPUs (`nvidia-smi` + `wmic`/PowerShell/`lspci`/`system_profiler`) over integrated/virtual adapters.
- **Detailed Task Manager**: One-tap `Tasks ↗` shortcut, sort by `CPU` / `RAM`, live filter, quick-launch chips, tap-to-inspect process bar (PID, status, RAM %, path), and remote `End Task` / `+ Run`.
- **19:9 Wallpaper Cropper + Staged Preview**: Drag-to-crop & zoom wallpapers to `1520×720` right inside the control panel. All edits stay in **Preview** until you click **Reload APK (Apply Changes)**, with a **Reverse Change** button to undo unapplied edits or revert the last applied APK state.
- **Persistent ADB + Disconnect**: Starts `adb` detached so ADB stays alive even if you close the host app; use **Disconnect ADB** inside the control panel whenever you want to tear down the tunnel.
- **Notch-Aware Landscape APK**: `MainActivity.java` reads `DisplayCutout` safe insets on launch and 180° rotation so content automatically resizes around the camera notch.

---

## Pre-Built Binaries (GitHub Actions)

Push this repository to GitHub and open the **Actions** tab. Workflow `.github/workflows/build-exe-and-apk.yml` automatically builds four separate artifacts:

| Platform | Artifact Name | Output File(s) |
| :--- | :--- | :--- |
| **Windows** | `AetherPulse-Windows-EXE` | `AetherPulseControl.exe` (no terminal, embedded icon) |
| **Linux** | `AetherPulse-Linux` | `aether-pulse-linux` |
| **macOS** | `AetherPulse-macOS` | `AetherPulseControl-macOS.zip` (`AetherPulseControl.app` + `aether-pulse-macos`) |
| **Android** | `AetherPulse-Android-APK` | `AetherPulse.apk` |

---

## Local Build Instructions

### Prerequisites
- **Desktop Host**: [Rust](https://rustup.rs/) (`cargo`, stable toolchain) + `adb` (Android Platform Tools) in `PATH`.
- **Android APK**: JDK 17 + Gradle 8.7 + Android SDK (`compileSdk 34`).

### 1. Windows (Native `.exe`)
```powershell
cd rust-host
cargo build --release
# Output: rust-host\target\release\aether-pulse-host.exe
```

### 2. Linux (Native Binary)
```bash
cd rust-host
cargo build --release
# Output: rust-host/target/release/aether-pulse-host
```

### 3. macOS (Native Binary)
```bash
cd rust-host
cargo build --release
# Output: rust-host/target/release/aether-pulse-host
```

### 4. Android (`.apk`)
```bash
gradle assembleDebug --no-daemon
# Output: app/build/outputs/apk/debug/app-debug.apk
```
*(Optional: place a `custom_icon.png` in the repo root before building in GitHub Actions to override the Android launcher icon.)*

---

## Quick Start (ADB USB)

1. Enable **USB Debugging** on your Android phone and connect via USB.
2. Install the APK:
   ```bash
   adb install -r AetherPulse.apk
   ```
3. Run your platform's native binary (`AetherPulseControl.exe`, `./aether-pulse-linux`, or `AetherPulseControl.app`).
   - It automatically sets up `adb reverse tcp:7878 tcp:7878`, launches the phone app, and opens the control panel at `http://127.0.0.1:7878/control`.
4. **Ultra-Low-RAM Headless Mode** (no browser window opened):
   ```bash
   # Windows
   AetherPulseControl.exe --headless
   # Linux / macOS
   ./aether-pulse-linux --headless
   ```
   Open `http://127.0.0.1:7878/control` in any browser only when you want to adjust settings.

---

## Project Structure

```text
├── rust-host/                  # Native low-RAM Rust host (Windows / Linux / macOS)
│   ├── Cargo.toml
│   ├── build.rs                # Embeds Windows .ico resource
│   └── src/main.rs             # Tokio HTTP/WebSocket server, sysinfo, ADB, GPU detection
├── app/                        # Android APK source (landscape notch-aware WebView)
│   └── src/main/
│       ├── java/com/aetherpulse/app/MainActivity.java
│       └── assets/index.html   # Synced phone display UI
├── laptop-host/                # Shared web UI assets (embedded into Rust binary) + icon
│   ├── control.html            # Control panel UI (preview, cropper, border & ADB controls)
│   ├── index.html              # Phone display UI
│   ├── manifest.json
│   └── app_icon.ico            # Multi-size Windows icon
└── .github/workflows/
    └── build-exe-and-apk.yml   # Separate native builds for Windows, Linux, macOS & Android
```
