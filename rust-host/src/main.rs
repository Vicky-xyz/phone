#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod backend;

use std::net::{SocketAddr, TcpStream};
use std::process::Command;
use std::sync::{mpsc, Arc};
use std::time::Duration;

fn log_line(msg: &str) {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let path = dir.join("aether_pulse.log");
            let _ = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .and_then(|mut f| {
                    use std::io::Write;
                    writeln!(f, "{msg}")
                });
        }
    }
}

fn launch_in_chrome(url: &str) {
    let app_arg = format!("--app={url}");
    let flags = [app_arg.as_str(), "--window-size=1240,760"];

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
    std::panic::set_hook(Box::new(|info| {
        log_line(&format!("PANIC: {info}"));
    }));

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

    let url = format!("http://127.0.0.1:{port}/control");

    // Single-instance guard: if already running on port, reopen Chrome UI and exit
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    if TcpStream::connect_timeout(&addr, Duration::from_millis(200)).is_ok() {
        if !headless {
            launch_in_chrome(&url);
        }
        return;
    }

    let state = backend::AppState::new(port);
    let (ready_tx, ready_rx) = mpsc::sync_channel::<()>(1);
    backend::start_backend_thread(Arc::clone(&state), true, Some(ready_tx));
    if ready_rx.recv_timeout(Duration::from_secs(3)).is_err() {
        log_line(&format!("WARN: server bind timeout on port {port}"));
    }

    if !headless {
        launch_in_chrome(&url);
    }

    // Keep single low-RAM Rust backend + ADB telemetry alive (~5-8 MB RAM)
    loop {
        std::thread::park();
    }
}
