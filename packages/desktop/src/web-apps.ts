import type { LayoutEngine, PanelNodeConfig } from '@dockista/core'
import type { DomRenderer } from '@dockista/dom'
import { Channel } from '@tauri-apps/api/core'
import { apps, call } from './core.js'
import { DRAG_OVER } from './windows.js'

/** The panel type of web apps. */
export const APP = 'app'

interface AppState {
  app: string
  /** An open window to put into the panel, instead of a new one. */
  window?: string
}

/** A web app window that is not in any workspace. */
export interface LooseWindow {
  window: string
  app: string
  title: string
}

export interface WebAppsOptions {
  engine: LayoutEngine
  /** Any renderer of dockista: from `createDomRenderer`, from `createPopout` or
   * `initPopoutChild`, or the one you give to the React, Vue or Angular binding. */
  renderer: DomRenderer
  /** Called with all loose windows, now and after every change. Offer them for `dock`. */
  onLooseWindows?: (windows: LooseWindow[]) => void
  /** CSS selector for elements of your page that may lie above web apps, such as a dialog. A web
   * app is a real window above the page, so it is cut out where such an element is. Menus and
   * floating panels of dockista are known already. */
  overlays?: string
}

export interface WebApps {
  /** Resolves when web apps can be shown. The layout may be mounted before. */
  ready: Promise<void>
  /** Adds a panel and shows it. The second goes next to the first, all others become a tab
   * where the focus is. Without an `id` it gets one. Returns the id. */
  add(panel: Omit<PanelNodeConfig, 'type'>): string
  /** Adds a web app. */
  addApp(id: string): Promise<string>
  /** Turns a web app into a window of its own. Its page keeps running. False while the app is
   * still opening. */
  undock(panelId: string): Promise<boolean>
  /** Puts a loose window into this window. Its page keeps running. */
  dock(window: LooseWindow): string
  /** @internal Where the web apps have to be, in physical pixels of the window. */
  measure(): Slot[]
  /** Closes the web apps of this window. */
  destroy(): void
}

interface Rect {
  x: number
  y: number
  width: number
  height: number
}

interface Slot extends Rect {
  panel: string
  app: string
  window: string | null
  visible: boolean
  radius: number
  holes: Rect[]
}

type CoreEvent =
  | { type: 'loose'; windows: LooseWindow[] }
  | { type: 'focused'; panel: string }
  | { type: 'gone'; panel: string }
  | { type: 'report' }

/** A web app as a panel, for a layout. */
export function appPanel(id: string, title = id): PanelNodeConfig {
  return { type: 'panel', panelType: APP, title, panelState: { app: id } satisfies AppState }
}

/** Calls back in the next frame, or after a moment: a window that is covered has no frames. */
function soon(callback: () => void) {
  const done = () => {
    cancelAnimationFrame(frame)
    clearTimeout(timer)
    callback()
  }
  const frame = requestAnimationFrame(done)
  const timer = setTimeout(done, 100)
}

const bodyIs = (name: string) => document.body.classList.contains(name)
const OVERLAYS = '.dk-menu, .dk-float, .dk-edge--peek, .dk-drop-indicator--visible'

/** Shows web apps in panels of the type `app`. Call it once per window, before the renderer is
 * mounted. `createWorkspace` does it for you. */
