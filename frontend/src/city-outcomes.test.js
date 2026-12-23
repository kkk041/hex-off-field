import test from 'node:test'
import assert from 'node:assert/strict'
import { cityOutcomeHeadline } from './city-outcomes.js'
test('treasury explains relief and either zero shortfall without using old rank or percentage labels', () => {
  const relief = { kind: 'treasury', goldGap: 4500, damageGap: 1200, prize: 1200 }
  assert.equal(cityOutcomeHeadline(relief), '国库补助 +1,200')
  assert.equal(cityOutcomeHeadline({ ...relief, damageGap: 0, prize: 0 }), '伤害已达均值 · 无补助')
  assert.equal(cityOutcomeHeadline({ ...relief, goldGap: 0, prize: 0 }), '金币已达均值 · 无补助')
  assert.equal(cityOutcomeHeadline({ kind: 'treasury', complete: false }), '条件或数据不足 · 本局不加不扣')
})

test('city summaries distinguish no change, penalties, incomplete data and tied prizes',()=>{
 assert.equal(cityOutcomeHeadline({kind:'emperor',role:'emperor',percent:-5}),'皇帝 · -5%')
 assert.equal(cityOutcomeHeadline({kind:'emperor',role:'challenger',percent:0}),'挑战者 · 0%')
 assert.equal(cityOutcomeHeadline({kind:'treasury',percent:0,prize:2000}),'国库 0% · 首富 +2,000')
 assert.equal(cityOutcomeHeadline({kind:'treasury',rank:2,tied:2,prize:4200}),'金币并列第2名 · +4,200')
 assert.equal(cityOutcomeHeadline({kind:'deathBook',task:'参与一血和一塔',success:true,percent:18}),'参与一血和一塔 · +18%')
 assert.equal(cityOutcomeHeadline({kind:'tournament',change:1334}),'比赛奖励 +1,334')
 assert.equal(cityOutcomeHeadline({kind:'banquet',complete:false}),'条件或数据不足 · 本局不加不扣')
 assert.equal(cityOutcomeHeadline({kind:'banquet',cups:[{wine:'美酒'},{wine:'毒酒'}],percent:4}),'美酒 + 毒酒 · +4%')
})
