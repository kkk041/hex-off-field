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
await page.waitForTimeout(600)
const selectors=['.room-studio','.room-team-card','.room-journey','.room-session-layout','.room-latest-result','.room-detail-heading','.match-view-toolbar','.history-city-result','.settlement-ranking','.settlement-seal-group','.settlement-seal-heading','.settlement-entry','.settlement-entry-summary','.settlement-person','.settlement-equation','.hex-card-badge','.hex-city-role']
console.log(JSON.stringify(await page.evaluate(selectors=>({viewport:[innerWidth,innerHeight],document:[document.documentElement.scrollWidth,document.documentElement.scrollHeight],elements:selectors.map(s=>{const el=document.querySelector(s);if(!el)return {s};const r=el.getBoundingClientRect(),c=getComputedStyle(el);return {s,x:r.x,y:r.y,w:r.width,h:r.height,p:c.padding,m:c.margin,gap:c.gap,font:c.fontSize}})}),selectors),null,2))
await page.screenshot({path:'.impeccable/preview/desktop-room-height-before.png',fullPage:true})
const state = await page.evaluate(async()=>{const r=await fetch('/api/state',{headers:{'X-Bridge-Tab':sessionStorage.getItem('bridge-tab')}});return r.json()})
console.log(JSON.stringify({draft:state.room?.draft && {id:state.room.draft.id,city:state.room.draft.city,settled:state.room.draft.settled,simulation:state.room.draft.simulation,prepared:state.room.draft.prepared,locked:state.room.draft.locked,participants:state.room.draft.participants},gameflow:state.room?.gameflow?.phase,latestGame:state.room?.latestGame},null,2))
await browser.close()

