import { useState } from 'react'

export default function ValidatedForm({ children, onSubmit, onInput, ...props }) {
  const [message, setMessage] = useState('')

  function submit(event) {
    const form = event.currentTarget
    if (!form.checkValidity()) {
      event.preventDefault()
      const field = form.querySelector(':invalid')
      const label = field.labels?.[0]?.textContent.trim() || field.placeholder || '这项内容'
      setMessage(field.validity.valueMissing ? `请填写${label}。` : field.validationMessage)
      field.focus()
      return
    }
    setMessage('')
    onSubmit?.(event)
  }

  return <form {...props} noValidate onSubmit={submit} onInvalidCapture={event => event.preventDefault()}
    onInput={event => { setMessage(''); onInput?.(event) }}>
    {children}
    {message && <p className="form-validation-message" role="alert">{message}</p>}
  </form>
}
