import { Component } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { Copy, RotateCw, X } from 'lucide-react'
import { version } from '../src-tauri/tauri.conf.json'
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
      version,
      client: import.meta.env.MODE === 'collector' ? 'collector' : 'desktop',
    }
    this.diagnostic = JSON.stringify(diagnostic)
    try { localStorage.setItem('hexofffield.last-render-error', this.diagnostic) } catch { /* Keep the in-memory copy. */ }
    void windowAction('restore').catch(() => {})
  }
  copyDiagnostic = async () => {
    try {
      await navigator.clipboard.writeText(this.diagnostic)
      this.setState({ copy: 'done' })
    } catch {
      this.setState({ copy: 'manual' })
    }
  }
  render() {
    if (!this.state.failed) return this.props.children
    const message = this.state.error?.message ?? '未知渲染错误'
    return <main role="alert" data-tauri-drag-region="" style={{
      position: 'fixed', inset: 0, background: 'var(--paper)', color: 'var(--ink)',
      display: 'grid', justifyContent: 'center', alignContent: 'safe center', textAlign: 'center',
      gap: 10, padding: 12, overflow: 'auto', gridTemplateColumns: 'minmax(0, 520px)',
    }}>
      <div>
        <h1 style={{ margin: 0, fontSize: 22 }}>窗口加载失败 <small>v{version}</small></h1>
        <p style={{ maxWidth: 520, margin: '8px auto 0', color: 'var(--muted)', fontSize: 13, overflowWrap: 'anywhere' }}>{message}</p>
      </div>
      <div style={{ display: 'flex', flexWrap: 'wrap', justifyContent: 'center', gap: 8 }}>
        <button className="button primary" onClick={() => window.location.reload()}><RotateCw size={16}/>重新载入</button>
        <button className="button quiet" onClick={this.copyDiagnostic}><Copy size={16}/>{this.state.copy === 'done' ? '已复制' : '复制诊断'}</button>
        <button className="button quiet" onClick={() => invoke('desktop_exit')}><X size={16}/>退出</button>
      </div>
      {this.state.copy === 'manual' && <textarea readOnly aria-label="诊断信息" autoFocus
        onFocus={event => event.currentTarget.select()} value={this.diagnostic} rows={3} />}
    </main>
  }
}
