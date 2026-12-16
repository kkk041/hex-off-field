import { useEffect } from 'react'

export default function useDismissibleMenus() {
  useEffect(() => {
    const openedMenus = () => document.querySelectorAll('details[data-dismiss-outside][open]')
    function pointerDown(event) {
      openedMenus().forEach(menu => { if (!menu.contains(event.target)) menu.open = false })
    }
    function activate(event) {
      const summary = event.target.closest('details[data-dismiss-outside] > summary')
      if (summary) {
        openedMenus().forEach(menu => { if (menu !== summary.parentElement) menu.open = false })
        return
      }
      const action = event.target.closest('button,a')
      if (!action) return
      action.closest('details[data-dismiss-outside]')?.removeAttribute('open')
    }
    function escape(event) {
      if (event.key !== 'Escape') return
      const menus = [...openedMenus()]
      if (!menus.length) return
      menus.forEach(menu => { menu.open = false })
      const focused = menus.find(menu => menu.contains(document.activeElement))
      focused?.querySelector('summary')?.focus({ preventScroll: true })
    }
    document.addEventListener('pointerdown', pointerDown, true)
    document.addEventListener('click', activate, true)
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('pointerdown', pointerDown, true)
      document.removeEventListener('click', activate, true)
      document.removeEventListener('keydown', escape)
    }
  }, [])
}
