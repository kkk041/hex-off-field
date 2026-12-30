import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import assert from 'node:assert/strict'
const browser=await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true})
const page=await browser.newPage({viewport:{width:1280,height:820}})
const errors=[]
page.on('pageerror',e=>errors.push(e.message))
// Exercise the desktop React shell while keeping native collector calls simulated.
await page.addInitScript(()=>{window.isTauri=true;window.__TAURI_INTERNALS__={invoke:async(cmd,args)=>{
 if(cmd==='collector_status')return 'waitingForLol'
 if(cmd==='collector_stop')return
 if(cmd==='api_request'){
 const r=await fetch('/api'+args.path,{method:args.body==null?'GET':'POST',headers:{'X-Bridge-Tab':args.tab,'Content-Type':'application/json'},...(args.body==null?{}:{body:args.body})})
 return {status:r.status,body:await r.text()}
 }
 throw Error('Unexpected native command '+cmd)
}}})
await page.goto('http://127.0.0.1:5173')
await page.locator('[name=username]').fill('admin')
await page.locator('[name=password]').fill('12345678')
await page.locator('button[type=submit]').click()
await page.locator('.desktop-rail').waitFor()
await page.locator('.settlement-entry').first().waitFor()
let scenario = 'chaos'
await page.route('**/api/rooms/matches/*/*', async route => {
  const response = await route.fetch()
  const game = await response.json()
  game.settlement.city = scenario
  game.settlement.cityComparison = null
  game.canReview = true
  game.settlement.players.forEach((row, index) => {
    row.preCityDamage = row.originalDamage
    row.adjustedDamage = row.originalDamage
    row.teamEffects = []
    row.reason = '测试样例的结算依据，未写入实际战绩。'
    row.cityAdjustment = {
      heartsteel: { kind: 'heartsteel', equipped: index % 2 === 0 },
      chaos: { kind: 'chaos', kills: 20, deaths: 15, gainPercent: 60, lossPercent: 45, percent: 15 },
      perfectFarewell: { kind: 'perfectFarewell', previousGames: 3, previousDamage: 120000 },
      totalMadness: { kind: 'totalMadness', reversedDigits: String(row.originalDamage).split('').reverse().join('') },
      quickRefine: { kind: 'quickRefineUnavailable' },
    }[scenario]
    if (index === 0) row.card = null
    if (index === 1) {
      row.card = { id: 'test-scars', name: '肉身成圣', rule: { kind: 'milestone', variant: 'scars' }, effect: '按承受伤害的 80% 结算。' }
      row.preCityDamage = 72000
    }
    if (index === 2) {
      row.appliedCard = { id: 'test-random', name: '稳定发挥', rule: { kind: 'boost', condition: 'always', rate: .09 }, effect: '伤害加 9%。' }
      row.teamEffects = ['队友互动扣除 1,000 伤害。']
    }
    if (index === 3) {
      row.manualReview = 'pending'
      row.damagePrediction = { expected: 40000, lower: 35000, upper: 45000 }
    }
    if (index === 4) {
      row.cardDisabled = true
      row.excludedFromRanking = true
      row.postGame = { rewardAccess: 'restored', extraPenalty: true, notes: ['测试赛后状态'] }
    }
  })
  await route.fulfill({ response, json: game })
})
for (const city of ['chaos', 'heartsteel', 'totalMadness', 'perfectFarewell', 'quickRefine']) {
  scenario = city
  await page.setViewportSize({ width: 1280, height: 820 })
  await page.reload()
  await page.locator('.settlement-entry').first().waitFor()
  for (const button of await page.locator('.settlement-entry .settlement-detail-button').all()) await button.click()
  for (const summary of await page.locator('.settlement-step > summary').all()) await summary.click()
  await page.locator('.history-city-heading button').click()
  for (const summary of await page.locator('.city-player-changes summary').all()) await summary.click()
  assert.equal(await page.getByRole('button', { name: '确认达标', exact: true }).count(), 1)
  const text = await page.locator('.room-latest-result').innerText()
  assert(!/NaN|undefined/.test(text), city)
  assert.equal(await page.locator('.settlement-step').count(), city === 'perfectFarewell' ? 5 : 10)
  await page.setViewportSize({ width: 390, height: 844 })
  assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'overflow ' + city)
  assert.equal(errors.length, 0, errors.join('\n'))
  console.log(city + ' passed: null card, replacement, random card, interaction, manual confirmation, ranking state, mobile layout')
}
await browser.close()
