// `include_image!` decodes icons into OUT_DIR at compile time, so the build
// script is required. Re-run it whenever a tray icon is regenerated.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    for state in ["idle", "active", "attention"] {
        for scale in ["", "@2x"] {
            println!(
                "cargo:rerun-if-changed=../../src-tauri/icons/tray/eye-{state}{scale}.png"
            );
        }
    }
}
