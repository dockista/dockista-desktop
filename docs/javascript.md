# JavaScript reference

Everything `@dockista/desktop` exports. The types say the same and more, in your editor.

## `createWorkspace(element, options)`

Makes an element a workspace and returns it. With `null` instead of an element it is not shown, and you give
`engine` and `renderer` to a framework binding.

| Option | |
| --- | --- |
| `panels` | Your panels: `{ type: factory }`. The type `app` is taken by web apps |
| `layout` | What is shown at first, or a layout you have saved |
| `saveAs` | Saves the layout under this name and opens it again at the next start |
| `onSave(layout)` | Called after every change, to save it elsewhere |
| `collectState(panel)` | Asked for the state of a panel when the layout is saved |
| `renderer` | Options and features for the renderer of [`@dockista/dom`](https://github.com/dockista/dockista/blob/main/packages/dom/README.md) |
| `popout` | Options for popped-out windows, see [`@dockista/popout`](https://github.com/dockista/dockista/blob/main/packages/popout/README.md) |
| `overlays` | CSS selector for elements of yours that lie above web apps |
| `undockLabel` | Adds a button with this label that turns a web app into a plain window |
| `onLooseWindows(windows)` | Called with all web app windows that are in no workspace, now and after every change |

What it returns:

| | |
| --- | --- |
| `engine` | The [layout engine](https://github.com/dockista/dockista/blob/main/packages/core/README.md): read, change, observe |
| `renderer` | The renderer |
| `isChild` | Whether this window was popped out of another one |
| `add(panel)` | Adds a panel and shows it: `{ panelType, title, panelState?, id? }`. Returns its id |
| `addApp(id)` | Adds a web app |
| `open(layout)` | Shows another layout with its windows, and closes the others |
| `serialize()` | The layout as it is now, with everything in other windows |
| `popOut(nodeId)` | Moves a panel or a group into a window of its own |
| `windows()`, `move(panelId, target)` | The other windows, and moving a panel there |
| `undock(panelId)`, `dock(window)` | Turns a web app into a plain window, and back |
| `popout` | What `createPopout` or `initPopoutChild` returned, for everything else |
| `ready` | Resolves when web apps can be shown. You do not have to wait for it |
| `destroy()` | Ends the workspace and closes its web apps |

In a popped-out window `open` and `popOut` do nothing: the main window looks after the layout.

## Web apps and windows

| | |
| --- | --- |
| `appPanel(id, title?)` | A web app as a panel, for a layout |
| `apps()` | The web apps of the configuration: `{ id, title, url }[]` |
| `openApp(id)` | Opens one in a plain window. Resolves to the label of the window |
| `openWorkspace()` | Opens an independent workspace |
| `windowItems(workspace, panel)` | Menu items that move a panel to another window |

## Messages

| | |
| --- | --- |
| `bus.publish(message, { to }?)` | Sends to all windows, to a web app, or with `null` to your own pages |
| `bus.subscribe((message, from) => …)` | Returns a function that ends it |

See [Messages](messages.md).

## With an engine and a renderer of your own

`createWorkspace` is made of these. Use them if you call `createPopout` or `createDomRenderer` yourself.

| | |
| --- | --- |
| `attachWebApps({ engine, renderer, overlays?, onLooseWindows? })` | Web apps in any dockista layout. Call it before the renderer is mounted |
| `dragBetweenWindows(() => popout)` | The feature that drags tabs between windows. Has to be the first in `features` |

```ts
const renderer = { features: [dragBetweenWindows(() => child ?? popout), ...others] }
const child = initPopoutChild({ container: document.body, renderer })
const popout = child ? null : createPopout(engine, { renderer })
attachWebApps({ engine: child?.engine ?? engine, renderer: (child ?? popout).renderer })
```
