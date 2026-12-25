# Security

There are two kinds of pages. **Your own pages** are part of the app and trusted. **Web apps** come from
somewhere else and are untrusted, also those of your own company.

## What a web app can do

- Send and receive messages, from its own window and its own origin.
- Open browser windows, unless you set `"popups": false`.
- Use the camera and similar only if you listed the permission.
- Everything a website can do in a browser.

It cannot call your commands, read files, open or move windows, see the layout, or reach the page of another
app. There is no switch to loosen this.

## How that is enforced

- Each web app is a WebView2 window with a process of its own, separated from other origins as in Edge.
- Tauri's permissions tie the bus to the window **and** the origin of the app. The plugin checks both
  again in Rust.
- A window that leaves its origin, for example to a sign-in page, cannot send and gets no messages until it
  comes back.
- Foreign iframes inside a web app get nothing. Here only Tauri's permission check applies, there is no
  second one.
- The sender of a message comes from the window, never from the page.
- A web app that sends more than 200 messages a second is refused, so that it cannot freeze the app.
- The environment variables with which another program could open a debugging port are removed.
- SmartScreen is on. Tauri alone switches it off.
- Crash reports stay on the computer and are not sent to Microsoft.

[`pnpm selftest`](../CONTRIBUTING.md#tests) checks these from the outside, with web apps that try to break out.

## What is up to you

- **Do not load foreign scripts into your own pages.** They would have all rights of your app. Keep a strict
  content security policy, like the one of the template.
- **Never put `remote` into a capability with `dockista:default`.**
- **Check `from.app` and the content of every message,** and send with `{ to: null }` what web apps
  should not see.
- **One origin per web app.**
- Sign your installer, and keep Tauri and the plugin up to date. WebView2 updates itself.

## Limits you should know

- All web apps share one browser profile. They are separated by origin, as tabs in a browser are, but
  there is no profile per app.
- Which addresses a web app navigates to is not restricted.
- The project is young and has had no external security review.

## Report a vulnerability

Privately, please: see [SECURITY.md](../SECURITY.md).
