# tauri-plugin-dockista

The Rust side of [dockista desktop](https://github.com/dockista/dockista-desktop): desktop apps in which users arrange
panels and existing web apps in tabs, split panes and several windows. Windows only so far.

```rust
tauri::Builder::default()
    .plugin(tauri_plugin_dockista::Builder::new().build())
    .setup(|app| Ok(tauri_plugin_dockista::open_windows(app.handle())?))
```

The pages of the app use [`@dockista/desktop`](https://www.npmjs.com/package/@dockista/desktop). To start a new app with both:

```bash
npm create @dockista/desktop my-app
```

[Getting started](https://github.com/dockista/dockista-desktop/blob/main/docs/getting-started.md) ·
[Configuration](https://github.com/dockista/dockista-desktop/blob/main/docs/configuration.md) ·
[Security](https://github.com/dockista/dockista-desktop/blob/main/docs/security.md)

## License

[Apache-2.0](https://github.com/dockista/dockista-desktop/blob/main/LICENSE), © Andreas Köhn
