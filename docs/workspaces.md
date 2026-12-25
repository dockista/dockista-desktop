# Workspaces

A workspace is an element of a window in which the user arranges panels: in tabs, split panes, floating
groups, and windows of their own.

```ts
import { appPanel, createWorkspace } from '@dockista/desktop'
import '@dockista/dom/base.css'
import '@dockista/theme/auto.css'

const workspace = createWorkspace(document.getElementById('layout'), {
  panels: { orders, details },
  layout: {
    root: {
      type: 'row',
      sizes: [2, 1],
      children: [
        { type: 'stack', children: [{ type: 'panel', panelType: 'orders', title: 'Orders' }] },
        { type: 'stack', children: [{ type: 'panel', panelType: 'details', title: 'Details' }, appPanel('wiki', 'Wiki')] },
      ],
    },
  },
  saveAs: 'layout',
})
```

The element needs a height. Call `createWorkspace` once per window.

## Panels

A panel factory gets an element and the node of the panel. It may return `dispose`, which is called when
the panel is closed. The full contract is in
[`@dockista/dom`](https://github.com/dockista/dockista/blob/main/packages/dom/README.md).

`panelState` is yours: any JSON that belongs to a panel, such as the id of the order it shows. It is
saved with the layout. For state that changes all the time, give `collectState` instead. It is asked
when the layout is saved:

```ts
createWorkspace(element, { collectState: (panel) => stateOf(panel.id) })
```

## Look and features

Everything in `renderer` goes to the renderer of dockista. Features are off until you add them, so that
your app does not carry what it does not use:

```ts
import { DEFAULT_TAB_MENU, compass, contextMenu, floating, keyboard, tabList } from '@dockista/dom'
import { createWorkspace, windowItems } from '@dockista/desktop'

const workspace = createWorkspace(element, {
  renderer: {
    features: [
      floating(),                      // drag a tab with Shift to let it float
      compass(),                       // fields that show where a tab can go
      keyboard(),                      // move and dock without a mouse
      tabList({ shortcut: 'Mod+K' }),  // search all panels
      contextMenu({ items: (panel) => [...DEFAULT_TAB_MENU, 'separator', ...windowItems(workspace, panel)] }),
    ],
  },
})
```

`windowItems` adds **Move to window …** to the menu of a tab.

Themes are CSS files in [`@dockista/theme`](https://github.com/dockista/dockista/blob/main/packages/theme/README.md). `auto.css` is light or dark as Windows is
set, `dark.css` is always dark. The others need a class on the root as well, for example `light.css` with
`workspace.renderer.getRootElement()?.classList.add('dk-theme-light')`. Change colors with the `--dk-…` variables. Popped-out
windows take all of that over from the main window.

## Several windows

These work in every workspace, without any setup:

- **Drag a tab out of the window.** It gets a window of its own, under the cursor.
- **Drag a tab into another window,** with a preview of where it will go. Also between two independent
  workspaces.
- **The window button** in the header of a group does the same without a mouse, and `workspace.popOut(id)`
  does it from code.

A web app keeps its page on the way and is not loaded again. A panel of your own is created anew in the
other window, from its `panelType` and `panelState`.

A popped-out window loads the same page as the window it came from. So your code runs there as well, with
two consequences:

```ts
const workspace = createWorkspace(element, options)

// 1. It shows only its panels. Leave out what belongs to the main window.
document.getElementById('toolbar').hidden = workspace.isChild

// 2. Your variables exist once per window. Tell the others what has changed.
bus.publish({ type: 'selected', id }, { to: null })
```

When such a window closes, its panels go back to where they were. When the main window closes, all of
them close.

`openWorkspace()` opens an independent workspace, with the page `workspacePage` from the
[configuration](configuration.md). Use it if users work with several main windows.

## Saving

With `saveAs: 'some-name'` the layout is saved after every change, with all windows and their places, and
opened again at the next start. It is stored in the `localStorage` of your app, in the user's profile. Windows return to
the same place, also on a second screen with another scaling. If that screen is gone, they open on another one.

To store it elsewhere, for example on your server or under several names, do it yourself:

```ts
const workspace = createWorkspace(element, {
  layout: await load(),
  onSave: (layout) => store(layout), // after every change
})

workspace.open(otherLayout) // show another one
workspace.serialize()       // the layout right now
```

A saved layout is plain JSON. If it may be damaged or come from an old version of your app, check it with
`tryDeserialize` or repair it with `repairLayout` of `@dockista/core`. `saveAs` ignores a layout that cannot be read.

If you use `openWorkspace`, give every workspace a name of its own, or two windows overwrite each other.

## With React, Vue or Angular

Pass `null` instead of an element, and give engine and renderer to the binding. The panels are components
then. In React:

```tsx
import { DockistaProvider, DockistaView } from '@dockista/react'
import { createWorkspace } from '@dockista/desktop'

const workspace = createWorkspace(null, { layout, saveAs: 'layout' })

createRoot(document.getElementById('root')!).render(
  <DockistaProvider engine={workspace.engine} renderer={workspace.renderer} panels={{ orders: Orders, details: Details }}>
    {!workspace.isChild && <DockistaView />}
  </DockistaProvider>,
)
```

Create the workspace outside of components: it belongs to the window, not to a part of the page. The
[trading desk](https://github.com/dockista/dockista-desktop-demo) is built this way. The
[Vue](https://github.com/dockista/dockista/tree/main/packages/vue) and
[Angular](https://github.com/dockista/dockista/tree/main/packages/angular) bindings take engine and renderer the
same way.

## Undo, search, own commands

`workspace.engine` is the layout engine of dockista. Everything it can do works here too, for example undo:

```ts
import { createHistory } from '@dockista/core'

const history = createHistory(workspace.engine, { userOnly: true })
undoButton.onclick = () => history.undo()
```
