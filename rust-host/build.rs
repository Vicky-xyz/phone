fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("../laptop-host/app_icon.ico");
        res.set("ProductName", "Aether Pulse Control");
        res.set("FileDescription", "Aether Pulse Low-RAM Control Panel & ADB Host");
        if let Err(e) = res.compile() {
            println!("cargo:warning=Could not embed Windows icon: {e}");
        }
    }
}
