//! Builds the Tauri context and embeds the manifest that sets `uiAccess` (D22). Only for
//! Windows: on other systems the program is a stub.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let windows = tauri_build::WindowsAttributes::new().app_manifest(include_str!("deskhelper.manifest"));
    if let Err(e) = tauri_build::try_build(tauri_build::Attributes::new().windows_attributes(windows)) {
        println!("cargo::error=tauri build failed: {e:#}");
    }
}
