import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import assert from 'node:assert/strict'
const browser=await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true})
const page=await browser.newPage({viewport:{width:1440,height:1220}})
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
const game = await page.evaluate(async () => {
  const headers = { 'X-Bridge-Tab': sessionStorage.getItem('bridge-tab') }
  const state = await (await fetch('/api/state', { headers })).json()
  const latest = state.room.latestGame
  return (await fetch('/api/rooms/matches/' + latest.platformId + '/' + latest.gameId, { headers })).json()
})
await page.getByRole('button', { name: '孤立无援的计算详情', exact: true }).click()
await page.getByRole('button', { name: 'kkk的计算详情', exact: true }).click()
await page.getByRole('button', { name: '老B毛的计算详情', exact: true }).click()
await page.evaluate(game => {
  const format = value => Number(value).toLocaleString('zh-CN')
  const escape = text => String(text).replace(/[&<>\"]/g, character => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[character]))
  const comparison = game.settlement.cityComparison
  const solo = game.settlement.players.find(player => player.participantId === comparison.soloParticipantId)
  const team = game.settlement.players.filter(player => player.participantId !== comparison.soloParticipantId)
  const total = team.reduce((sum, player) => sum + player.preCityDamage, 0)
  const city = document.querySelector('.history-city-detail')
  city.classList.add('preview-city')
  city.innerHTML = `
    <div class="preview-city-result"><strong>孤立者胜出</strong><span>按海克斯结算后的伤害比较</span></div>
    <div class="preview-city-sides">
      <section><div><span>团队平均伤害</span><strong>${format(comparison.dormDamage)}</strong></div><p>${format(total)} ÷ ${team.length} 人</p></section>
      <section><div><span>孤立者 · ${escape(solo.nickname)}</span><strong>${format(comparison.soloDamage)}</strong></div><p>${format(solo.preCityDamage)} × 130%</p></section>
    </div>
    <details class="preview-members"><summary>查看成员伤害 <span>⌄</span></summary><div>${team.map(player => `<p><span>${escape(player.nickname)}</span><strong>${format(player.preCityDamage)}</strong></p>`).join('')}</div></details>`
  for (const name of ['kkk', '老B毛']) {
    const result = game.settlement.players.find(player => player.nickname === name)
    const section = document.querySelector('#calculation-' + result.participantId)
    const entry = section.closest('.settlement-entry')
    const badge = entry.querySelector('.hex-badge-emblem').outerHTML
    const cityIcon = document.querySelector('.history-city-heading > strong > svg').outerHTML
    const delta = result.preCityDamage - result.originalDamage
    const cityDelta = result.adjustedDamage - result.preCityDamage
    const own = name === 'kkk'
    section.classList.add('preview-calculation')
    section.innerHTML = `
      <details class="preview-effect" ${own ? 'open' : ''}>
        <summary><span class="preview-effect-icon">${badge}</span><strong>${escape(result.card.name)}</strong><span class="preview-effect-summary">${own ? '19 次击杀 · 加成 13.3%' : '首位数字翻倍 · 3 变为 6'}</span><b class="preview-positive">+${format(delta)}</b><span class="preview-chevron">⌄</span></summary>
        <div class="preview-evidence"><p>${own ? '69,629 × 19 × 0.7% ≈ 9,260' : '39,372 → 69,372'}<small>${own ? '加成向下取整' : '本次随机结果'}</small></p><div><span>海克斯结算后</span><strong>${format(result.preCityDamage)}</strong></div></div>
      </details>
      <details class="preview-effect">
        <summary><span class="preview-effect-icon">${cityIcon}</span><strong>孤立无援</strong><span class="preview-effect-summary">${own ? '团队成员 · 取四人平均伤害' : '孤立者 · 伤害增加 30%'}</span><b class="${cityDelta < 0 ? 'preview-negative' : 'preview-positive'}">${cityDelta < 0 ? '−' : '+'}${format(Math.abs(cityDelta))}</b><span class="preview-chevron">⌄</span></summary>
        <div class="preview-evidence"><p>${own ? format(total) + ' ÷ 4 ≈ ' + format(result.adjustedDamage) : format(result.preCityDamage) + ' × 130% ≈ ' + format(result.adjustedDamage)}<small>城邦结果四舍五入到整数</small></p><a href="#room-result-detail">查看城邦计算 ↑</a></div>
      </details>`
  }
}, game)
await page.addStyleTag({ content: `
:root[data-site-theme] .history-city-detail.preview-city { margin-top: 4px; padding: 12px 14px 6px; background: var(--site-inset); border-radius: 6px; }
.preview-city-result { display:flex; align-items:center; justify-content:space-between; gap:16px; margin-bottom:10px; }
.preview-city-result > strong { color:var(--gold, #f5d38b); font-size:13px; }
.preview-city-result > span { color:var(--muted); font-size:11px; }
.preview-city-sides { display:grid; grid-template-columns:1fr 1fr; gap:24px; }
.preview-city-sides > section + section { padding-left:24px; border-left:1px solid var(--line); }
.preview-city-sides section > div { display:flex; justify-content:space-between; align-items:baseline; }
.preview-city-sides span { color:var(--ink); font-size:12px; }
.preview-city-sides strong { color:var(--ink); font-size:22px; font-variant-numeric:tabular-nums; }
.preview-city-sides p { margin:3px 0 0; color:var(--muted); font-size:12px; }
.preview-members { margin-top:10px; border-top:1px solid var(--line); }
.preview-members > summary { list-style:none; display:flex; align-items:center; gap:8px; width:fit-content; padding:7px 0; font-size:11px; color:var(--muted); cursor:pointer; }
.preview-members > summary::-webkit-details-marker { display:none; }
.preview-members > div { display:grid; grid-template-columns:1fr 1fr; gap:6px 24px; }
.preview-members p { display:flex; justify-content:space-between; margin:0; font-size:12px; }
:root[data-site-theme] .settlement-calculation.preview-calculation { margin-top:8px; padding:0 10px; border:1px solid var(--line); border-radius:6px; background:var(--site-inset); font-size:12px; }
.preview-effect + .preview-effect { border-top:1px solid var(--line); }
.preview-effect > summary { display:grid; grid-template-columns:25px 110px minmax(0,1fr) 90px 14px; align-items:center; gap:10px; min-height:43px; list-style:none; cursor:pointer; }
.preview-effect > summary::-webkit-details-marker { display:none; }
.preview-effect summary > strong { color:var(--ink); font-size:12px; font-weight:600; }
.preview-effect-icon { display:grid; place-items:center; color:var(--gold,#f5d38b); }
.preview-effect-icon .hex-emblem { width:23px!important; height:23px!important; }
.preview-effect-icon > svg { width:16px; height:16px; }
.preview-effect-summary { color:var(--muted); font-size:12px; }
.preview-effect summary > b { text-align:right; font-size:15px; font-variant-numeric:tabular-nums; }
.preview-positive { color:#a5e6c4; }
.preview-negative { color:#ffadb0; }
.preview-chevron { text-align:center; color:var(--muted); }
.preview-effect[open] .preview-chevron { transform:rotate(180deg); }
.preview-evidence { display:flex; align-items:center; justify-content:space-between; gap:20px; margin:0 0 10px 35px; padding:9px 12px; border-radius:5px; background:rgb(7 19 31 / 38%); }
.preview-evidence > p { margin:0; color:var(--ink); font-size:13px; font-variant-numeric:tabular-nums; }
.preview-evidence small { display:block; margin-top:3px; font-size:11px; color:var(--muted); }
.preview-evidence > div { display:flex; gap:14px; align-items:baseline; }
.preview-evidence > div span { color:var(--muted); font-size:11px; }
.preview-evidence strong { color:var(--ink); font-size:16px; }
.preview-evidence a { color:var(--muted); font-size:12px; }
.settlement-seal-group:has(.preview-calculation) .settlement-seal-chains { opacity:.12; }
` })
await page.evaluate(() => document.fonts.ready)
await page.waitForTimeout(3500)
await page.evaluate(() => scrollTo(0,0))
const bounds = await page.locator('.room-studio-grid').boundingBox()
console.log(JSON.stringify({ bounds, errors }))
await page.screenshot({path:'design/settlement-detail-preview-20261216/current-ui-preview.png',fullPage:true})
await page.locator('.room-latest-result').screenshot({path:'design/settlement-detail-preview-20261216/current-ui-details.png'})
await browser.close()
