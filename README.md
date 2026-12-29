# Aether Pulse

**Aether Pulse** (`v2.0.0`) turns an Android phone (tuned for `19:9` landscape displays such as Xiaomi Redmi 8 `1520×720`, with notch cutout support) into an ultra-low-RAM secondary clock, live hardware monitor, and remote Task Manager linked to a **Windows** or **Linux** host over **ADB USB** (`adb reverse tcp:7878 tcp:7878`).

Works **100% offline**—no Wi-Fi, mobile data, or internet connection is required. The phone connects to `127.0.0.1:7878`, which ADB forwards directly over the USB cable to the host binary.

## Highlights

- **Entry-Point Browser Chooser (Edge Default)**: On launch, a native browser picker lets you choose **Microsoft Edge (Default)**, **Google Chrome**, **Brave**, **Chromium** (Linux), **Firefox**, **System Default**, or **Headless (No Browser)** before the server, ADB tunnel, or control window starts. Canceling the picker exits cleanly without opening the app. Check **Remember choice** to skip the prompt on future launches (or pass `--browser <name>` / `--choose-browser`).
- **Ultra-Low-RAM Native Rust Host (`rust-host/`)**: Single-threaded Tokio (`current_thread`) + `sysinfo = "=0.30.13"` + embedded web assets (`include_bytes!`). No terminal window on Windows (`windows_subsystem = "windows"`), pauses telemetry polling when zero WebSocket clients are connected, and supports `--headless` mode.
- **Native Builds (Windows, Linux & Android)**: Compiles natively for **Windows** (`AetherPulseControl.exe` with embedded `app_icon.ico`), **Linux** (`aether-pulse-linux`), and **Android** (`AetherPulse.apk`).
- **4 Phone Screens**:
  1. **Overview**: 3D flip or digital clock (`Clock` / `Watch` / `Timer`), Day Progress bar, and 2×2 live hardware grid (CPU, GPU, RAM/Swap/Drives, Network) with `2 Hz` (`500ms`) 40-sample SVG sparklines.
  2. **Task Manager & Thermals**: CPU/GPU/RAM/VRM/NVMe thermal cards + top 20 processes (refreshed every `2s`), sort by CPU or RAM, live filter, quick-launch chips (`taskmgr`, `notepad`, `calc`, `explorer`), tap-to-inspect detail bar, remote `+ Run`, and `End Task`.
  3. **Widgets**: Individually toggleable **Focus Counter**, **World Clocks** (IST, UTC, New York, Tokyo), **Quick Tasks**, **System Power**, **Storage Health**, **Host Link**, **Laptop Battery**, **Media & PC Controls** (`playpause`, `next`, `prev`, `mute`, `lock`), and **Quick Note**.
  4. **Focus Clock**: Full-screen flip or digital clock with compact CPU/GPU/RAM footer.
- **Dedicated GPU Detection**: Prioritizes discrete GPUs (`nvidia-smi` live usage/temp/watts/VRAM, with fallback to `wmic`/PowerShell on Windows and `lspci` on Linux) over integrated/virtual adapters.
- **Theming, Layout & 19:9 Wallpaper Cropper**:
  - 4 palettes: `twilight`, `warm-stone`, `cool-slate`, `charcoal-onyx`, plus custom accent color.
  - Tile modes (`bg`, `elevated`, `custom`), padding (`4–16px`), gap (`2–14px`), opacity (`20–100%`), border width (`0–4px`), style (`solid`/`dashed`/`dotted`), UI scale (`65–125%`), clock model (`flip`/`digital`), font (`condensed`/`mono`/`sans`/`serif`), and `°C`/`°F` unit toggle.
  - Built-in `1520×720` drag/zoom wallpaper cropper with dim/blur/fit/position controls, staged preview, and **Reverse Change** (undo/revert via `prev_config`).
