import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import fs from 'node:fs/promises'

const browser = await chromium.launch({ executablePath: 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', headless: true })
const page = await browser.newPage({ viewport: { width: 1440, height: 900 }, reducedMotion: 'reduce' })
const errors = []
page.on('pageerror', error => errors.push(error.message))
await page.goto('http://127.0.0.1:5173/')
await page.locator('input[name=username]').fill(process.argv[2])
await page.locator('input[name=password]').fill(process.argv[3])
await page.locator('button[type=submit]').click()
await page.locator('.room-recap').waitFor({ timeout: 30000 })
await page.locator('.room-damage-summary li').first().waitFor()
await page.waitForTimeout(1500)
await page.screenshot({ path: '.impeccable/preview/room.png' })
const checks = []
async function inspect(name) {
  checks.push(await page.evaluate(name => ({ name, overflow: document.documentElement.scrollWidth > innerWidth, title: document.querySelector('main h1')?.textContent, columns: getComputedStyle(document.querySelector('.library-grid') ?? document.querySelector('main')).gridTemplateColumns }), name))
  await page.screenshot({ path: `.impeccable/preview/${name}.png` })
}
await inspect('room')
await page.locator('.room-leave-button').click()
await page.getByRole('heading', { name: '确定离开房间？' }).waitFor()
await page.locator('.room-leave-dialog[open]').getByRole('button', { name: '取消', exact: true }).click()
await page.locator('.room-round-city summary').click()
await page.locator('.room-round-city summary').click()
for (const [route, selector] of [['cards', '.library-card'], ['history', '.room-history-game'], ['profile', '.profile-visuals'], ['admin', '.admin-shortcuts']]) {
  await page.locator(`.site-nav a[href='#${route}']`).click()
  await page.locator(selector).first().waitFor()
  await page.waitForTimeout(700)
  await inspect(route)
  if (route === 'cards') {
    await page.locator('.library-card').nth(1).click()
    if (await page.locator('.library-card[aria-pressed=true]').count() !== 1) throw new Error('Card selection failed')
  }
  if (route === 'profile') {
    await page.getByRole('button', { name: '青瓷', exact: true }).click()
    if (await page.locator('html').getAttribute('data-site-theme') !== 'cyan') throw new Error('Theme change failed')
    await page.getByRole('button', { name: '玄金', exact: true }).click()
    await page.getByRole('button', { name: '云海长桥', exact: true }).click()
    if (await page.locator('html').getAttribute('data-site-background') !== 'causeway') throw new Error('Background change failed')
    await page.getByRole('button', { name: '雪岭云岚', exact: true }).click()
  }
}
await page.locator('.site-nav a[href="#"]').click()
await page.locator('.room-recap').waitFor()
await inspect('room-after-navigation')
await page.setViewportSize({ width: 390, height: 844 })
await inspect('mobile-room')
await page.locator('.site-nav a[href="#cards"]').click()
await page.locator('.library-card').first().waitFor()
await inspect('mobile-cards')
await fs.writeFile('.impeccable/preview/checks.json', JSON.stringify({ checks, errors }, null, 2))
console.log(JSON.stringify({ checks, errors }))
await browser.close()
