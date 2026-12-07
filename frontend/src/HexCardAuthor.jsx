import './hex-card-author.css'

const authors = new Map([
  ['v4_tactic_commander_banner', '史留香'],
  ['v5_team_duel', '刚哥'],
  ['v5_fun_date_tail', '老B毛'],
  ['v13_convert_remaining_gold', '老B毛'],
  ['v14_tactic_five_items', '史留香'],
  ['v14_tactic_no_items_eight', '刚哥'],
  ['v15_female_kills', '史留香'],
  ['v15_change_digit', '布鲁斯'],
  ['v15_average', '老B毛'],
  ['v15_slow_cook', '布鲁斯'],
  ['v15_quick_draw', '史留香'],
  ['v15_scars', '布鲁斯'],
  ['v15_television', '布鲁斯'],
  ['v15_hatred', '布鲁斯'],
  ['v15_scratch', '布鲁斯'],
  ['v15_slap', '布鲁斯'],
])

export default function HexCardAuthor({ card }) {
  const author = authors.get(card.id?.replace(/_r\d+$/, '')) ?? 'kkk'
  return <small className="hex-card-author">
    <span>作者</span>{' '}<span aria-hidden="true">|</span>{' '}<span>{author}</span>
  </small>
}
