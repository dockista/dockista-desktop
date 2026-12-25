import type { LayoutEngine, LayoutNode, PanelNode, StackNode } from '@dockista/core'
import type { DropTarget, FeatureContext, RendererFeature } from '@dockista/dom'
import type { Popout, PopoutChild } from '@dockista/popout'
import { call } from './core.js'

/** On the body of a window while a tab from another window is dragged over it. */
export const DRAG_OVER = 'dockista-drag-over'

interface Point {
  x: number
  y: number
}

/** What the windows of the app tell each other. `to` is the label of a window. A family is a main
 * window with all windows that were popped out of it: only they can pass panels on directly. */
type Message =
  | ({ type: 'over'; to: string } & Point)
  | { type: 'out'; to: string }
  | ({ type: 'drop'; to: string; from: string; family: string; panels: string[] } & Point)
  /** Answer to a drop in the same family: move the panels to the window that has these nodes, or
   * with null to the main one. */
  | { type: 'take'; to: string; panels: string[]; nodes: string[] | null }
  /** Answer to a drop from another family, to its main window: hand the panels over. */
  | { type: 'give'; family: string; to: string; panels: string[]; place: DropTarget }
  | { type: 'given'; to: string; panels: PanelNode[]; place: DropTarget }
  /** To the main window: give these panels a window of their own. */
  | { type: 'tear'; family: string; panels: string[] }

const label = () => (window as any).__TAURI_INTERNALS__.metadata.currentWindow.label as string

export function stacksOf(engine: LayoutEngine): StackNode[] {
  const { root, floating, edges } = engine.getState()
  const visit = (node: LayoutNode | null): StackNode[] =>
    !node || node.type === 'panel' ? [] : node.type === 'stack' ? [node] : node.children.flatMap(visit)
  return [root, ...floating.map((group) => group.root), ...Object.values(edges).map((edge) => edge.stack)].flatMap(visit)
}

/** Drags tabs from one window into another, and out of a window into one of its own. The windows
 * are those popped out of this one, and other workspaces of the app. Has to be the first feature
 * of the renderer. `createWorkspace` has it already.
 *
 * `windows` gives what `createPopout` or `initPopoutChild` returned. It is asked later, because the
 * renderer is made before. */