- **Persistent Detached ADB**: Spawns `adb start-server` detached so the ADB daemon stays alive if the host closes; includes **Disconnect ADB** to cleanly drop the WebSocket and remove `adb reverse`.
- **Notch-Aware Landscape Android APK**: `MainActivity.java` locks immersive fullscreen, keeps the screen awake (`FLAG_KEEP_SCREEN_ON`), loads `file:///android_asset/index.html`, and injects `DisplayCutout` safe insets via `window.__setNotchInsets(...)`.

## Pre-Built Binaries (GitHub Actions)

Workflow `.github/workflows/build-exe-and-apk.yml` triggers on push to `main`/`master` or manual `workflow_dispatch`:

| Platform | Artifact Name | Output File |
| :--- | :--- | :--- |
| **Windows** | `AetherPulse-Windows-EXE` | `AetherPulseControl.exe` (no console window, embedded icon) |
| **Linux** | `AetherPulse-Linux` | `aether-pulse-linux` |
| **Android** | `AetherPulse-Android-APK` | `AetherPulse.apk` |

*(Optional: place `custom_icon.png` in the repo root to override `app/src/main/res/mipmap-xxxhdpi/ic_launcher.png` during CI builds.)*

## Quick Start (ADB USB)

1. Enable **USB Debugging** on the Android phone and connect via USB.
2. Ensure `adb` (Android Platform Tools) is in `PATH`, then install the APK:
   ```bash
   adb install -r AetherPulse.apk
   ```
3. Run the native host binary:
   - **Windows**: `AetherPulseControl.exe`
   - **Linux**: `./aether-pulse-linux`
   - Pick a browser in the entry-point dialog (**Microsoft Edge** is pre-selected by default) and click **Launch** (or press `Enter`). Only after confirmation does the host bind `0.0.0.0:7878`, run `adb reverse tcp:7878 tcp:7878`, start `com.aetherpulse.app/.MainActivity`, and open `http://127.0.0.1:7878/control` in the chosen browser (`1280×740` app mode for Chromium-based browsers, `--new-window` for Firefox).

### CLI Flags & Environment Variables

```bash
# Launch directly with Edge (skip picker)
AetherPulseControl.exe --browser edge

# Launch directly with Chrome / Brave / Firefox / System Default
AetherPulseControl.exe --browser chrome
./aether-pulse-linux --browser brave

# Force showing the browser picker even if "Remember choice" was saved
AetherPulseControl.exe --choose-browser

# Headless / Minimum-RAM mode (no picker, no browser window)
AetherPulseControl.exe --headless
./aether-pulse-linux --headless
```

Supported options:
- `--browser <name>` / `--browser=<name>` / `-b <name>` or `BROWSER=<name>` env var: `edge` (default), `chrome`, `brave`, `chromium` (Linux), `firefox`, `default`, `headless`/`none`, or `ask`.
- `--choose-browser` / `--ask-browser` — force the entry-point browser picker even when `rememberBrowser` is `true` in `config.json`.
- `--headless`, `--no-ui`, or `-q` — run telemetry & ADB server without opening a browser window (open `http://127.0.0.1:7878/control` manually whenever needed; on Windows you can also double-click `laptop-host\start_headless.bat`).
- `PORT` — override default port `7878` (e.g., `PORT=8080 ./aether-pulse-linux`).

### Python Fallback (`laptop-host/server.py`)

If you prefer running without compiling Rust:

```bash
cd laptop-host
pip install -r requirements.txt   # psutil>=5.9.0
python server.py
```

On Windows, `laptop-host/start_adb.bat` automates `adb reverse`, launches the APK, opens `http://127.0.0.1:7878/control`, and starts `server.py`.

## Local Build Instructions

