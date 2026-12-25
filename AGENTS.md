# dockista desktop

A framework for desktop apps with dockable panels, on top of Tauri 2 and dockista. For any industry: nothing
in here may be specific to one. Windows only so far. Read [CONTRIBUTING.md](CONTRIBUTING.md) for setup, structure
and tests.

## Commands

```bash
pnpm install && pnpm build:packages   # after a change in packages/desktop, the examples use the built files
cargo check --workspace --all-targets
cargo test
pnpm typecheck
pnpm selftest                         # opens windows, 30 seconds
pnpm trial:dock                       # needs `pnpm apps` and the screen
pnpm trial:windows                    # same, and moves the real mouse
```

A running example locks its `.exe`. Close it before you build.

## Rules

- **A command that moves, shows, focuses or closes a window is `async` and goes through `on_window_thread`.** Tauri
  holds a lock on all plugins while it calls a command, and takes the same lock for every window event. The
  app hangs otherwise, and not every time. For the same reason nothing in the plugin's `on_event` may
  change a window.
- **Do not hold the lock of `Workspaces` while a window changes.** Windows calls back on the same thread.
- **Web apps are untrusted.** A command for them checks `Core::identify`, one for own pages `own_page`. Tauri's
  permission is not enough on its own. A new command also goes into `build.rs` and `permissions/sets.toml`,
  and into the set `bus` only if every website may call it.
- **A message stays below 8,192 bytes.** Tauri delivers larger ones through a request that every iframe could make.
- **A web app is never loaded again** because of docking, undocking or moving between windows. The trials check that.
- `windows` and `webview2-com` have the versions Tauri uses. Update them together.

## Style

- Little code. Prefer what Tauri, WebView2 or dockista already do, and no new dependency without need.
- Comments say why, in simple English. Documentation too: short sentences, no marketing.
- `docs/` is for users of the framework. Research, plans and notes on how it is made do not belong in this
  repository.
- A change that users notice updates `docs/` and `CHANGELOG.md` in the same commit.
