#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod backend;
mod gui;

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
    backend::start_backend_thread(std::sync::Arc::clone(&state), !headless);

    if headless {
        loop {
            std::thread::park();
        }
    } else {
        gui::run_native_gui(state);
    }
}
