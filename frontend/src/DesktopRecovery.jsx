import { Component } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { RotateCw, X } from 'lucide-react'
import { windowAction } from './DesktopOptions.jsx'

// Keep an exit path on frameless windows even if a room component fails.
export default class DesktopRecovery extends Component {
  state = { failed: false }
  static getDerivedStateFromError() { return { failed: true } }
  componentDidCatch() {
    delete document.body.dataset.floating
    delete document.body.dataset.mini
    void windowAction('restore').catch(() => {})
  }
  render() {
    if (!this.state.failed) return this.props.children
    return <main role="alert" data-tauri-drag-region="" style={{
      position: 'fixed', inset: 0, background: 'var(--paper)', color: 'var(--ink)',
      display: 'grid', placeContent: 'center', textAlign: 'center', gap: 10,
    }}>
      窗口加载失败
      <div style={{ display: 'flex', gap: 10 }}>
        <button className="button primary" onClick={() => window.location.reload()}><RotateCw size={16}/>重新载入</button>
        <button className="button quiet" onClick={() => invoke('desktop_exit')}><X size={16}/>退出</button>
      </div>
    </main>
  }
}