### Prerequisites
- **Desktop Host**: [Rust](https://www.google.com/search?q=https%3A%2F%2Frustup.rs%2F) stable toolchain (`cargo`, edition `2021`) + `adb` in `PATH`.
- **Android APK**: JDK 17 + Gradle `8.7` + Android SDK (`compileSdk 34`, `minSdk 24`, `targetSdk 34`).

### 1. Windows (`.exe`)
```powershell
cd rust-host
cargo build --release
# Output: rust-host\target\release\aether-pulse-host.exe
```

### 2. Linux
```bash
cd rust-host
cargo build --release
# Output: rust-host/target/release/aether-pulse-host
```

### 3. Android (`.apk`)
```bash
gradle assembleDebug --no-daemon
# Output: app/build/outputs/apk/debug/app-debug.apk
```

## HTTP & WebSocket API

Default base URL: `http://127.0.0.1:7878` (configurable via `PORT`).

| Method & Path | Description |
| :--- | :--- |
| `GET /` | Serves embedded phone display UI (`index.html`) |
| `GET /control` | Serves embedded desktop control panel (`control.html`) |
| `GET /manifest.json` | Web app manifest |
| `GET /ws` | WebSocket stream: sends initial `config`, latest `telemetry`, `2 Hz` telemetry ticks, and `command` events |
| `GET /api/config` | Returns current persisted configuration JSON |
| `POST /api/config` | Merges & saves `config.json` (up to `15 MB` payload for base64 wallpapers) and broadcasts to clients |
| `POST /api/config/reverse` | Swaps current config with `prev_config`, saves, and broadcasts |
| `POST /api/command` | Broadcasts `{ action, slide }` (`goto_slide`, `reload`, `disconnect`) |
| `GET /api/adb/status` | Returns `adb devices` status and `connected_clients` count |
| `POST /api/adb/connect` | Runs `adb reverse tcp:<PORT> tcp:<PORT>` and launches `com.aetherpulse.app/.MainActivity` |
| `POST /api/adb/restart` | Runs `adb kill-server`, detached `adb start-server`, reverse tunnel, and APK launch |
| `POST /api/adb/disconnect` | Broadcasts `disconnect` and runs `adb reverse --remove tcp:<PORT>` |
| `GET /api/telemetry` | Returns latest telemetry snapshot JSON (`503` while warming up) |
| `POST /api/processes/run` | Spawns `{ command, args }` on host |
| `POST /api/processes/{pid}/kill` | Terminates host process by PID |
| `POST /api/media/{action}` | Host media/lock control (`playpause`, `next`, `prev`, `mute`, `lock`) |

Configuration (including `browser` and `rememberBrowser`) is saved to `config.json` next to the host executable.

## Project Structure

```text
├── rust-host/                         # Native low-RAM Rust host (Windows & Linux)
│   ├── Cargo.toml                     # v2.0.0, size-optimized release profile (opt-level="z", lto)
│   ├── build.rs                       # Embeds laptop-host/app_icon.ico on Windows
│   └── src/main.rs                    # Entry-point browser chooser, Tokio HTTP/WS server, sysinfo, ADB
├── app/                               # Android APK (com.aetherpulse.app, SDK 24–34)
│   ├── build.gradle
│   └── src/main/
│       ├── AndroidManifest.xml
│       ├── java/com/aetherpulse/app/MainActivity.java
│       ├── assets/index.html          # Phone display UI
│       └── res/mipmap-xxxhdpi/ic_launcher.png
├── laptop-host/                       # Shared embedded web UI assets + Python fallback
│   ├── control.html                   # Desktop control panel (preview, cropper, ADB controls)
│   ├── index.html                     # Phone display UI (embedded into Rust binary)
│   ├── manifest.json
│   ├── config.json                    # Default configuration template
│   ├── app_icon.ico                   # Windows executable icon
│   ├── server.py                      # Python asyncio fallback host
│   ├── requirements.txt               # psutil>=5.9.0
│   ├── start_adb.bat                  # Windows ADB + Python launcher
│   └── start_headless.bat             # Windows headless launcher for AetherPulseControl.exe
├── .github/workflows/
│   └── build-exe-and-apk.yml          # GitHub Actions CI build workflow (Windows, Linux & Android)
├── build.gradle
├── gradle.properties
├── settings.gradle
└── README.md
```