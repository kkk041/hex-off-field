import Avatar from './Avatar.jsx'
import PickAnalytics from './PickAnalytics.jsx'

export default function Profile({ user, openSettings }) {
  return <main id="main" className="frame profile-page"><header className="profile-heading"><div className="profile-person"><Avatar person={user} /><div><span className="pick-kicker">HexOffField / 个人中心</span><h1>{user.nickname} 的海克斯档案</h1><p>{user.riotId ?? '尚未绑定 LOL 账号'}{user.pendingRiotId && ` · 待验证：${user.pendingRiotId}`}</p></div></div><button className="button secondary" onClick={openSettings}>管理游戏账号</button></header><PickAnalytics /></main>
}
