import { Component, Suspense } from 'react'

export default class DeferredContent extends Component {
  state = { failed: false }

  static getDerivedStateFromError() {
    return { failed: true }
  }

  render() {
    if (this.state.failed) return <section className="frame workspace" role="alert">
      <p>页面资源加载失败。</p>
      <button type="button" className="button secondary" onClick={() => location.reload()}>刷新页面</button>
    </section>
    return <Suspense fallback={this.props.fallback}>{this.props.children}</Suspense>
  }
}
