import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import assert from 'node:assert/strict'
const browser=await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true})
const page=await browser.newPage({viewport:{width:1440,height:900}})
const errors=[]
page.on('pageerror',e=>errors.push(e.message))
await page.goto('http://127.0.0.1:5173')
await page.locator('[name=username]').fill('admin')
await page.locator('[name=password]').fill('12345678')
await page.locator('button[type=submit]').click()
await page.locator('.settlement-entry').first().waitFor()
await page.goto('http://127.0.0.1:5173/#admin')
await page.locator('.admin-metrics').waitFor()
for(const width of [1440,1100,700,390]){
 await page.setViewportSize({width,height:900})
 assert(await page.locator('.admin-tabs').evaluate(e=>e.scrollWidth<=e.clientWidth),'nav overflow '+width)
 assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth),'page overflow '+width)
 for(const button of await page.locator('.admin-tabs button').all())await button.isVisible().then(x=>assert(x))
 await page.screenshot({path:'.impeccable/preview/admin-navigation-'+width+'.png'})
}
await page.setViewportSize({width:1440,height:900})
for(const name of ['海克斯库','城邦管理','选牌分析','账号管理','对局记录','操作日志','总览']){
 await page.getByRole('navigation',{name:'后台模块'}).getByRole('button',{name,exact:true}).click()
 assert.equal(await page.getByRole('navigation',{name:'后台模块'}).getByRole('button',{name,exact:true}).getAttribute('aria-pressed'),'true')
}
assert.deepEqual(errors,[])
console.log('Admin navigation all 7 sections, 1440/1100/700/390 widths, no overflow or page errors.')
await browser.close()
