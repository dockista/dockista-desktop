// Your own panels: a function that fills an element. Use any library you like in it.
import type { PanelFactory } from '@dockista/dom'
import { bus } from '@dockista/desktop'

const list = ['Call the supplier', 'Check the invoice', 'Plan the week']

export const tasks: PanelFactory = (element) => {
  const items = list.map((text) => {
    const button = document.createElement('button')
    button.type = 'button'
    button.className = 'task'
    button.textContent = text
    button.onclick = () => select(text)
    return button
  })
  element.append(...items)
}

export const details: PanelFactory = (element) => {
  const text = document.createElement('p')
  text.className = 'details'
  const draw = () => (text.textContent = selected ? `Selected: ${selected}` : 'Select a task.')
  draw()
  element.append(text)
  selection.addEventListener('change', draw)
  return { dispose: () => selection.removeEventListener('change', draw) }
}

// The selection is the same in all windows: a window tells the others over the bus.
const selection = new EventTarget()
let selected = ''
function show(text: string) {
  selected = text
  selection.dispatchEvent(new Event('change'))
}
function select(text: string) {
  show(text)
  // `to: null` means only the pages of this app. The website does not get it.
  void bus.publish({ type: 'task.selected', text }, { to: null })
}
bus.subscribe((message, from) => {
  if (from.app === null && message.type === 'task.selected') show(message.text)
})
