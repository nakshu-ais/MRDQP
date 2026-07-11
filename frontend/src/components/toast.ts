// Minimal provider-less toast: no context, no portal component to mount.
// Usage: toast('Loaded 356 rows', 'good') — renders into a fixed container
// appended to <body> on first use. Auto-dismisses; click to dismiss early.

type Tone = 'good' | 'bad' | 'warn' | 'info'

let container: HTMLDivElement | null = null

function ensureContainer(): HTMLDivElement {
  if (container && document.body.contains(container)) return container
  container = document.createElement('div')
  container.className = 'toast-container'
  document.body.appendChild(container)
  return container
}

export function toast(message: string, tone: Tone = 'info', ms = 4200) {
  const host = ensureContainer()
  const el = document.createElement('div')
  el.className = `toast toast-${tone}`
  el.textContent = message
  el.addEventListener('click', () => dismiss(el))
  host.appendChild(el)
  // enter animation
  requestAnimationFrame(() => el.classList.add('show'))
  const t = window.setTimeout(() => dismiss(el), ms)
  function dismiss(node: HTMLElement) {
    window.clearTimeout(t)
    node.classList.remove('show')
    node.addEventListener('transitionend', () => node.remove(), { once: true })
    // fallback removal if transitionend never fires
    window.setTimeout(() => node.remove(), 600)
  }
}

export const toastOk = (m: string) => toast(m, 'good')
export const toastErr = (m: string) => toast(m, 'bad', 6500)
export const toastWarn = (m: string) => toast(m, 'warn')
