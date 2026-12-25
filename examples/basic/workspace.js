// A workspace that starts empty. Buttons add web apps and dock loose windows.
import { apps, createWorkspace } from '@dockista/desktop'
import '@dockista/dom/base.css'
import '@dockista/theme/dark.css'
import './style.css'
import './workspace.css'

function button(label, onclick) {
  const element = document.createElement('button')
  element.textContent = label
  element.onclick = onclick
  return element
}

const workspace = createWorkspace(document.getElementById('layout'), {
  undockLabel: 'Undock',
  onLooseWindows: (windows) =>
    document
      .getElementById('free')
      .replaceChildren(...windows.map((loose) => button(`Dock ${loose.title}`, () => workspace.dock(loose)))),
})
for (const app of await apps()) {
  document.getElementById('apps').append(button(app.title, () => workspace.addApp(app.id)))
}
// A panel that was popped out gets this page as well.
document.getElementById('bar').hidden = workspace.isChild
window.workspace = workspace // for the trials
