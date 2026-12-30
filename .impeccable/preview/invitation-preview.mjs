import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
const browser=await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true})
const page=await browser.newPage({viewport:{width:1440,height:900},deviceScaleFactor:1.5})
let show=false
await page.route('**/api/state',async route=>{
 const r=await route.fetch();const state=await r.json()
 if(show&&state.user){state.room=null;state.roomInvitations=[{id:900001,senderName:'布鲁斯',roomCode:'HX5201',memberCount:3,expiresAt:Date.now()+300000}]}
 await route.fulfill({response:r,json:state})
})
await page.goto('http://127.0.0.1:5173')
await page.locator('[name=username]').fill('admin')
await page.locator('[name=password]').fill('12345678')
await page.locator('button[type=submit]').click()
await page.locator('.settlement-entry').first().waitFor()
show=true
await page.goto('http://127.0.0.1:5173/#profile')
await page.locator('.room-invitations').waitFor()
await page.screenshot({path:'.impeccable/preview/room-invitation-collapsed.png'})
await page.locator('.room-invitations summary').click()
await page.getByRole('button',{name:'接受邀请',exact:true}).waitFor()
await page.screenshot({path:'.impeccable/preview/room-invitation-expanded.png'})
await page.locator('.room-invitations').screenshot({path:'.impeccable/preview/room-invitation-closeup.png'})
console.log('Simulated incoming invitation captured. No invitation was sent or accepted, no room membership changed.')
await browser.close()
