<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/logo-wordmark-dark.svg">
    <img src="docs/assets/logo-wordmark-light.svg" alt="dockista" width="288">
  </picture>
  desktop
</h1>

A framework for desktop apps in which users arrange their own workspace: panels in tabs, split panes and several
windows, with your existing web apps next to them. For order desks, control rooms, back offices, labs, trading:
wherever people need a lot of information side by side.

**[Quick start](#quick-start)** · **[Documentation](docs/README.md)** · **[Demo](https://github.com/dockista/dockista-desktop-demo)** · **[Changelog](CHANGELOG.md)**

![A trading desk built with dockista desktop: watchlist, candle chart, order book, ticket, positions, and web apps for research, risk and chat](docs/assets/trading-desk.webp)

- **Workspaces:** tabs, split panes, floating groups and side areas that the user arranges
- **Several windows:** drag a tab out of the window or into another one
- **Web apps as panels:** an existing web app runs isolated in its pane, without an iframe. It moves between
  windows without being loaded again
- **Messages** between panels, windows and web apps, with a sender that cannot be forged
- **Saved as the user left it,** with all windows and their places
- **Secure by default:** web apps get no access to the computer and only the permissions you list
- **Your design:** write panels in plain TypeScript, React, Vue or Angular

It is a plugin for [Tauri](https://tauri.app) and an npm package, not a finished program. Layouts are drawn by
[dockista](https://github.com/dockista/dockista). Installers, updates, menus and your own Rust commands stay plain Tauri.

**Status:** 0.1, Windows 10 and 11. Interfaces can still change before 1.0, the [changelog](CHANGELOG.md) says how.

## Quick start

You need Node 22 or newer and [Rust](https://rustup.rs) 1.96 or newer.

```bash
npm create @dockista/desktop my-app
cd my-app
npm install
npm start
```

The heart of it is one call:

```ts
import { appPanel, createWorkspace } from '@dockista/desktop'

const workspace = createWorkspace(document.getElementById('layout'), {
  panels: { orders: (element) => { element.textContent = 'Your panel' } },
  layout: {
    root: {
      type: 'row',
      children: [
        { type: 'stack', children: [{ type: 'panel', panelType: 'orders', title: 'Orders' }] },
        { type: 'stack', children: [appPanel('wiki', 'Wiki')] }, // a web app, listed in tauri.conf.json
      ],
    },
  },
  saveAs: 'layout',
})
```

[Getting started](docs/getting-started.md) explains the parts, and how to add it to a Tauri app you have.

## Packages

| Package | |
| --- | --- |
| [`tauri-plugin-dockista`](crates/tauri-plugin-dockista) | The Tauri plugin, in Rust |
| [`@dockista/desktop`](packages/desktop) | Workspaces, web apps and messages for the pages of your app |
| [`@dockista/create-desktop`](packages/create) | The template behind `npm create @dockista/desktop` |

## Examples

| | |
| --- | --- |
| [Trading desk](https://github.com/dockista/dockista-desktop-demo) | The app in the picture: React, thirteen panels, live prices, four web apps. A repository of its own |
| [`examples/orders`](examples/orders) | A small order desk without a framework: two panels, a web app, messages between them |
| [`examples/basic`](examples/basic) | A launcher that opens web apps in windows and docks them. The tests use it |

How to run the last two is in [CONTRIBUTING.md](CONTRIBUTING.md).

## When to use something else

- One window with fixed areas: plain Tauri is enough.
- Everything runs in the browser: use [dockista](https://github.com/dockista/dockista) alone.
- You need macOS or Linux today: docking web apps works on Windows only so far.

## License

[Apache-2.0](LICENSE), © Andreas Köhn
