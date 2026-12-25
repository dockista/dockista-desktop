# Web apps

A web app is a page from another origin that runs as a panel: a tool of another team, an old application,
a website. It needs no changes and no package.

It is not an iframe. Each web app has a real window of its own, which lies exactly in its pane. So it works
with sites that forbid framing, keeps its own cookies and shortcuts, and is isolated from your app and from
the others by the operating system.

## List and open them

```json
"plugins": {
  "dockista": {
    "apps": [
      { "id": "wiki", "title": "Wiki", "url": "https://wiki.example.com/" },
      { "id": "calls", "title": "Calls", "url": "https://calls.example.com/", "permissions": ["microphone"] }
    ]
  }
}
```

Only listed apps can be opened. If the list comes from your server, hand it over
[in Rust](configuration.md#rust).

```ts
workspace.addApp('wiki')      // as a panel
appPanel('wiki', 'Wiki')      // inside a layout
openApp('wiki')               // in a plain window
await apps()                  // the list, for a menu
```

**Give each web app an origin of its own.** Two apps on `https://tools.example.com` are the same site to
the browser: they share cookies, and one could send messages in the name of the other.

## Permissions

Camera, microphone, location, notifications, reading the clipboard and capturing the screen are refused
unless `permissions` lists them. The user is not asked.

```json
"permissions": ["camera", "microphone", "geolocation", "notifications", "clipboardRead", "displayCapture"]
```

## Signing in

- **Redirects** to a sign-in page and back just work. While the window shows another origin it gets no messages.
- **Sign-in windows** (`window.open`) open as browser windows that show their address. They have no
  connection to your app. Set `"popups": false` for an app that should not open any.
- **Single sign-on** with Microsoft Entra ID: with `"singleSignOn": true` the browser offers the
  Windows account of the user, as Edge does. It is off by default, because all web apps can make use of it.
  This is a switch of WebView2 that we have not tested with a real tenant yet.

Cookies are kept, so users stay signed in after a restart if the web app allows that.

## Undock and dock

A web app can leave its panel and become a plain window, and come back. Its page keeps running.

```ts
const workspace = createWorkspace(element, {
  undockLabel: 'Undock', // a button in the header of web apps
  onLooseWindows: (windows) => showInMenu(windows),
})
workspace.dock(looseWindow)
```

This is different from dragging a tab out: a dragged tab gets a workspace window with tabs, an undocked
web app a plain one.

## Your own dialogs above a web app

A web app is a window above your page. Where something of yours has to lie above it, it is cut out. That
happens by itself for menus, floating groups and side areas of dockista. For elements of your own, give a
CSS selector:

```ts
createWorkspace(element, { overlays: 'dialog[open], .toast' })
```

The cut is a rectangle, so shadows and half-transparent backdrops do not show above a web app. While a
tab is dragged, all web apps are hidden so that the preview can be seen.

## Crashes

If the process of a page crashes, the page is loaded again, up to three times a minute. Your own pages as
well. The other windows keep running.

## In the web app

Inside your app, and only there, a web app finds `window.dockista` with [`publish` and `subscribe`](messages.md).
It can use that to follow along, and works without it in a browser:

```js
window.dockista?.subscribe((message) => {
  if (message.type === 'order.selected') show(message.id)
})
```
