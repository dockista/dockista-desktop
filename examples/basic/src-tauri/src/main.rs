#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    let mut dockista = tauri_plugin_dockista::Builder::new();
    // For the self-test: other apps than those in tauri.conf.json, and all messages on stdout.
    if let Some(path) = std::env::args().nth(1) {
        let text = std::fs::read_to_string(&path).expect("the file with the apps");
        dockista = dockista.apps(serde_json::from_str(&text).expect("a list of apps"));
    }
    if std::env::var_os("DOCKISTA_TRACE").is_some() {
        dockista = dockista.on_message(|message| println!("bus {}", serde_json::to_string(message).unwrap()));
    }
    tauri::Builder::default()
        .plugin(dockista.build())
        .setup(|app| {
            tauri_plugin_dockista::open_windows(app.handle())?;
            for id in std::env::var("DOCKISTA_LAUNCH").unwrap_or_default().split(',').filter(|id| !id.is_empty()) {
                tauri_plugin_dockista::open_app(app.handle(), id)?;
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the app failed to start");
}
