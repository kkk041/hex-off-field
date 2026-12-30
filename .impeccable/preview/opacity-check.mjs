import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
const browser=await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true});
const page=await browser.newPage({viewport:{width:1440,height:900}});
await page.goto('http://127.0.0.1:5173');
await page.locator('[name=username]').fill('admin');await page.locator('[name=password]').fill('12345678');await page.locator('button[type=submit]').click();await page.locator('.room-recap').waitFor();
await page.locator('.site-appearance-quick summary').click();
for(const v of ['0','50','100']) {await page.getByRole('slider',{name:'页面透明度'}).fill(v);await page.waitForTimeout(150);for(const [route,selector] of [['','.room-team-card'],['cards','.library-card'],['history','.room-history-detail'],['profile','.profile-card'],['admin','.admin-shortcuts']]) {await page.goto('http://127.0.0.1:5173/#'+route);await page.waitForTimeout(500);console.log(v,route,await page.evaluate(sel=>{const e=document.querySelector(sel)||document.querySelector('main');return {background:getComputedStyle(e).backgroundColor,blur:getComputedStyle(e).backdropFilter,glass:getComputedStyle(e).getPropertyValue('--site-glass')};},selector));if(v==='100')await page.screenshot({path:'.impeccable/preview/opacity-before-'+(route||'room')+'.png'});}}
await browser.close();
