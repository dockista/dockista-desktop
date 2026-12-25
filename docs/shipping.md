# Shipping

dockista desktop is a part of a normal Tauri app, so everything Tauri offers works. This page lists what most
apps need, and what to look out for.

## Build

```bash
npm run build
```

The installer is in `src-tauri/target/release/bundle`. A small app is a program of about 11 MB, because it uses
the WebView2 that Windows brings along. Every Windows 11 has it, and nearly every Windows 10. The installer
fetches it if it is missing. For computers without internet, put it into the installer:

```json
"bundle": { "windows": { "webviewInstallMode": { "type": "offlineInstaller" } } }
```

Before the first release, set `identifier` in `tauri.conf.json`. It names the folder of the user data. If it
changes later, all users lose their layouts and sign-ins.

## What users expect

| | Tauri plugin | Note |
| --- | --- | --- |
| Start only once | [single-instance](https://tauri.app/plugin/single-instance/) | Recommended. Register it first. Two instances would overwrite each other's layout |
| Updates | [updater](https://tauri.app/plugin/updater/) | Needs a signing key and a place for the files |
| Remember the main window | [window-state](https://tauri.app/plugin/window-state/) | Only for your main window, see below |
| Tray icon | [part of Tauri](https://tauri.app/learn/system-tray/) | |
| Start with Windows | [autostart](https://tauri.app/plugin/autostart/) | |
| Shortcuts that work everywhere | [global-shortcut](https://tauri.app/plugin/global-shortcut/) | |
| Log files | [log](https://tauri.app/plugin/logging/) | |
| Links that open your app | [deep-link](https://tauri.app/plugin/deep-linking/) | |

Popped-out windows are remembered in the layout. So limit window-state to your main window:

```rust
let window_state = tauri_plugin_window_state::Builder::new().with_filter(|label| label == "main").build();
```

## In a company

- **Roll-out:** the MSI installs silently with `msiexec /i app.msi /quiet`, also through Intune or a similar tool.
- **Different web apps per department:** load the list from your server and pass it to `Builder::apps`.
- **Policies:** WebView2 follows its own
  [group policies](https://learn.microsoft.com/en-us/deployedge/microsoft-edge-webview-policies). Proxy and
  certificates come from Windows.
- **Audit trail:** `on_message` sees every message between the windows.
- **User data** is in `%LOCALAPPDATA%\<identifier>`.

## Limits

- **Windows only.** Tauri runs on macOS and Linux, but docking web apps as windows is written for Windows.
- Tested on two screens with 150 % and 100 %, one left of the other. Other arrangements should work the same way, but
  nobody has tried them.
- If the browser process that all windows share ends, for example in the task manager, the app has to be started
  again. Single pages that crash come back by themselves.
- 30 windows need about as much memory as with Electron. The gain is in the size of the program.
