import { DEFAULT_TAB_MENU, compass, contextMenu, floating, keyboard } from '@dockista/dom'
import { appPanel, createWorkspace, windowItems } from '@dockista/desktop'
import '@dockista/dom/base.css'
import '@dockista/theme/auto.css'
import './style.css'
import { details, tasks } from './panels'

// How the app looks at the first start. After that it opens as the user left it.
const layout = {
  root: {
    type: 'row' as const,
    sizes: [2, 3],
    children: [
      {
        type: 'column' as const,
        children: [
          { type: 'stack' as const, children: [{ type: 'panel' as const, id: 'tasks', panelType: 'tasks', title: 'Tasks' }] },
          { type: 'stack' as const, children: [{ type: 'panel' as const, id: 'details', panelType: 'details', title: 'Details' }] },
        ],
      },
      // A web app from src-tauri/tauri.conf.json.
      { type: 'stack' as const, children: [appPanel('website', 'Website')] },
    ],
  },
}

const workspace = createWorkspace(document.getElementById('layout')!, {
  panels: { tasks, details },
  layout,
  saveAs: 'layout',
  renderer: {
    features: [
      floating(),
      compass(),
      keyboard(),
      contextMenu({ items: (panel) => [...DEFAULT_TAB_MENU, 'separator', ...windowItems(workspace, panel)] }),
    ],
  },
})

// A panel in a window of its own loads this page as well, and needs no bar.
document.getElementById('bar')!.hidden = workspace.isChild
document.getElementById('reset')!.onclick = () => workspace.open(layout)
