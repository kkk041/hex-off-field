import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import assert from 'node:assert/strict'
const browser=await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true})
const page=await browser.newPage({viewport:{width:1280,height:850}})
const errors=[];page.on('pageerror',e=>errors.push(e.message))
try {
 let enabled=false, posted
 await page.route('**/api/admin/users/1?*',async route=>{const r=await route.fetch();const data=await r.json();assert.equal(data.healingCardAvailable,true);data.forceHealingCard=enabled;await route.fulfill({response:r,json:data})})
 await page.route('**/api/admin/users/1/healing-card',async route=>{posted=route.request().postDataJSON();enabled=posted.enabled;await route.fulfill({json:{enabled}})})
 await page.goto('http://127.0.0.1:5173/#admin')
 await page.locator('[name=username]').fill('admin');await page.locator('[name=password]').fill('12345678');await page.locator('button[type=submit]').click()
 await page.getByRole('button',{name:'账号管理',exact:true}).click()
 const row=page.locator('tr').filter({hasText:'admin'}).filter({hasText:'kkk'}).first()
 await row.getByRole('button',{name:'查看详情',exact:true}).click()
 const toggle=page.getByRole('switch',{name:'启动奶王'})
 await toggle.waitFor();assert.equal(await toggle.getAttribute('aria-checked'),'false')
 await toggle.click();await page.waitForFunction(()=>document.querySelector('[role=switch]')?.getAttribute('aria-checked')==='true')
 assert.equal(posted.enabled,true)
 await page.screenshot({path:'.impeccable/preview/healing-card-admin.png',fullPage:true})
 await toggle.click();await page.waitForFunction(()=>document.querySelector('[role=switch]')?.getAttribute('aria-checked')==='false')
 assert.equal(posted.enabled,false);assert.deepEqual(errors,[])
 console.log('admin toggle passed; requests mocked, actual flag unchanged')
} finally {await browser.close()}
