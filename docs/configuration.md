# Configuration

## `plugins.dockista` in tauri.conf.json

| Key | Default | |
| --- | --- | --- |
| `apps` | none | The web apps, see below |
| `workspacePage` | `index.html` | The page `openWorkspace` shows |
| `workspaceTitle` | the product name | Its title |
| `singleSignOn` | `false` | Offers the Windows account of the user to web apps that sign in with Microsoft Entra ID |
| `smartScreen` | `true` | Checks addresses with Microsoft Defender SmartScreen |

Each entry in `apps`:

| Key | Default | |
| --- | --- | --- |
| `id` | | Unique, your choice |
| `title` | | Shown on the tab |
| `url` | | `https`, or `http` for localhost. An origin of its own for each app |
| `permissions` | none | `camera`, `microphone`, `geolocation`, `notifications`, `clipboardRead`, `displayCapture` |
| `popups` | `true` | Whether the app may open windows |

A key that is misspelled is an error at the start.

## Windows

Every window in `app.windows` needs `"create": false`. `open_windows` opens them.

```json
"windows": [{ "create": false, "label": "main", "title": "My app", "width": 1280, "height": 800 }]
```

## Capabilities

Tauri lets a page call only what a capability allows. Your windows need `dockista:default`. Windows that are
popped out or opened with `openWorkspace` have labels that start with `dockista-workspace-`:

```json
{
  "identifier": "own-windows",
  "windows": ["main", "dockista-workspace-*"],
  "permissions": ["dockista:default"]
}
```

If panels use other plugins, for example `dialog:default`, add those here, so that they also work in a window
of their own. Never add `remote` to this capability. Web apps get their rights from the plugin.

## Rust

```rust
let dockista = tauri_plugin_dockista::Builder::new()
    .apps(apps)                 // instead of those in the configuration
    .on_message(|message| log(message))
    .build();
```

| | |
| --- | --- |
| `Builder::new()` | Call it first in `main`, before any thread runs. It removes the environment variables `WEBVIEW2_*`, through which another program could open a debugging port into your app |
| `Builder::apps(Vec<App>)` | Web apps from code. `App::new(id, title, url)`, then set `permissions` and `popups` |
| `Builder::on_message(f)` | Sees every message on the bus |
| `open_windows(&app)` | Opens the windows of `tauri.conf.json`. Call it from `setup` |
| `open_workspace(&app)` | Opens an independent workspace |
| `open_app(&app, id)` | Opens a web app in a plain window |
| `build_window(&app, label, builder)` | Opens a window of your own, see below |
| `docked(&app, window)` | The web apps in a workspace window |

The generated documentation is on [docs.rs](https://docs.rs/tauri-plugin-dockista).

### Windows of your own

All windows of an app share one browser environment, so give the builder to the plugin instead of calling
`build` yourself:

```rust
#[tauri::command]
async fn open_settings(app: tauri::AppHandle) -> Result<(), String> {
    let page = tauri::WebviewUrl::App("settings.html".into());
    let builder = tauri::WebviewWindowBuilder::new(&app, "settings", page).title("Settings");
    tauri_plugin_dockista::build_window(&app, "settings", builder)?;
    Ok(())
}
```

**Make every command `async` that opens, moves, shows or closes a window.** Tauri holds a lock on all plugins
while a synchronous command runs, and window events need the same lock. The app would hang. The same goes for
`on_message`: hand such work to a thread.
