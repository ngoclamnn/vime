fn main() {
    println!("cargo:rerun-if-changed=assets/vime.ico");
    slint_build::compile("ui/main.slint").expect("failed to compile Slint UI");
    embed_windows_icon();
}

/// Put the icon and version metadata in the .exe so Explorer, the taskbar and
/// Alt-Tab show the Vime icon.
fn embed_windows_icon() {
    // Build scripts run on the host, so check both the host and the target.
    if !cfg!(windows) || std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let mut res = winresource::WindowsResource::new();
    res.set_icon("assets/vime.ico");
    res.set("FileDescription", "Vime - Vietnamese input method");
    res.set("ProductName", "Vime");
    res.set("LegalCopyright", "MIT License");
    res.set("OriginalFilename", "vime-gui.exe");
    res.set_language(0x0409);

    if let Err(err) = res.compile() {
        println!("cargo:warning=could not embed the Windows icon: {err}");
    }
}
