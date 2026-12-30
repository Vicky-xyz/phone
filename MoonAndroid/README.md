# Moon for Android (v2.9)

Offline Android music player powered by a native **Rust core (`moon-core`)** via JNI + Jetpack Compose & Media3 shell.

## Architecture
- `MoonAndroid/moon-core/` — Native Rust (`libmoon_core.so` via `cargo-ndk`): natural sorting, multi-term search, `.lrc` parser, SHA-256 lyric keys, HSV dominant color extraction, FFT bin smoothing, 10-preset EQ band interpolation, fade & sleep volume math.
- `MoonAndroid/app/` — Modular Jetpack Compose UI (`MainActivity.kt`, `Components.kt`, `Visualizer.kt`, `CustomizeWindow.kt`, `Sheets.kt`, `Theme.kt`, `Motion.kt`), `PlaybackService`, `PlayerHolder`, `MoonWidget`, `Models.kt`, `MoonCore.kt`.

## Fixes in v2.9
- Foreground service start uses `ContextCompat.startForegroundService()` (Android 12+ safe).
- `PlayerHolder` suspends volume/FFT loops when idle and releases `ExoPlayer`/`Equalizer`/`BassBoost`/`Visualizer` cleanly on service destroy.
- Off-main-thread JSON persistence (`Dispatchers.IO.limitedParallelism(1)`) + in-memory play-count cache.
- Widget restores persisted last queue after process death.
- Scoped-storage `MediaStore.Audio.Media.RELATIVE_PATH` (API 29+) + SAF folder path extraction.
- SHA-256 128-bit lyric keys (replaces 32-bit `hashCode`).
- R8 minification + resource shrinking enabled in release builds (`proguard-rules.pro`).
- Ambient glow and visualizer animations pause when playback is paused.
- Removed dead `wallZoom`/`wallX`/`wallY` settings; `android:allowBackup="false"`.

## Build
GitHub Actions (`.github/workflows/build-apk.yml`) runs `cargo test`, builds `libmoon_core.so` for `arm64-v8a`, `armeabi-v7a`, `x86_64` via `cargo-ndk`, and builds `app-debug.apk` (plus signed `app-release.apk` when `KEYSTORE_BASE64`, `KEYSTORE_PASSWORD`, `KEY_ALIAS`, `KEY_PASSWORD` secrets are configured).
