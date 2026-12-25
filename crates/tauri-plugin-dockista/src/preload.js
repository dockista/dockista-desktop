// The plugin runs this in every hosted app before the app's own scripts. It gives the app
// a small message bus as window.dockista. Whether a call is allowed is decided in the
// core, by window and origin, not here.
;(() => {
  // Frames inside the page get no bus of their own. On Windows this script also runs in
  // them, and a frame that subscribed would take the place of the page around it.
  if (window.top !== window) return

  const { invoke, transformCallback } = window.__TAURI_INTERNALS__
  const call = (command, args) => invoke('plugin:dockista|' + command, args)
  const handlers = new Set()
  // What Channel of @tauri-apps/api does, without the ordering of large messages: the core
  // sends none.
  const channel = transformCallback((data) => {
    if ('message' in data) handlers.forEach((handler) => handler(data.message.message, data.message.from))
  })
  const ready = call('subscribe', { channel: '__CHANNEL__:' + channel })
  ready.catch(() => {}) // publish() reports the failure to the caller

  window.dockista = Object.freeze({
    // `to` is the id of a web app, or null for the app itself. Without it everybody gets the message.
    publish: (message, { to } = {}) => ready.then(() => call('publish', { message, to: to === null ? '' : to })),
    subscribe: (handler) => {
      handlers.add(handler)
      return () => handlers.delete(handler)
    },
  })
})()
