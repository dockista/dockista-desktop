# {{title}}

Desktop app: Tauri 2 (Rust, `src-tauri/`) with a TypeScript page (`src/`) that draws a layout of dockable
panels with `@dockista/desktop`.

## Commands

- `npm start` runs the app. `npm run web:build` checks the types and builds the page.
- `cargo check` in `src-tauri/` checks the Rust side.

## Rules

- `createWorkspace` runs once in every window. A popped-out panel loads the same page, `workspace.isChild` is true there.
- Web apps are listed in `src-tauri/tauri.conf.json` under `plugins.dockista.apps` and are untrusted: check
  `from.app` of every message, and send messages that are not for them with `{ to: null }`.
- Never add `dockista:default` to a capability with `remote` in it.
- Every window in `tauri.conf.json` needs `"create": false`. `open_windows` opens it.
- A Tauri command that opens, moves or closes a window has to be `async`.

The documentation: https://github.com/dockista/dockista-desktop/tree/main/docs