export function dragBetweenWindows(windows: () => Popout | PopoutChild | null): RendererFeature {
  return (context) => {
    const own = label()
    const params = new URLSearchParams(location.search)
    const isChild = params.has('dk-popout')
    const family = params.get('dk-popout') ?? context.appEngine.instanceId
    const channel = new BroadcastChannel('dockista-desktop')
    const send = (message: Message) => channel.postMessage(message)

    // --- The window the drag comes from ---

    /** The dragged panel, stack or tab group. */
    let source: string | null = null
    let at: Point = { x: 0, y: 0 }
    let released = false
    /** What is under the cursor: a workspace of this app, or null for anything else. */
    type Found = ({ window: string } & Point) | null
    let over: Found = null
    let looking: Promise<Found> | undefined

    function look() {
      looking ??= call<Found>('workspace_under_cursor')
        .catch((error) => {
          console.error('dockista:', error)
          return over
        })
        .then((now) => {
          looking = undefined
          if (!source) return now
          if (over && over.window !== own && over.window !== now?.window) send({ type: 'out', to: over.window })
          over = now
          if (now && now.window !== own) send({ type: 'over', to: now.window, x: now.x, y: now.y })
          return now
        })
    }

    const onUp = () => (released = true)

    async function finish(node: string, point: Point, last: Found) {
      const box = context.root.getBoundingClientRect()
      const isInside = point.x >= box.left && point.x <= box.right && point.y >= box.top && point.y <= box.bottom
      // It was dropped here. The renderer has done that already.
      if (isInside && (!last || last.window === own)) return
      const target = looking ? await looking : last
      if (target?.window === own) return
      const stacks = stacksOf(context.engine)
      const panels = stacks.flatMap((s) => s.children.filter((c) => [s.id, c.id, c.groupId].includes(node))).map((c) => c.id)
      if (panels.length === 0) return
      if (target) return send({ type: 'drop', to: target.window, from: own, family, panels, x: target.x, y: target.y })
      // A window that has nothing else moves as a whole.
      const whole = isChild && stacks.every((s) => s.children.every((c) => panels.includes(c.id)))
      await call('workspace_tear_off', { whole })
      if (whole) return
      if (isChild) send({ type: 'tear', family, panels })
      else tearOff(panels)
    }

    // --- The window it goes to ---

    function show(point: Point | null) {
      document.body.classList.toggle(DRAG_OVER, point !== null)
      context.showPreview(point && (context.dropTargetAt(point.x, point.y)?.preview ?? null))
    }

    /** Calls back once these panels are in this window. */
    function arrived(panels: string[], then: () => void) {
      const isHere = () => panels.every((id) => context.engine.findNode(id))
      if (isHere()) return then()
      const stop = context.engine.subscribe(() => {
        if (!isHere()) return
        stop()
        queueMicrotask(then)
      })
      setTimeout(stop, 5000)
    }

    function drop(message: Message & { type: 'drop' }) {
      const { family: from, panels, x, y } = message
      const place = placeAt(context, x, y)
      if (!place) return
      if (from !== family) return send({ type: 'give', family: from, to: own, panels, place })
      const nodes = stacksOf(context.engine).flatMap((s) => [s.id, ...s.children.map((c) => c.id)])
      send({ type: 'take', to: message.from, panels, nodes: isChild ? [...nodes, params.get('dk-node')!] : null })
      arrived(panels, () => {
        context.engine.transaction(() => {
          const [first, ...rest] = panels as [string, ...string[]]
          if (place.targetId && context.engine.findNode(place.targetId)) {
            context.engine.dispatch({ type: 'moveNode', sourceId: first, ...place })
          }
          const stack = context.engine.getParent(first)
          for (const id of rest) context.engine.dispatch({ type: 'moveNode', sourceId: id, targetId: stack!.id, position: 'tab' })
          context.engine.dispatch({ type: 'focusPanel', nodeId: first })
        })
      })
    }

    function take({ panels, nodes }: Message & { type: 'take' }) {
      const host = windows()
      // The main window names each window after a node in it.
      const target = nodes && host?.windows().find((w) => w.nodeId !== null && nodes.includes(w.nodeId))?.nodeId
      if (target === undefined) return
      for (const id of panels) host?.move(id, target)
    }

    // --- The main window, for all of its family ---

    async function tearOff(panels: string[]) {
      const popout = windows() as Popout
      for (const id of panels) popout.move(id, null)
      arrived(panels, async () => {
        const first = panels[0]!
        const stack = context.engine.getParent(first)
        const isStack = stack?.type === 'stack' && stack.children.every((c) => panels.includes(c.id))
        const [node, rest] = isStack ? [stack.id, []] : [first, panels.slice(1)]
        popout.open(node)
        for (let i = 0; rest.length > 0 && i < 100; i++) {
          if (popout.windows().some((w) => w.nodeId === node)) return rest.forEach((id) => popout.move(id, node))
          await new Promise((resolve) => setTimeout(resolve, 100))
        }
      })
    }

    function give({ to, panels, place }: Message & { type: 'give' }) {
      const host = windows() as Popout
      for (const id of panels) host.move(id, null)
      arrived(panels, () => {
        const nodes = panels.map((id) => context.engine.findNode(id) as PanelNode)
        context.engine.transaction(() => {
          for (const nodeId of panels) context.engine.dispatch({ type: 'detachNode', nodeId })
        })
        // A rule of the app may keep some of them here.
        send({ type: 'given', to, place, panels: nodes.filter((node) => !context.engine.findNode(node.id)) })
      })
    }

    function insert({ panels, place }: Message & { type: 'given' }) {
      const isTaken = (id: string) => context.engine.findNode(id) !== undefined
      const children = panels.map((panel) => ({ ...panel, id: isTaken(panel.id) ? crypto.randomUUID() : panel.id, groupId: undefined }))
      if (children.length === 0) return
      context.engine.dispatch({ type: 'insertNode', node: { type: 'stack', children }, ...place })
      context.engine.dispatch({ type: 'focusPanel', nodeId: children[0]!.id })
    }

    channel.onmessage = ({ data }: MessageEvent<Message>) => {
      if ('to' in data && data.type !== 'give' && data.to !== own) return
      if ((data.type === 'give' || data.type === 'tear') && (isChild || data.family !== family)) return
      switch (data.type) {
        case 'over':
          return show(data)
        case 'out':
          return show(null)
        case 'drop':
          show(null)
          return drop(data)
        case 'take':
          return take(data)
        case 'give':
          return give(data)
        case 'given':
          return insert(data)
        case 'tear':
          return void tearOff(data.panels)
      }
    }

    window.addEventListener('pointerup', onUp, true)
    return {
      update() {},
      drop: () => (over && over.window !== own ? null : undefined),
      dragOver(_target, drag) {
        if (!drag.nodeId) return
        if (!source) {
          source = drag.nodeId
          released = false
          over = { window: own, x: drag.x, y: drag.y }
        }
        at = { x: drag.x, y: drag.y }
        look()
      },
      dragEnd() {
        const [node, last] = [source, over]
        source = over = null
        if (!node) return
        if (last && last.window !== own) send({ type: 'out', to: last.window })
        if (released) void finish(node, at, last)
      },
      destroy() {
        window.removeEventListener('pointerup', onUp, true)
        channel.close()
      },
    }
  }
}

function placeAt(context: FeatureContext, x: number, y: number): DropTarget | null {
  const found = context.dropTargetAt(x, y)
  if (!found) return null
  const { preview, ...place } = found
  return place
}
