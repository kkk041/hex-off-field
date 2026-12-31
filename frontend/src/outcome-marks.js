import { cityNumber } from './city-outcomes.js'

// Older matches store interactions as sentences. Only display values explicitly recorded.
const formats = [
  [/^领取(.+)的红包，获得 (\d+) 伤害。$/, 'receive', (name, n) => [name, n]],
  [/^(\d+)人领取红包，增加(\d+)伤害。$/, 'send', (count, n) => [count + '人领', n]],
  [/^强者的余温：赠予(.+) (\d+)，本人扣除相同分数$/, 'give', (name, n) => ['赠给 ' + name, -n]],
  [/^强者的余温：收到(.+) (\d+)$/, 'take', (name, n) => ['来自 ' + name, n]],
  [/^梁上君子 · 从(.+)取得 (\d+) 伤害$/, 'take', (name, n) => ['取自 ' + name, n]],
  [/^梁上君子 · 被(.+)取走 (\d+) 伤害$/, 'give', (name, n) => [name + ' 取走', -n]],
  [/^从当时第一名(.+)转来 (\d+) 伤害。$/, 'take', (name, n) => ['来自 ' + name, n]],
  [/^电视机 · 向(.+)转出 (\d+) 伤害。$/, 'give', (name, n) => ['转给 ' + name, -n]],
  [/^血浓于水：与(.+)交换。.*实际净变化 ([+-]\d+)。$/, 'swap', (name, n) => [name, n]],
  [/^(自爆|俯冲轰炸)：来自(.+)，扣除原伤\d+%＝(\d+)$/, 'bomb', (card, name, n) => [card + ' · ' + name, -n]],
  [/^(自爆|俯冲轰炸)：(.+)扣除原伤\d+%＝(\d+)$/, 'target', (_, name, n) => [name + ' 被扣', -n]],
  [/^榜首威压：被榜首扣除(\d+)（.*）$/, 'crown', n => ['榜首威压', -n]],
  [/^榜首威压：(.+)扣除(\d+)$/, 'target', (name, n) => [name + ' 被扣', -n]],
  [/^高利贷归还 .*实扣 (\d+)。$/, 'loan', n => ['还款', -n]],
  [/^尾数通缉：北京时间开局日期 .*，目标尾数 (\d)；(.+)失去本局奖励资格。$/, 'target', (digit, names) => ['尾数 ' + digit + ' → ' + names]],
  [/^尾数通缉：北京时间开局日期 .*，目标尾数 (\d)；无人失去奖励资格。$/, 'target', digit => ['尾数 ' + digit + ' · 未命中']],
  [/^尾数通缉：尾数命中，但本局伤害最低/, 'shield', () => ['垫底豁免']],
  [/^擂台邀约：(.+) \d+ 对比 (.+) \d+，(.+)承担一次约定的额外惩罚。$/, 'duel', (a, b, loser) => [a + ' vs ' + b + ' · ' + loser + ' 负']],
  [/^擂台邀约：(.+) \d+ 对比 (.+) \d+，平局/, 'duel', (a, b) => [a + ' vs ' + b + ' · 平']],
  [/^讨伐失败 · .*扣除 (\d+) 伤害。$/, 'duel', n => ['讨伐失败', -n]],
  [/^讨伐成功 · \d+ 比 (.+) 的 \d+ 高/, 'duel', name => ['战胜 ' + name]],
  [/^(.+) · (.+)取平均（.*双方结算伤害均为 (\d+)。$/, 'link', (_, names, n) => [names + ' · 均分 ' + cityNumber(Number(n))]],
  [/^预言(.+)原伤第一，(成功|失败)，自身([+-]\d+)%。$/, 'target', (name, state, n) => [name + ' · 预言' + state, n, '%']],
  [/^接头人是.+，助攻 (.+) \/ (.+)，(双方加15%|未达成)。$/, 'link', (a, b, status) => ['助攻 ' + a + ' / ' + b, status === '未达成' ? 0 : 15, '%']],
  [/^收到 (\d+) 次指定，增加 (\d+)%。$/, 'target', (count, n) => ['指定 ×' + count, n, '%']],
  [/^清算成功 (\d+) 人，加 (\d+)%。$/, 'duel', (count, n) => ['清算 ×' + count, n, '%']],
  [/^天子(.+)击杀(\d+)次，增伤([\d.]+)%。$/, 'crown', (name, kills, n) => [name + ' · ' + kills + '杀', n, '%']],
  [/^与(.+)比较原伤，篡位(成功|失败)，加(\d+)%。$/, 'crown', (name, status, n) => ['篡位' + status + ' · ' + name, n, '%']],
  [/^(.+)达成增幅 (\d+)%。$/, 'target', (name, n) => [name, n, '%']],
  [/^臣子烙印 · (.+)遵旨，.*增加 (\d+) 伤害。$/, 'crown', (name, n) => [name + ' 遵旨', n]],
  [/^臣子烙印 · (.+)被判为反贼，.*扣除 (\d+) 伤害。$/, 'crown', (name, n) => [name + ' 反贼', -n]],
  [/^拥护(.+)，(阵营获胜，加12%|两方平局|阵营落败)。$/, 'flag', (name, status) => [name + ' · ' + status.split('，')[0], status.startsWith('阵营获胜') ? 12 : 0, '%']],
  [/^独吞者(.+)；宝藏(.+)。本次([+-]\d+)伤害。/, 'treasure', (names, status, n) => [status === '沉入大海' ? '宝藏沉海' : names === '无人' ? '平分宝藏' : names + ' 独吞', n]],
]

export function outcomeMarks(outcome, teamEffects = [], nickname) {
  const city = outcome?.story?.cityResult
  const transfer = outcome?.story?.shuffleTransfer
  const notes = [...(outcome?.notes ?? []), ...teamEffects]
  const marks = []
  for (const note of notes) {
    if (!note || note === city?.summary || (transfer && /所有人的海克斯已向|换牌已生效：/.test(note))) continue
    if (note.startsWith('尾数通缉：最终伤害') && outcome?.rewardAccess === 'blocked') continue
    if (note.startsWith('败者同时为本局最低') && outcome?.rewardAccess) continue
    if (note.startsWith('自爆：随机选中') && teamEffects.some(text => text.startsWith('自爆：' + note.slice(7) + '扣除原伤'))) continue
    const move = note.match(/^(.+)实际转移 (\d+) 伤害。$/)
    if (move && nickname) {
      const [route, n] = move.slice(1)
      const from = route.startsWith(nickname + '向')
      const to = route.endsWith('向' + nickname)
      if (from !== to) {
        marks.push(from ? { kind:'give', label:'转给 ' + route.slice(nickname.length + 1), amount:-n, note }
          : { kind:'take', label:'来自 ' + route.slice(0, -nickname.length - 1), amount:Number(n), note })
        continue
      }
    }
    let mark
    for (const [pattern, kind, read] of formats) {
      const match = pattern.exec(note)
      if (!match) continue
      const [label, value, unit] = read(...match.slice(1))
      mark = { kind, label, amount: value == null ? null : Number(value), unit, note }
      break
    }
    if (!mark) {
      const first = note.split(/[，。；]/)[0]
      mark = { kind:'note', label:first.length > 16 ? first.slice(0, 15) + '…' : first, note }
    }
    marks.push(mark)
  }
  if (outcome?.lateBonus) marks.push({ kind:'crown', label:'再次夺冠', amount:outcome.lateBonus, note:'天子再次夺冠' })
  return marks
}
