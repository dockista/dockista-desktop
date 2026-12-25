import { createLayoutEngine, observeLayout, serialize, tryDeserialize } from '@dockista/core'
import type { LayoutConfig, LayoutEngine, SerializeOptions } from '@dockista/core'
import { headerSlots } from '@dockista/dom'
import type { DomRenderer, DomRendererOptions, PanelFactory } from '@dockista/dom'
import { createPopout, initPopoutChild } from '@dockista/popout'
import type { Popout, PopoutChild, PopoutOptions, PopoutWindow, WindowTarget } from '@dockista/popout'
import { collectPlaces, reportPlace } from './places.js'
import type { Place } from './places.js'
import { APP, attachWebApps } from './web-apps.js'
import type { WebApps, WebAppsOptions } from './web-apps.js'
import { dragBetweenWindows } from './windows.js'

/** A layout with what is in windows of its own, and where those are. */
export interface SavedLayout extends LayoutConfig {
  popouts?: (PopoutWindow & { place?: Place })[]
}

export interface WorkspaceOptions extends Pick<WebAppsOptions, 'onLooseWindows' | 'overlays'> {
  /** Your own panels, by panel type. The type `app` is taken. With a framework binding, give them
   * to the binding instead. */
  panels?: Record<string, PanelFactory>
  /** What is shown at first, or the layout you have saved. Web apps go in with `appPanel`. */
  layout?: SavedLayout
  /** Saves the layout with its windows in localStorage under this name and opens it again at the
   * next start. `layout` is for the first start then. One name per workspace. */
  saveAs?: string
  /** Called with the layout and its windows after every change, to save it somewhere else. */
  onSave?: (layout: SavedLayout) => void
  /** Asked for the state of a panel when the layout is saved, see @dockista/core. */
  collectState?: SerializeOptions['collectState']
  /** Options and features of dockista for tabs, splitters and labels. */
  renderer?: Omit<DomRendererOptions, 'onPopout'>
  /** Options for the windows panels are popped out to, see @dockista/popout. */
  popout?: Omit<PopoutOptions, 'renderer' | 'collectState' | 'onChange' | 'openWindow'>
  /** Label of a button that turns a web app into a plain window of its own, without tabs. Without a
   * label there is no button. */
  undockLabel?: string
}

export interface Workspace extends WebApps {
  /** The layout: read it, change it, listen to it. See @dockista/core. */
  readonly engine: LayoutEngine
  readonly renderer: DomRenderer
  /** This window was popped out of another one and shows only its panels. Leave out your toolbar. */
  readonly isChild: boolean
  /** Shows another layout with its windows. Those it does not have are closed. Not in a popped-out
   * window. */
  open(layout: SavedLayout): void
  /** The layout as it is now, with everything that is in other windows. */
  serialize(): SavedLayout
  /** Moves a panel, stack or other node into a window of its own. Only in the main window, a
   * popped-out one has nothing to do with it. */
  popOut(nodeId: string): void
  /** The other windows a panel can move to, and moving it there. For the menu of a tab:
   * `windowItems(workspace, panel)`. */
  windows(): WindowTarget[]
  move(panelId: string, target: string | null): void
  /** For what is not here: what `createPopout` or `initPopoutChild` returned. */
  readonly popout: Popout | PopoutChild
}

/** Makes an element of this window a workspace: your panels and web apps in tabs and split panes,
 * which can move to windows of their own and between them. The element needs a height.
 *
 * With a framework binding pass null, and give `engine` and `renderer` to the binding.
 *
 * Popped-out windows load the same page, so call this in every window, once. */
