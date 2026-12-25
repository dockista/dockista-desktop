import { Channel, invoke } from '@tauri-apps/api/core'

/** A web app from the configuration. */
export interface AppInfo {
  id: string
  title: string
  url: string
}

/** Who sent a message. The core fills this in, a page cannot forge it. */
export interface Sender {
  /** The id of a web app, or null for a page of your own app. */
  app: string | null
  /** The label of the window. */
  window: string
}

export const call = <T>(command: string, args?: Record<string, unknown>) => invoke<T>(`plugin:dockista|${command}`, args)

/** The web apps that can be opened. */
export const apps = () => call<AppInfo[]>('apps')

/** Opens a web app in a window of its own. Resolves to the label of that window. */
export const openApp = (id: string) => call<string>('open_app', { id })

/** Opens another workspace window, with the page `workspacePage` of the configuration.
 * Resolves to its label. */
export const openWorkspace = () => call<string>('open_workspace')

type Handler = (message: any, from: Sender) => void
const handlers = new Set<Handler>()
let listening: Promise<void> | undefined

/** Messages between all windows: your own pages and the web apps, which find the same two
 * functions as `window.dockista`. A window does not hear itself. A message is JSON of up to
 * 8,000 bytes, sender included. */
export const bus = {
  /** `to` is the id of a web app, or null for the pages of your own app. Without it every window
   * gets the message, so say it for anything that is not for all web apps. */
  publish: (message: unknown, { to }: { to?: string | null } = {}) =>
    call<void>('publish', { message, to: to === null ? '' : to }),
  /** Returns a function that ends the subscription. */
  subscribe(handler: Handler): () => void {
    handlers.add(handler)
    listening ??= call<void>('subscribe', {
      channel: new Channel<{ message: unknown; from: Sender }>(({ message, from }) => {
        for (const each of handlers) each(message, from)
      }),
    }).catch((error) => {
      listening = undefined
      console.error('dockista: no messages in this window:', error)
    })
    return () => handlers.delete(handler)
  },
}
