# @dockista/desktop

| File | |
| --- | --- |
| `workspace.ts` | `createWorkspace`: puts the others together, saves the layout |
| `web-apps.ts` | Reports to the plugin where web apps have to be, always the whole state, one report at a time |
| `windows.ts` | Drags tabs between windows. The windows talk over a `BroadcastChannel` |
| `places.ts` | Where popped-out windows are, in physical pixels. Never save `screenX`: its unit differs from screen to screen |
| `core.ts` | The bus and the simple commands |

- Runs in the pages of the app, never in web apps.
- A window that is covered has no animation frames. Wait with `soon`, not with `requestAnimationFrame` alone.
- Popped-out windows run the same code. Whatever saves or opens layouts belongs to the main window only.
- `pnpm build` here, or the examples do not see a change.
