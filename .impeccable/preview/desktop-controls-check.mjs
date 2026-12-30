import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import assert from 'node:assert/strict'
const browser=await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true})
const page=await browser.newPage({viewport:{width:1440,height:900}})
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
await page.screenshot({path:'.impeccable/preview/ios-desktop-room.png'})
await page.getByRole('button',{name:'打开好友抽屉'}).click()
await page.getByRole('button',{name:'添加好友',exact:true}).first().click()
await page.getByRole('button',{name:'查找',exact:true}).click()
await page.getByText('先输入朋友的网站昵称或好友 ID。',{exact:true}).waitFor()
assert.equal(await page.locator('.social-add-form > button').evaluate(e=>getComputedStyle(e).borderRadius),'10px')
await page.screenshot({path:'.impeccable/preview/ios-desktop-friends.png'})
await page.keyboard.press('Escape')
await page.locator('.friends-drawer').waitFor({state:'detached'})
for(const width of [1440,1100,900]){
 await page.setViewportSize({width,height:900})
 assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'desktop overflow '+width)
}
assert.equal(errors.length,0,errors.join('\n'))
console.log('Desktop React shell, shared controls, validation, drawer and widths passed. Native calls simulated.')
await browser.close()
