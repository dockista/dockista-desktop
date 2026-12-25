fn main() {
    // Turns each command into a permission. permissions/*.toml groups them.
    tauri_plugin::Builder::new(&[
        "publish",
        "subscribe",
        "apps",
        "open_app",
        "open_workspace",
        "workspace_attach",
        "workspace_sync",
        "workspace_undock",
        "workspace_focus",
        "workspace_under_cursor",
        "workspace_tear_off",
        "workspace_place",
    ])
    .build();
}