export function attachWebApps(options: WebAppsOptions): WebApps {
  const { engine, renderer } = options
  const overlaySelector = options.overlays ? `${OVERLAYS}, ${options.overlays}` : OVERLAYS
  const open = new Map<string, { element: HTMLElement; state: AppState }>()

  // --- Report where the web apps have to be. The core lays their windows there. ---

  /** What lies above an element, in physical pixels of the element. */
  function holesIn(element: HTMLElement, box: DOMRect, overlays: { element: Element; box: DOMRect }[], dpr: number): Rect[] {
    const holes: Rect[] = []
    for (const overlay of overlays) {
      const left = Math.max(box.left, overlay.box.left)
      const top = Math.max(box.top, overlay.box.top)
      const right = Math.min(box.right, overlay.box.right)
      const bottom = Math.min(box.bottom, overlay.box.bottom)
      if (right <= left || bottom <= top || overlay.element.contains(element)) continue
      // Of two floating windows, the page knows which one is in front.
      const front = document.elementFromPoint((left + right) / 2, (top + bottom) / 2)
      if (front && element.contains(front)) continue
      const x = Math.floor((left - box.left) * dpr)
      const y = Math.floor((top - box.top) * dpr)
      holes.push({ x, y, width: Math.ceil((right - box.left) * dpr) - x, height: Math.ceil((bottom - box.top) * dpr) - y })
    }
    return holes
  }

  /** The rounding of the card around a panel, if the panel reaches down to its edge. */
  function radiusOf(element: HTMLElement, box: DOMRect): number {
    const card = element.closest<HTMLElement>('.dk-float__body') ?? element.closest<HTMLElement>('.dk-stack')
    if (!card || card.getBoundingClientRect().bottom - box.bottom > 2) return 0
    return parseFloat(getComputedStyle(card).borderBottomLeftRadius) || 0
  }

  let overlayCount = 0
  function measure(): Slot[] {
    const dpr = window.devicePixelRatio
    // While a tab is dragged, the markers for the drop are everywhere.
    const dragging = bodyIs('dk-dragging-tab') || bodyIs(DRAG_OVER)
    const overlays = [...document.querySelectorAll(overlaySelector)]
      .filter((element) => element.checkVisibility())
      .map((element) => ({ element, box: element.getBoundingClientRect() }))
    overlayCount = overlays.length
    return [...open].map(([panel, { element, state }]) => {
      const box = element.getBoundingClientRect()
      const [x, y] = [Math.round(box.left * dpr), Math.round(box.top * dpr)]
      const visible = !dragging && box.width > 0 && element.checkVisibility({ visibilityProperty: true })
      return {
        panel,
        app: state.app,
        window: state.window ?? null,
        x,
        y,
        width: Math.round(box.right * dpr) - x,
        height: Math.round(box.bottom * dpr) - y,
        visible,
        radius: visible ? Math.round(radiusOf(element, box) * dpr) : 0,
        holes: visible ? holesIn(element, box, overlays, dpr) : [],
      }
    })
  }

  let last = '[]'
  let sent: Promise<unknown> = Promise.resolve()
  let sending = false
  let scheduled = false
  let attached = false
  // One report at a time, always the newest state.
  async function flush() {
    scheduled = false
    if (sending || !attached) return
    watchOverlays()
    const slots = open.size > 0 ? measure() : []
    const text = JSON.stringify(slots)
    if (text !== last) {
      last = text
      sending = true
      sent = call('workspace_sync', { slots }).catch((error) => console.error('dockista:', error))
      await sent
      sending = false
      report()
    } else if (open.size > 0 && (overlayCount > 0 || bodyIs('dk-dragging-splitter'))) {
      report() // these move without telling
    }
  }
  function report() {
    if (scheduled) return
    scheduled = true
    soon(flush)
  }
  async function settled() {
    while (scheduled || sending) await new Promise<void>(soon)
  }

  const resized = new ResizeObserver(report)
  const changed = new MutationObserver(report)
  changed.observe(document.body, { attributeFilter: ['class'], childList: true })
  // Menus and floating windows are children of the root, areas at the rim change their class.
  // Not the whole tree: panels may change all the time.
  function watchOverlays() {
    const root = renderer.getRootElement()
    if (!root) return
    changed.observe(root, { childList: true })
    for (const child of root.children) changed.observe(child, { attributeFilter: ['class', 'hidden', 'style'], childList: true })
  }

  // --- Panels ---

  renderer.registerPanel(APP, (element, node) => {
    // Seen while the app loads and while a tab is dragged.
    const text = document.createElement('div')
    text.textContent = node.title
    Object.assign(text.style, { display: 'grid', placeItems: 'center', height: '100%', opacity: '0.6' })
    element.append(text)
    open.set(node.id, { element, state: node.panelState as AppState })
    resized.observe(element)
    report()
    return {
      dispose() {
        resized.unobserve(element)
        open.delete(node.id)
        report()
      },
    }
  })

  function add(panel: Omit<PanelNodeConfig, 'type'>): string {
    const id = panel.id ?? crypto.randomUUID()
    const { root, focusedNodeId } = engine.getState()
    engine.dispatch({
      type: 'insertNode',
      origin: 'user',
      node: { type: 'stack', children: [{ ...panel, type: 'panel', id }] },
      targetId: focusedNodeId ?? root?.id ?? '',
      position: !root || root.type === 'stack' ? 'right' : 'tab',
    })
    engine.dispatch({ type: 'focusPanel', nodeId: id, origin: 'user' })
    return id
  }

  async function undock(panel: string): Promise<boolean> {
    const entry = open.get(panel)
    if (!entry) return false
    // Out of the report first: a panel that is reported gets a window, one that is not loses it.
    open.delete(panel)
    await sent
    const done = await call<boolean>('workspace_undock', { panel })
    if (done) engine.dispatch({ type: 'detachNode', nodeId: panel, origin: 'user' })
    else open.set(panel, entry)
    report()
    return done
  }

  // --- Focus ---

  // A click on a tab means the app behind it. The arrow keys keep the focus on the tabs.
  async function onClick(event: MouseEvent) {
    const panel = (event.target as Element).closest<HTMLElement>('[data-tab-panel]')?.dataset.tabPanel
    if (!panel || !open.has(panel) || event.detail === 0) return
    engine.flush() // draws the new tab now
    report()
    await settled() // the core gives the keyboard only to an app it knows to be visible
    call('workspace_focus', { panel }).catch(() => {}) // a tab closed by this very click
  }

  document.addEventListener('click', onClick)
  window.addEventListener('resize', report)
  const unsubscribe = engine.subscribe(report)

  const ready = call<void>('workspace_attach', {
    events: new Channel<CoreEvent>((event) => {
      if (event.type === 'loose') options.onLooseWindows?.(event.windows)
      else if (event.type === 'focused') engine.dispatch({ type: 'focusPanel', nodeId: event.panel, origin: 'user' })
      else if (event.type === 'gone') engine.dispatch({ type: 'detachNode', nodeId: event.panel })
      else {
        last = ''
        report()
      }
    }),
  }).then(() => {
    attached = true
    report()
  })
  ready.catch((error) => console.error('dockista: no web apps in this window:', error))

  return {
    ready,
    add,
    async addApp(id) {
      const app = (await apps()).find((each) => each.id === id)
      if (!app) throw new Error(`dockista: unknown app ${id}`)
      const { type, ...panel } = appPanel(id, app.title)
      return add(panel)
    },
    undock,
    dock: ({ window, app, title }) => add({ panelType: APP, title, panelState: { app, window } satisfies AppState }),
    measure,
    destroy() {
      unsubscribe()
      resized.disconnect()
      changed.disconnect()
      window.removeEventListener('resize', report)
      document.removeEventListener('click', onClick)
      open.clear()
      report()
    },
  }
}
