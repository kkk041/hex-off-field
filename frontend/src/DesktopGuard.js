// WebView2 policy is also applied natively before the first page load.
export function blockBrowserCommands(event) {
  if (event.type === 'contextmenu' || event.key === 'ContextMenu'
    || (event.shiftKey && event.key === 'F10')
    || ((event.ctrlKey || event.metaKey) && (event.code === 'KeyP' || event.key?.toLowerCase() === 'p'))) {
    event.preventDefault()
    event.stopPropagation()
  }
}

export function guardDesktopWindow() {
  window.addEventListener('contextmenu', blockBrowserCommands, true)
  window.addEventListener('keydown', blockBrowserCommands, true)
}
