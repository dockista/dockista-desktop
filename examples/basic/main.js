// The launcher: opens web apps in windows of their own, and workspaces.
import { apps, openApp, openWorkspace } from '@dockista/desktop'
import './style.css'

const status = document.getElementById('status')

function add(parent, label, action) {
  const button = document.createElement('button')
  button.textContent = label
  button.onclick = () => {
    status.textContent = ''
    action().catch((error) => (status.textContent = String(error)))
  }
  document.getElementById(parent).append(button)
}

add('workspaces', 'New workspace', openWorkspace)
for (const app of await apps()) add('apps', app.title, () => openApp(app.id))
