#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod backend;

use std::process::Command;
use std::sync::{mpsc, Arc};

fn launch_in_chrome(url: &str) {
    let app_arg = format!("--app={url}");
    let flags = [
        app_arg.as_str(),
        "--window-size=1240,760",
        "--disable-extensions",
        "--renderer-process-limit=1",
        "--js-flags=--max-old-space-size=48",
    ];

    #[cfg(target_os = "windows")]
    {
        let mut candidates: Vec<String> = vec![
            r"C:\Program Files\Google\Chrome\Application\chrome.exe".to_string(),
            r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe".to_string(),
        ];
        if let Ok(local) = std::env::var("LOCALAPPDATA") {
            candidates.push(format!(r"{local}\Google\Chrome\Application\chrome.exe"));
        }
        for path in &candidates {
            if std::path::Path::new(path).exists() && Command::new(path).args(&flags).spawn().is_ok()
            {
                return;
            }
        }
        if Command::new("chrome.exe").args(&flags).spawn().is_ok() {
            return;
        }
        let _ = backend::bg_cmd("cmd").args(["/C", "start", "", url]).spawn();
    }

    #[cfg(target_os = "linux")]
    {
        for bin in [
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
        ] {
            if Command::new(bin).args(&flags).spawn().is_ok() {
                return;
            }
        }
        let _ = Command::new("xdg-open").arg(url).spawn();
    }

    #[cfg(target_os = "macos")]
    {
        let chrome_mac = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
        if std::path::Path::new(chrome_mac).exists()
            && Command::new(chrome_mac).args(&flags).spawn().is_ok()
        {
            return;
        }
        let _ = Command::new("open").args(["-a", "Google Chrome", url]).spawn();
    }
}

fn main() {
    let mut port: u16 = 7878;
    let mut headless = false;

    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--port" => {
                if let Some(p) = args.next().and_then(|s| s.parse().ok()) {
                    port = p;
                }
            }
            "--headless" => headless = true,
            _ => {}
        }
    }

    let state = backend::AppState::new(port);
    let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);
    backend::start_backend_thread(Arc::clone(&state), true, Some(ready_tx));
    let _ = ready_rx.recv_timeout(std::time::Duration::from_secs(3));

    if !headless {
        let url = format!("http://127.0.0.1:{port}/control");
        launch_in_chrome(&url);
    }

    // Keep low-RAM Rust backend + ADB telemetry alive (~5-8 MB RAM even after Chrome window closes)
    loop {
        std::thread::park();
    }
}
