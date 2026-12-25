# Changelog

The crate and the npm packages share one version. Before 1.0, a minor version (0.x) can contain breaking
changes; they are listed here. Patch versions only contain fixes.

## 0.1.0

First public release, for Windows 10 and 11.

- Workspaces with tabs, split panes, floating groups and side areas, drawn by dockista 0.1
- Web apps as panels, isolated in windows of their own, which can be undocked and docked without a reload
- Panels in several windows: drag tabs out, into another window and back
- Layouts saved with all windows and their places, across screens with different scaling
- Messages between all windows, addressed or to all, with a sender that cannot be forged
- Permissions per web app, sign-in windows, single sign-on as an option, SmartScreen
- Pages that crash are loaded again
- `npm create @dockista/desktop` starts a new app
