# Getting started

You need Windows 10 or 11, Node 22 or newer, and [Rust](https://rustup.rs) 1.96 or newer with the
[Visual Studio build tools](https://tauri.app/start/prerequisites/#windows).

## A new app

```bash
npm create @dockista/desktop my-app
cd my-app
npm install
npm start
```

The first start compiles Tauri and takes some minutes. Later ones take seconds, and changes to the page
show up at once.

You see two panels of the app and a website next to them. Try this:

- Drag a tab to the side of another panel, or onto its tabs.
- Drag a tab out of the window. It gets a window of its own.
- Drag it back.
- Close the app and start it again. Everything is where it was, also the windows.

## What is where

| File | |
| --- | --- |
| `src/main.ts` | The workspace: which panels there are and how they lie at the first start |
| `src/panels.ts` | Your own panels |
| `src-tauri/tauri.conf.json` | Name of the app, its first window, the list of web apps |
| `src-tauri/src/main.rs` | The Rust side: plugins and your own commands |
| `src-tauri/capabilities/` | What the pages of your app may call |

## Your first panel

A panel is a function that fills an element:

```ts
import type { PanelFactory } from '@dockista/dom'

export const clock: PanelFactory = (element) => {
  const timer = setInterval(() => (element.textContent = new Date().toLocaleTimeString()), 1000)
  return { dispose: () => clearInterval(timer) }
}
```

Register it under a name, and add it to the layout with that name:

```ts
const workspace = createWorkspace(element, {
  panels: { tasks, details, clock },
  layout,
  saveAs: 'layout',
})
workspace.add({ panelType: 'clock', title: 'Clock' })
```

The layout in `main.ts` is only for the first start. After that the saved one is used. While you develop,
**Reset layout** in the bar brings the first one back.

## Your first web app

Add it to `tauri.conf.json`:

```json
"plugins": {
  "dockista": {
    "apps": [{ "id": "wiki", "title": "Wiki", "url": "https://wiki.example.com/" }]
  }
}
```

and open it with `workspace.addApp('wiki')`, or put `appPanel('wiki', 'Wiki')` into the layout.

## Add it to an app you have

An existing Tauri 2 app needs four things.

1. The packages:

   ```bash
   npm install @dockista/desktop @dockista/core @dockista/dom @dockista/theme
   cargo add tauri-plugin-dockista --manifest-path src-tauri/Cargo.toml
   ```

2. The plugin, in `main.rs`:

   ```rust
   tauri::Builder::default()
       .plugin(tauri_plugin_dockista::Builder::new().build())
       .setup(|app| Ok(tauri_plugin_dockista::open_windows(app.handle())?))
   ```

3. `"create": false` for every window in `tauri.conf.json`, because `open_windows` opens them now. If you open
   windows in Rust yourself, pass their builder to `build_window`,
   [see there](configuration.md#windows-of-your-own).

4. The right to use the plugin, for your own windows and those they open, in `src-tauri/capabilities/`:

   ```json
   { "identifier": "own-windows", "windows": ["main", "dockista-workspace-*"], "permissions": ["dockista:default"] }
   ```

## Next

- [Workspaces](workspaces.md) explains panels, windows and saving.
- The [trading desk](https://github.com/dockista/dockista-desktop-demo) is a complete app in React with thirteen
  panels and four web apps.
