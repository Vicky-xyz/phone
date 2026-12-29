#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod backend;

use std::sync::{mpsc, Arc};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::WebViewBuilder;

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
    backend::start_backend_thread(Arc::clone(&state), !headless, Some(ready_tx));
    let _ = ready_rx.recv_timeout(std::time::Duration::from_secs(3));

    if headless {
        loop {
            std::thread::park();
        }
    }

    let url = format!("http://127.0.0.1:{port}/control");
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Aether Pulse Control")
        .with_inner_size(LogicalSize::new(1240.0, 760.0))
        .with_min_inner_size(LogicalSize::new(880.0, 560.0))
        .build(&event_loop)
        .expect("Failed to create window");

    #[cfg(target_os = "linux")]
    let _webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window.default_vbox().expect("vbox");
        WebViewBuilder::new_gtk(vbox)
            .with_url(&url)
            .with_background_color((28, 27, 25, 255))
            .build()
            .expect("Failed to create Linux WebView")
    };

    #[cfg(not(target_os = "linux"))]
    let _webview = WebViewBuilder::new(&window)
        .with_url(&url)
        .with_background_color((28, 27, 25, 255))
        .build()
        .expect("Failed to create WebView");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *control_flow = ControlFlow::Exit;
        }
    });
}
