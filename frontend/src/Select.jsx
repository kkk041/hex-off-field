import { Children, useEffect, useId, useLayoutEffect, useRef, useState } from 'react'
import { Check, ChevronDown } from 'lucide-react'

// Keep a native select for form serialization and the existing change handlers.
export default function Select({ children, className = '', value, defaultValue, onChange, disabled, id, name, ...props }) {
  const generatedId = useId()
  const buttonId = id || generatedId
  const listId = `${buttonId}-options`
  const native = useRef(null)
  const trigger = useRef(null)
  const menu = useRef(null)
  const typeahead = useRef({ text: '', at: 0 })
  const [open, setOpen] = useState(false)
  const [current, setCurrent] = useState(defaultValue)
  const [active, setActive] = useState(0)
  const [label, setLabel] = useState('')
  const [position, setPosition] = useState({})
  const options = Children.toArray(children).filter(child => child.type === 'option').map(child => ({
    value: String(child.props.value ?? Children.toArray(child.props.children).join('')),
    label: Children.toArray(child.props.children).join(''),
    disabled: !!child.props.disabled,
  }))
  const selected = options.findIndex(option => option.value === String(value ?? current))
  const selectedIndex = selected < 0 ? Math.max(0, options.findIndex(option => !option.disabled)) : selected

  useLayoutEffect(() => {
    const parent = trigger.current.closest('label') || document.querySelector(`label[for="${CSS.escape(buttonId)}"]`)
    if (!parent) return
    const copy = parent.cloneNode(true)
    copy.querySelectorAll('.ui-select').forEach(node => node.remove())
    setLabel(copy.textContent.trim())
  }, [buttonId])

  useEffect(() => {
    if (!open) return
    const close = event => { if (!menu.current?.contains(event.target)) menu.current?.hidePopover() }
    window.addEventListener('resize', close)
    window.addEventListener('scroll', close, true)
    return () => { window.removeEventListener('resize', close); window.removeEventListener('scroll', close, true) }
  }, [open])

  useEffect(() => { if (disabled) menu.current?.hidePopover() }, [disabled])

  function show() {
    const bounds = trigger.current.getBoundingClientRect()
    const width = Math.min(Math.max(bounds.width, 220), innerWidth - 24)
    const height = Math.min(options.length * 40 + 12, 280)
    const below = innerHeight - bounds.bottom - 12
    const above = bounds.top - 12
    const upward = below < height && above > below
    const available = Math.max(80, upward ? above : below)
    setPosition({ left: Math.max(12, Math.min(bounds.left, innerWidth - width - 12)), top: upward ? bounds.top - Math.min(height, available) - 6 : bounds.bottom + 6, width, maxHeight: Math.min(height, available) })
    setActive(selectedIndex)
    menu.current.showPopover()
    setOpen(true)
  }

  function choose(index) {
    const option = options[index]
    if (!option || option.disabled) return
    native.current.value = option.value
    native.current.dispatchEvent(new Event('change', { bubbles: true }))
    menu.current.hidePopover()
    setOpen(false)
    trigger.current.focus({ preventScroll: true })
  }

  function move(index, direction) {
    for (let count = 0; count < options.length; count++) {
      index = (index + options.length) % options.length
      if (!options[index].disabled) {
        setActive(index)
        menu.current.querySelector(`[data-option="${index}"]`)?.scrollIntoView({ block: 'nearest' })
        return
      }
      index += direction
    }
  }

  function keydown(event) {
    if (['ArrowDown', 'ArrowUp', 'Home', 'End', 'Enter', ' '].includes(event.key)) {
      event.preventDefault()
      if (!menu.current.matches(':popover-open')) { show(); return }
      if (event.key === 'Enter' || event.key === ' ') { choose(active); return }
      const direction = event.key === 'ArrowUp' || event.key === 'End' ? -1 : 1
      move(event.key === 'Home' ? 0 : event.key === 'End' ? options.length - 1 : active + direction, direction)
    } else if (event.key === 'Escape' && menu.current.matches(':popover-open')) {
      event.preventDefault()
      event.stopPropagation()
      menu.current.hidePopover()
      setOpen(false)
    } else if (event.key === 'Tab') menu.current.hidePopover()
    else if (event.key.length === 1 && !event.ctrlKey && !event.metaKey) {
      const now = Date.now()
      typeahead.current = { text: (now - typeahead.current.at > 700 ? '' : typeahead.current.text) + event.key.toLowerCase(), at: now }
      const found = options.findIndex(option => !option.disabled && option.label.toLowerCase().startsWith(typeahead.current.text))
      if (found >= 0) { if (!open) show(); move(found, 1) }
    }
  }

  return <span className={`ui-select ${className}`}>
    <button {...props} id={buttonId} ref={trigger} type="button" className="ui-select-trigger" role="combobox" disabled={disabled || !options.length}
      aria-label={props['aria-label'] || label || undefined} aria-haspopup="listbox" aria-controls={listId} aria-expanded={open}
      aria-activedescendant={open ? `${listId}-${active}` : undefined} onKeyDown={keydown}
      onClick={() => menu.current.matches(':popover-open') ? menu.current.hidePopover() : show()}>
      <span>{options[selectedIndex]?.label ?? ''}</span><ChevronDown aria-hidden="true" />
    </button>
    <select ref={native} name={name} value={value} defaultValue={defaultValue} disabled={disabled} hidden aria-hidden="true" tabIndex={-1}
      onChange={event => { setCurrent(event.target.value); onChange?.(event) }}>{children}</select>
    <div ref={menu} id={listId} className="ui-select-menu" popover="auto" role="listbox" aria-label={props['aria-label'] || label || undefined}
      style={position} onToggle={() => setOpen(menu.current.matches(':popover-open'))}>
      {options.map((option, index) => <div key={`${option.value}-${index}`} id={`${listId}-${index}`} role="option" aria-selected={index === selectedIndex}
        aria-disabled={option.disabled || undefined} data-active={index === active || undefined} data-option={index}
        onMouseDown={event => event.preventDefault()} onMouseMove={() => !option.disabled && setActive(index)} onClick={() => choose(index)}>
        <span>{option.label}</span>{index === selectedIndex && <Check aria-hidden="true" />}
      </div>)}
    </div>
  </span>
}
