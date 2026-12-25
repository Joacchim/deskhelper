//! Links the VC runtime in and the Universal CRT from Windows, as tauri-build does for the app,
//! so the Updater needs no Visual C++ install.

fn main() {
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        static_vcruntime::metabuild();
    }
}