export function createWorkspace(container: HTMLElement | null, options: WorkspaceOptions = {}): Workspace {
  const { panels = {}, saveAs, onSave, collectState } = options
  if (APP in panels) throw new Error('dockista: the panel type "app" is taken by web apps')

  // Before popout, which listens to the same event and docks everything back when the window
  // closes. What is saved from then on would no longer have the windows.
  let leaving = false
  window.addEventListener('pagehide', () => (leaving = true))

  let child: PopoutChild | null = null
  let main: Popout | null = null
  let webApps: WebApps | undefined
  const renderer = {
    ...options.renderer,
    features: [
      dragBetweenWindows(() => child ?? main),
      ...(options.renderer?.features ?? []),
      ...(options.undockLabel ? [undockButton(options.undockLabel, (panel) => void webApps?.undock(panel))] : []),
    ],
  }

  // --- Saving ---

  let places: ReturnType<typeof collectPlaces> | undefined
  function withPlaces(): SavedLayout {
    const { popouts, ...layout } = main!.serialize()
    return popouts ? { ...layout, popouts: popouts.map((window) => ({ ...window, place: places?.get(window.nodeId) })) } : layout
  }

  let opening = true
  function save() {
    if (!main || opening || leaving) return
    const layout = withPlaces()
    onSave?.(layout)
    if (saveAs === undefined) return
    try {
      localStorage.setItem(saveAs, JSON.stringify(layout))
    } catch (error) {
      console.error('dockista: the layout was not saved:', error)
    }
  }

  /** The saved layout, or nothing if there is none or it cannot be read. */
  function saved(): SavedLayout | undefined {
    try {
      const layout = saveAs === undefined ? null : JSON.parse(localStorage.getItem(saveAs) ?? 'null')
      return layout && 'state' in tryDeserialize(layout) ? layout : undefined
    } catch {
      return undefined
    }
  }

  // --- The window ---

  child = initPopoutChild({ container: container ?? document.body, panels, renderer, collectState })
  const first: LayoutConfig = (child ? undefined : saved()) ?? options.layout ?? {}
  const engine = child?.engine ?? createLayoutEngine(first)
  if (!child) {
    places = collectPlaces(engine.instanceId, () => main!.list().map((w) => w.nodeId), save)
    main = createPopout(engine, {
      ...options.popout,
      renderer,
      collectState,
      onChange: save,
      // The plugin reads the place from the address and puts the window there.
      openWindow(address, features, node) {
        const url = new URL(address)
        const place = places!.get(node)
        if (place) url.searchParams.set('dk-place', [place.x, place.y, place.width, place.height].join())
        return window.open(url, '_blank', features)
      },
    })
    for (const [type, factory] of Object.entries(panels)) main.renderer.registerPanel(type, factory)
  }
  const host = (child ?? main)!
  webApps = attachWebApps({ engine, renderer: host.renderer, onLooseWindows: options.onLooseWindows, overlays: options.overlays })
  if (!child && container) host.renderer.mount(container, engine)

  function restore(layout: SavedLayout) {
    engine.flush()
    for (const { nodeId, place } of layout.popouts ?? []) if (place) places!.set(nodeId, place)
    main!.restore(layout)
    opening = false
  }
  let stopObserving = () => {}

  if (main) {
    void webApps.ready.catch(() => {}).then(() => restore(first))
    stopObserving = observeLayout(engine, { layoutChanged: save })
  }
  const stopReporting = child ? reportPlace(new URLSearchParams(location.search).get('dk-popout')!, engine) : () => places!.destroy()

  return {
    ...webApps,
    engine,
    renderer: host.renderer,
    isChild: child !== null,
    popout: host,
    open(layout) {
      if (!main) return
      opening = true
      engine.dispatch({ type: 'loadLayout', config: layout })
      restore(layout)
      // A panel that is in the new layout as well stays in its window. If the layout does not have
      // that window, the panel goes to its place in the layout.
      for (const { nodeId } of main.list()) if (!layout.popouts?.some((w) => w.nodeId === nodeId)) main.close(nodeId)
      save()
    },
    serialize: () => (main ? withPlaces() : serialize(engine.getState(), { collectState })),
    popOut: (nodeId) => void main?.open(nodeId),
    windows: () => host.windows(),
    move: (panelId, target) => host.move(panelId, target),
    destroy() {
      leaving = true
      stopReporting()
      stopObserving()
      if (main) main.destroy()
      else host.renderer.unmount()
      webApps.destroy()
    },
  }
}

/** A button in the header of a stack that shows a web app. */
function undockButton(label: string, undock: (panel: string) => void) {
  return headerSlots({
    right(element, stack) {
      const active = () => stack.children[stack.activeIndex]
      const button = document.createElement('button')
      button.type = 'button'
      button.title = label
      button.ariaLabel = label
      button.textContent = '↗'
      Object.assign(button.style, { all: 'unset', cursor: 'pointer', padding: '0 8px', color: 'var(--dk-color-control)' })
      button.onclick = () => undock(active()!.id)
      const draw = () => (button.style.display = active()?.panelType === APP ? '' : 'none')
      draw()
      element.append(button)
      return {
        update(next) {
          stack = next
          draw()
        },
      }
    },
  })
}
