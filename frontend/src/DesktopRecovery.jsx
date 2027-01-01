import { Component } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { RotateCw, X } from 'lucide-react'
import { windowAction } from './DesktopOptions.jsx'

// Keep an exit path on frameless windows even if a room component fails.
export default class DesktopRecovery extends Component {
  state = { failed: false, error: null }
  static getDerivedStateFromError(error) { return { failed: true, error } }
  componentDidCatch(error, info) {
    delete document.body.dataset.floating
    delete document.body.dataset.mini
    const diagnostic = {
      at: new Date().toISOString(),
      message: error?.message ?? String(error),
      stack: error?.stack ?? '',
      componentStack: info?.componentStack ?? '',
      userAgent: navigator.userAgent,
      version: import.meta.env.VITE_APP_VERSION ?? 'unknown',
    }
    try { localStorage.setItem('hexofffield.last-render-error', JSON.stringify(diagnostic)) } catch { /* Storage can be unavailable in recovery mode. */ }
    void windowAction('restore').catch(() => {})
  }
  copyDiagnostic = async () => {
    const value = (() => { try { return localStorage.getItem('hexofffield.last-render-error') } catch { return null } })()
    if (!value) return
    try { await navigator.clipboard.writeText(value) } catch { /* Clipboard permission is optional. */ }
  }
  render() {
    if (!this.state.failed) return this.props.children
    const message = this.state.error?.message ?? '未知渲染错误'
    return <main role="alert" data-tauri-drag-region="" style={{
      position: 'fixed', inset: 0, background: 'var(--paper)', color: 'var(--ink)',
      display: 'grid', placeContent: 'center', textAlign: 'center', gap: 10,
    }}>
      <div>
        <h1 style={{ margin: 0, fontSize: 22 }}>窗口加载失败</h1>
        <p style={{ maxWidth: 520, margin: '8px auto 0', color: 'var(--muted)', fontSize: 13, overflowWrap: 'anywhere' }}>{message}</p>
      </div>
      <div style={{ display: 'flex', gap: 10 }}>
        <button className="button primary" onClick={() => window.location.reload()}><RotateCw size={16}/>重新载入</button>
        <button className="button quiet" onClick={this.copyDiagnostic}>复制诊断</button>
        <button className="button quiet" onClick={() => invoke('desktop_exit')}><X size={16}/>退出</button>
      </div>
    </main>
  }
}
