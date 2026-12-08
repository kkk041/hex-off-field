import { Swords } from 'lucide-react'

const phases = {
  None: ['等待下一局', '已连接房主的 LOL，进入对局后会自动更新。'],
  Lobby: ['等待下一局', '已连接房主的 LOL，进入对局后会自动更新。'],
  Matchmaking: ['匹配中', '正在为房主匹配对局。'],
  ReadyCheck: ['等待确认对局', '匹配成功，等待玩家确认。'],
  ChampSelect: ['英雄选择中', '局外海克斯已开启，选好牌再一起上场。'],
  GameStart: ['正在加载对局', '已检测到游戏启动，等待进入对局。'],
  InProgress: ['对局中', '房主已进入对局，结束后会自动获取伤害并结算。'],
  InGame: ['对局中', '房主已进入对局，结束后会自动获取伤害并结算。'],
  Reconnect: ['对局中 · 等待重连', '本局尚未结束，等待房主重新连接游戏。'],
  WaitingForStats: ['等待结算', '对局已结束，等待客户端生成伤害数据。'],
  PreEndOfGame: ['等待结算', '对局已结束，等待客户端生成伤害数据。'],
  EndOfGame: ['对局已结束', '正在同步本局伤害数据。'],
  TerminatedInError: ['对局已中断', '等待客户端更新对局状态。'],
}

export default function GameflowStatus({ gameflow, latestGame, syncError, compact = false }) {
  const phase = gameflow?.phase
  const synced = phase === 'EndOfGame' && gameflow.gameId && latestGame?.gameId === gameflow.gameId
  const [title, message] = syncError
    ? ['对局状态更新中断', '连接恢复后会自动更新。']
    : !gameflow
      ? ['暂未获取对局状态', '房主连接 LOL 后会自动更新。']
      : synced
        ? ['本局伤害已同步', '赛果已自动展现在房间下方，可核对原始伤害与海克斯结算。']
        : phases[phase] ?? ['正在获取对局状态', '等待客户端更新。']
  const active = !syncError && ['GameStart', 'InProgress', 'InGame', 'Reconnect'].includes(phase)
  return <section className={`room-gameflow${compact ? ' is-compact' : ''}`} data-phase={syncError || !gameflow ? 'unknown' : phase} data-active={active || undefined} aria-label="LOL 对局状态" role="status">
    <Swords aria-hidden="true" />
    <div>
      <strong>{title}</strong>
      <p>{message}</p>
    </div>
  </section>
}
