import { useId } from 'react'
import { CircleAlert, ClipboardList, Plug, Search, Shield, Swords, UsersRound } from 'lucide-react'

const disconnected = ['idle', Plug, '等待连接 LOL', '请在房主电脑上打开 LOL 客户端。']
const playing = ['playing', Swords, '对局中', '赛后自动同步伤害。']
const settling = ['results', ClipboardList, '等待结算', '正在等 LOL 生成战绩。']

const phases = {
  None: ['idle', UsersRound, '等待下一局', ''],
  Lobby: ['lobby', UsersRound, '正在组队', '加入 LOL 队伍后可参与选牌。'],
  Matchmaking: ['queue', Search, '正在排队', ''],
  ReadyCheck: ['queue', Search, '等待确认对局', '请在 LOL 客户端确认。'],
  ChampSelect: ['selecting', Shield, '正在选英雄', '记得锁定本局海克斯。'],
  GameStart: ['queue', Swords, '正在加载对局', ''],
  InProgress: playing,
  InGame: playing,
  Reconnect: ['warning', CircleAlert, '等待重连', '房主正在重新连接。'],
  WaitingForStats: settling,
  PreEndOfGame: settling,
  EndOfGame: ['results', ClipboardList, '对局已结束', '正在同步战绩。'],
  TerminatedInError: ['warning', CircleAlert, '对局已中断', ''],
}

export default function GameflowStatus({ gameflow, latestGame, syncError, partyCount, memberCount }) {
  const tooltipId = useId()
  const phase = gameflow?.phase
  const synced = phase === 'EndOfGame' && gameflow.gameId && latestGame?.gameId === gameflow.gameId
  const [tone, Icon, title, message] = syncError
    ? ['warning', CircleAlert, '状态同步中断', '连接恢复后会自动刷新。']
    : synced
      ? ['results', ClipboardList, '战绩已同步', '']
      : phases[phase] ?? disconnected

  return <div className="room-collector-indicator" data-tone={tone}>
    <button type="button" aria-label={`对局同步状态，${title}`} aria-describedby={tooltipId}><Icon aria-hidden="true" /></button>
    <div id={tooltipId} role="tooltip" className="room-collector-tooltip"><strong>{title}</strong>
      <p>{message || '自动同步 LOL 队伍、选牌时机和赛后战绩。'}</p>
      {!syncError && partyCount != null && <p>已进 LOL 队伍 {partyCount} / {memberCount} 人</p>}
    </div>
  </div>
}
