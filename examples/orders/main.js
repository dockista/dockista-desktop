// An order desk with a look of its own. The order list and the details are panels of this
// app; Tracking is a web app of somebody else. They talk over the bus.
import { appPanel, bus, createWorkspace } from '@dockista/desktop'
import '@dockista/dom/base.css'
import '@dockista/theme/light.css'
import './style.css'

const orders = [
  { id: 1041, customer: 'Bakery North', item: 'Flour, 500 kg', status: 'open' },
  { id: 1042, customer: 'Hotel Seeblick', item: 'Towels, 200', status: 'packed' },
  { id: 1043, customer: 'City Clinic', item: 'Gloves, 40 boxes', status: 'shipped' },
]

/** Shows a selected order here and in every other window. */
const selection = new EventTarget()
let selected = orders[0]
function select(id) {
  selected = orders.find((order) => order.id === id) ?? selected
  selection.dispatchEvent(new Event('change'))
}

function ordersPanel(element) {
  const table = document.createElement('table')
  const draw = () =>
    table.replaceChildren(
      ...orders.map((order) => {
        const row = document.createElement('tr')
        row.className = order === selected ? 'selected' : ''
        const number = document.createElement('button') // for the keyboard, a click anywhere in the row works too
        number.textContent = order.id
        row.insertCell().append(number)
        for (const text of [order.customer, order.item, order.status]) row.insertCell().textContent = text
        row.onclick = () => {
          select(order.id)
          // To everybody, because Tracking follows it.
          bus.publish({ type: 'order.selected', id: order.id, customer: order.customer })
        }
        return row
      }),
    )
  draw()
  element.append(table)
  selection.addEventListener('change', draw)
  return { dispose: () => selection.removeEventListener('change', draw) }
}

function detailsPanel(element) {
  const text = document.createElement('p')
  text.className = 'details'
  const draw = () => (text.textContent = `Order ${selected.id} for ${selected.customer}: ${selected.item}, ${selected.status}`)
  draw()
  element.append(text)
  selection.addEventListener('change', draw)
  return { dispose: () => selection.removeEventListener('change', draw) }
}

bus.subscribe((message, from) => {
  // Only pages of this app may change the selection, web apps may not.
  if (from.app === null && message.type === 'order.selected') select(message.id)
})

const workspace = createWorkspace(document.getElementById('layout'), {
  saveAs: 'orders',
  panels: { orders: ordersPanel, details: detailsPanel },
  layout: {
    root: {
      type: 'row',
      sizes: [3, 2],
      children: [
        { type: 'stack', children: [{ type: 'panel', panelType: 'orders', title: 'Orders' }] },
        {
          type: 'column',
          children: [
            { type: 'stack', children: [{ type: 'panel', panelType: 'details', title: 'Details' }] },
            { type: 'stack', children: [appPanel('tracking', 'Tracking')] },
          ],
        },
      ],
    },
  },
})
workspace.renderer.getRootElement()?.classList.add('dk-theme-light') // a popped-out window takes it from this one
document.getElementById('tracking').onclick = () => workspace.addApp('tracking')
// A tab that was dragged out of the window loads this page as well.
document.querySelector('header').hidden = workspace.isChild
