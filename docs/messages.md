# Messages

All windows of the app share a bus: your own pages and the web apps.

```ts
import { bus } from '@dockista/desktop'

bus.publish({ type: 'order.selected', id: 1041 })

const stop = bus.subscribe((message, from) => {
  console.log(from.app, message)
})
```

In a web app the same two functions are `window.dockista.publish` and `window.dockista.subscribe`.

## Who gets it

| Call | Reaches |
| --- | --- |
| `publish(message)` | every other window, also all web apps |
| `publish(message, { to: 'wiki' })` | the web app with this id, in all its windows |
| `publish(message, { to: null })` | only the pages of your own app |

**Use `{ to: null }` for everything web apps have no business with.** The window that sends does not
hear itself.

## Who sent it

`from` is filled in by the core of the app, not by the page, so it cannot be forged:

- `from.app` is the id of a web app, or `null` for a page of your own app.
- `from.window` is the label of the window.

Web apps are untrusted. Decide for every message who may send it:

```ts
bus.subscribe((message, from) => {
  if (message.type === 'symbol' && ['chat', 'calendar'].includes(from.app)) select(message.symbol)
  if (message.type === 'proposal' && from.app === 'research') fillTicket(message)
})
```

And check the content, as with any input from outside.

## Limits

- A message is JSON of up to 8,000 bytes, with its sender. For more, send an id and let the receiver
  fetch the data.
- A web app may send 200 messages per second and window. What is above that is refused, and `publish` rejects.
- Messages are not stored. A window that opens later has to ask: publish a question and answer it in
  the window that knows.
- There is no reply function. Put an id into the question and into the answer if you need one.

For prices or sensor data that change many times a second, let each page connect to your server. The bus is
for what the user does.

## Watch them in Rust

```rust
tauri_plugin_dockista::Builder::new()
    .on_message(|message| audit(message))
```

This sees every message with its sender, for a log or an audit trail.
