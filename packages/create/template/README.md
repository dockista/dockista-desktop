# {{title}}

A desktop app built with [dockista desktop](https://github.com/dockista/dockista-desktop) and
[Tauri](https://tauri.app).

```bash
npm install
npm start       # the app, with changes shown at once
npm run build   # an installer, in src-tauri/target/release/bundle
```

You need Windows 10 or 11, Node 22 or newer and [Rust](https://rustup.rs) 1.96 or newer.

| | |
| --- | --- |
| `src/main.ts` | The workspace: panels, first layout, features |
| `src/panels.ts` | Your own panels |
| `src-tauri/tauri.conf.json` | Name, window, and the web apps |
| `src-tauri/src/main.rs` | The Rust side: plugins and your own commands |

Before you give the app to others, change `identifier` in `tauri.conf.json`. It names the folder of the
user data, so it has to stay the same afterwards.
