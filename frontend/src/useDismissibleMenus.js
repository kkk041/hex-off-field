import { useEffect } from 'react'

export default function useDismissibleMenus() {
  useEffect(() => {
    const openedMenus = () => document.querySelectorAll('details[data-dismiss-outside][open]')
    function activate(event) {
      // Wait for click so collapsing an inline panel cannot move the target before pointerup.
      openedMenus().forEach(menu => { if (!menu.contains(event.target)) menu.open = false })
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
    document.addEventListener('click', activate, true)
    document.addEventListener('keydown', escape)
    return () => {
      document.removeEventListener('click', activate, true)
      document.removeEventListener('keydown', escape)
    }
  }, [])
}
