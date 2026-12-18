//! Compiles the Swift package in `swift/` when building for iOS.

fn main() {
    // No commands are exposed to the web view: only Rust calls the plugin.
    tauri_plugin::Builder::new(&[]).ios_path("swift").build();
}
