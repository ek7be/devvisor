#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    devvisor_app::run(tauri::generate_context!());
}
