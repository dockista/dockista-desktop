import type { LayoutEngine } from '@dockista/core'
import { call } from './core.js'
import { stacksOf } from './windows.js'

/** Where a window is, in physical pixels. The numbers a page knows, such as `screenX`, mean something
 * else on every screen when their scaling differs. */
export interface Place {
  x: number
  y: number
  width: number
  height: number
}

interface Report {
  nodes: string[]
  place: Place
}

const channelOf = (family: string) => new BroadcastChannel(`dockista-places-${family}`)

/** In a popped-out window: tells the main window where it is and what is in it, after every change. */
export function reportPlace(family: string, engine: LayoutEngine): () => void {
  const channel = channelOf(family)
  const key = new URLSearchParams(location.search).get('dk-node')!
  let known = ''
  async function look() {
    const nodes = [key, ...stacksOf(engine).flatMap((stack) => [stack.id, ...stack.children.map((panel) => panel.id)])]
    const now = JSON.stringify([screenX, screenY, innerWidth, innerHeight, devicePixelRatio, nodes])
    if (now === known) return
    known = now
    const place = await call<Place>('workspace_place')
    channel.postMessage({ nodes, place } satisfies Report)
  }
  // No event tells that a window has moved.
  const timer = setInterval(() => look().catch(() => (known = '')), 1000)
  return () => {
    clearInterval(timer)
    channel.close()
  }
}

/** In the main window: remembers the place of every window, also after it was closed. `names` gives the
 * nodes the open windows are named after. */
export function collectPlaces(family: string, names: () => string[], onChange: () => void) {
  const places = new Map<string, Place>()
  const channel = channelOf(family)
  channel.onmessage = ({ data }: MessageEvent<Report>) => {
    const name = names().find((node) => data.nodes.includes(node))
    if (!name) return
    places.set(name, data.place)
    onChange()
  }
  return {
    get: (node: string) => places.get(node),
    set: (node: string, place: Place) => void places.set(node, place),
    destroy: () => channel.close(),
  }
}
