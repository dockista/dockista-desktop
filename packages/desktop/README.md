# @dockista/desktop

Desktop apps in which users arrange panels and existing web apps in tabs, split panes and several windows. For
the pages of a [Tauri](https://tauri.app) app with the plugin
[`tauri-plugin-dockista`](https://crates.io/crates/tauri-plugin-dockista). Windows only so far.

To start a new app with everything in place:

```bash
npm create @dockista/desktop my-app
```

In an app you have:

```bash
npm install @dockista/desktop @dockista/core @dockista/dom @dockista/theme
```

```ts
import { appPanel, createWorkspace } from '@dockista/desktop'
import '@dockista/dom/base.css'
import '@dockista/theme/auto.css'

createWorkspace(document.getElementById('layout'), {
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

[Getting started](https://github.com/dockista/dockista-desktop/blob/main/docs/getting-started.md) ·
[Workspaces](https://github.com/dockista/dockista-desktop/blob/main/docs/workspaces.md) ·
[Reference](https://github.com/dockista/dockista-desktop/blob/main/docs/javascript.md)

## License

[Apache-2.0](https://github.com/dockista/dockista-desktop/blob/main/LICENSE), © Andreas Köhn
