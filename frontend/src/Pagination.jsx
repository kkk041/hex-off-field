export default function Pagination({ page, total, changePage }) {
  const pages = Math.ceil(total / 10)
  if (pages <= 1) return null

  return <nav className="history-pagination" aria-label="战绩分页">
    <span>共 {total} 局 · 第 {page} / {pages} 页</span>
    <button className="button secondary" disabled={page <= 1} onClick={() => changePage(page - 1)}>上一页</button>
    <button className="button secondary" disabled={page >= pages} onClick={() => changePage(page + 1)}>下一页</button>
  </nav>
}
