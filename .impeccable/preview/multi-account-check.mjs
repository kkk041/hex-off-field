import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import assert from 'node:assert/strict'
const browser = await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true})
try {
 for (const desktop of [false,true]) {
  const page = await browser.newPage({viewport:{width:1280,height:850}})
  const errors=[]
  page.on('pageerror',error=>errors.push(error.message))
  if (desktop) await page.addInitScript(()=>{window.isTauri=true;window.__TAURI_INTERNALS__={invoke:async(cmd,args)=>{
   if(cmd==='collector_status')return 'waitingForLol'
   if(cmd==='collector_stop')return
   if(cmd==='api_request') { const response=await fetch('/api'+args.path,{method:args.body==null?'GET':'POST',headers:{'X-Bridge-Tab':args.tab,'Content-Type':'application/json'},...(args.body==null?{}:{body:args.body})});return {status:response.status,body:await response.text()} }
   throw Error(cmd)
  }}})
  let saved, selected=101, addRequest, conflict=true
  const decorate=state=>{if(state.user){saved=structuredClone(state);state.user.gameAccounts=[{id:101,riotId:'香菜多冰#31002',active:selected===101},{id:102,riotId:'备用账号#CN1',active:selected===102}]}return state}
  await page.route('**/api/state',async route=>{const response=await route.fetch();await route.fulfill({response,json:decorate(await response.json())})})
  await page.route('**/api/profile/game-account',async route=>{
   if(conflict) {
    await route.fulfill({status:409,json:{message:'房间里已有队友使用这个游戏账号，请到个人中心选择其他账号。',code:'ROOM_GAME_ACCOUNT_CONFLICT'}})
    conflict=false
   } else {
    selected=route.request().postDataJSON().accountId
    await route.fulfill({json:decorate(structuredClone(saved))})
   }
  })
  await page.route('**/api/profile/riot-id',async route=>{addRequest=route.request().postDataJSON();const state=decorate(structuredClone(saved));state.user.pendingRiotId=addRequest.riotId;await route.fulfill({json:state})})
  await page.goto('http://127.0.0.1:5173/#profile')
  await page.locator('[name=username]').fill('admin');await page.locator('[name=password]').fill('12345678');await page.locator('button[type=submit]').click()
  await page.locator('.profile-game-account').nth(1).waitFor()
  assert.equal(await page.locator('.profile-game-account[aria-pressed=true]').count(),1)
  await page.getByRole('button',{name:'添加账号'}).click()
  await page.locator('[name=riotId]').fill('新游戏账号#CN1')
  await page.getByRole('button',{name:'添加绑定',exact:true}).click()
  await page.getByText('正在验证 新游戏账号#CN1。',{exact:false}).waitFor()
  assert.equal(addRequest.riotId,'新游戏账号#CN1')
  await page.locator('.profile-game-account').nth(1).click()
  await page.getByRole('dialog',{name:'游戏账号重复了'}).waitFor()
  await page.getByRole('button',{name:'去个人中心',exact:true}).click()
  assert.equal(await page.getByRole('dialog',{name:'游戏账号重复了'}).count(),0)
  await page.locator('.profile-game-account').nth(1).click()
  await page.waitForFunction(()=>document.querySelectorAll('.profile-game-account')[1]?.getAttribute('aria-pressed')==='true')
  assert.equal(await page.locator('.profile-game-account[aria-pressed=true]').count(),1)
  await page.screenshot({path:`.impeccable/preview/multi-account-${desktop?'desktop':'web'}.png`,fullPage:true})
  for (const width of [1280,390]) { await page.setViewportSize({width,height:850});assert.ok(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth+1)) }
  assert.deepEqual(errors,[])
  console.log(desktop?'desktop profile passed':'web profile passed')
  await page.close()
 }
} finally {await browser.close()}
