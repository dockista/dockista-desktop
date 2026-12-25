# Contributing

Bug reports and pull requests are welcome. For a larger change, please open an issue first, so we can agree on
the direction before you spend time on it.

A good bug report has the version, the version of Windows, how many monitors you use with which scaling, and the
smallest app that shows the problem.

## Setup

You need Windows 10 or 11, [Rust](https://rustup.rs) 1.96 or newer, Node 24 and pnpm 10.

```bash
pnpm install
pnpm apps     # serves the web apps the examples show, keep it running
pnpm orders   # in a second terminal, or: pnpm basic
```

| Path | |
| --- | --- |
| `crates/tauri-plugin-dockista` | The plugin. `dock.rs` moves windows and knows nothing else, `workspaces.rs` ties them to panels, `bus.rs` carries messages |
| `packages/desktop` | `@dockista/desktop`. `web-apps.ts` reports where web apps have to be, `windows.ts` drags tabs between windows, `workspace.ts` puts it together |
| `packages/create` | The template for new apps |
| `examples` | Example apps, the web apps they show, and the tests |
| `docs` | The documentation for users |

[AGENTS.md](AGENTS.md) has the rules that are easy to break without noticing. They hold for people as well.

## Tests

| Command | What it checks |
| --- | --- |
| `cargo test` | The rules for the list of apps, and the example in the documentation |
| `pnpm typecheck` | Types of the packages and of the template |
| `pnpm selftest` | Fifteen checks of the isolation, with web apps that try to break out. Opens windows for about half a minute |
| `pnpm trial:dock` | 200 steps of switching, splitting, moving, undocking and docking. After each one every web app has to lie in its pane and get the keyboard |
| `pnpm trial:windows` | Drags tabs between windows with the real mouse, and opens saved windows again |

The trials need `pnpm apps` in another terminal and the screen for themselves. Do not touch mouse and keyboard
while they run, about a minute each. With a second screen connected, both use it. Do that before a release, best with
another scaling.

## Before you open a pull request

- Run the tests above that your change can affect. Docking and focus always need `pnpm trial:dock`.
- Add a check for a bug you fix or a feature you add.
- If users will notice the change, add a line to `CHANGELOG.md` and update `docs/`.
- By contributing you agree that your work is published under the [Apache-2.0 license](LICENSE).

Report security problems as described in [SECURITY.md](SECURITY.md), not in a public issue.
