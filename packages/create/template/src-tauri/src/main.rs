#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    tauri::Builder::default()
        // Your own commands and other Tauri plugins go next to this one.
        .plugin(tauri_plugin_dockista::Builder::new().build())
        .setup(|app| Ok(tauri_plugin_dockista::open_windows(app.handle())?))
        .run(tauri::generate_context!())
        .expect("the app failed to start");
}
