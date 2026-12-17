export function roomAccountMessage(member) {
  const account = member.riotId ? `「${member.riotId}」` : '所选账号'
  switch (member.identityIssue) {
    case 'missing': return '还没有选择游戏账号，请到个人中心添加并选用。'
    case 'duplicate': return '尝试选用的游戏账号与房间队友重复，请本人到个人中心重新选择。'
    case 'notFound': return `填写的${account}没有查到，请检查昵称和标签，或选择其他账号。`
    case 'clientMismatch': return `选择的${account}与该成员电脑登录的 LOL 账号不同，请本人确认后切换。`
    case 'notInParty': return `选择的${account}不在当前 LOL 队伍里，请确认是否选错账号，或还没加入队伍。`
    case 'unconfirmed': return `已选用${account}，还没核对到游戏身份，等房间采集器连接 LOL 后会自动核对。`
    default: return null
  }
}
