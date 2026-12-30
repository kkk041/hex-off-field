import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
const browser=await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true});
const page=await browser.newPage({viewport:{width:1440,height:900}});page.on('pageerror',e=>console.log('ERROR',e.message));
await page.goto('http://127.0.0.1:5173');await page.locator('[name=username]').fill('admin');await page.locator('[name=password]').fill('12345678');await page.locator('button[type=submit]').click();await page.locator('#room-result-detail').waitFor();await page.waitForTimeout(700);
await page.screenshot({path:'.impeccable/preview/room-current.png'});console.log(await page.locator('.room-member-menu').count());
await browser.close();
