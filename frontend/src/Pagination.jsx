export const PAGE_SIZES = [10, 20, 50]
export function savedPageSize() {
  try { const n = Number(localStorage.getItem('history-page-size')); return PAGE_SIZES.includes(n) ? n : 10 } catch { return 10 }
}
export default function Pagination({ page, pageSize, total, changePage, changeSize }) {
  const pages = Math.max(1, Math.ceil(total / pageSize))
  return <nav className="history-pagination" aria-label="战绩分页">
    <span>共 {total} 局 · 第 {page} / {pages} 页</span>
    <label>每页<select value={pageSize} onChange={e => changeSize(Number(e.target.value))} aria-label="每页显示条数">{PAGE_SIZES.map(n => <option key={n} value={n}>{n} 条</option>)}</select></label>
    <button className="button secondary" disabled={page <= 1} onClick={() => changePage(page - 1)}>上一页</button>
    <button className="button secondary" disabled={page >= pages} onClick={() => changePage(page + 1)}>下一页</button>
  </nav>
}
