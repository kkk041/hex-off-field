import { CircleHelp, ClipboardList, Search, Shield, Swords, UsersRound } from 'lucide-react'

const phaseIcons = [UsersRound, Search, Shield, Swords, ClipboardList]

const phases = {
  None: [0, '等待下一局', '在 LOL 里组队后，这里会显示队友状态。'],
  Lobby: [0, '正在组队', '进了 LOL 队伍的房间成员，才会收到本轮海克斯。'],
  Matchmaking: [1, '正在排队', '匹配到对局后，会显示下一步。'],
  ReadyCheck: [1, '等待确认对局', '请在 LOL 客户端确认对局。'],
  ChampSelect: [2, '正在选英雄', '挑好英雄，记得锁定这局的局外海克斯。'],
  GameStart: [3, '正在加载对局', '等游戏加载完成就能开打。'],
  InProgress: [3, '对局中', '打完会自动同步本局伤害。'],
  InGame: [3, '对局中', '打完会自动同步本局伤害。'],
  Reconnect: [3, '等待重连', '房主正在重新连接这局游戏。'],
  WaitingForStats: [4, '等待结算', '正在等 LOL 生成本局战绩。'],
  PreEndOfGame: [4, '等待结算', '正在等 LOL 生成本局战绩。'],
  EndOfGame: [4, '对局已结束', '正在同步本局战绩。'],
  TerminatedInError: [null, '对局已中断', '等待 LOL 客户端更新。'],
}

export default function GameflowStatus({ gameflow, latestGame, syncError, partyCount, memberCount, compact = false }) {
  const phase = gameflow?.phase
  const synced = phase === 'EndOfGame' && gameflow.gameId && latestGame?.gameId === gameflow.gameId
  const [step, title, message] = syncError
    ? [null, '对局状态暂未更新', '连接恢复后会自动刷新。']
    : synced
      ? [4, '本局战绩已同步', compact ? '切到对局结算即可查看。' : '在房间下方可以查看伤害和海克斯结算。']
      : phases[phase] ?? [null, '等待连接 LOL', compact ? '连接 LOL 后会自动同步。' : '采集器连接 LOL 后，这里会显示对局状态。']
  const PhaseIcon = phaseIcons[step] ?? CircleHelp

  return <section className="room-gameflow" data-step={step ?? 'unknown'} aria-label="LOL 对局状态">
    <div className="room-flow-current" role="status">
      <span className="room-flow-icon"><PhaseIcon aria-hidden="true" /></span>
      <div><h2>{title}</h2><p>{message}</p></div>
    </div>
    {!syncError && partyCount != null && <div className="room-flow-count">
      <UsersRound aria-hidden="true" /><span>已进 LOL 队伍</span><strong>{partyCount}<small> / {memberCount}</small></strong>
    </div>}
  </section>
}
