import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import fs from 'node:fs/promises'

// Render the actual DesktopShell in headless Edge. Only the Tauri transport is
// substituted with HTTP to the local backend; native collector is not exercised.
const browser = await chromium.launch({ executablePath: 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', headless: true })
const page = await browser.newPage({ viewport: { width: 1280, height: 850 }, reducedMotion: 'reduce' })
await page.addInitScript(() => {
  window.isTauri = true
  window.__TAURI_INTERNALS__ = {
    invoke: async (command, args) => {
      if (command === 'api_request') {
        const response = await fetch('/api' + args.path, {
          method: args.body == null ? 'GET' : 'POST',
          headers: { 'X-Bridge-Tab': args.tab, ...(args.body == null ? {} : { 'Content-Type': 'application/json' }) },
          ...(args.body == null ? {} : { body: args.body }),
        })
        return { status: response.status, body: await response.text() }
      }
      if (command === 'collector_status') return 'waitingForLol'
      if (command === 'collector_stop') return null
      throw new Error('Unimplemented preview command ' + command)
    },
  }
})
const errors = []
page.on('pageerror', error => errors.push(error.message))
await page.goto('http://127.0.0.1:5173/')
await page.locator('input[name=username]').fill(process.argv[2])
await page.locator('input[name=password]').fill(process.argv[3])
await page.locator('button[type=submit]').click()
await page.locator('.room-damage-summary li').first().waitFor({ timeout: 30000 })
await page.waitForTimeout(1000)
const checks = []
for (const [route, selector] of [['', '.room-recap'], ['cards', '.library-card'], ['history', '.room-history-game'], ['profile', '.profile-visuals'], ['admin', '.admin-shortcuts']]) {
  await page.locator(`.desktop-nav a[href='#${route}']`).click()
  await page.locator(selector).first().waitFor()
  await page.waitForTimeout(700)
  const name = 'desktop-' + (route || 'room')
  await page.screenshot({ path: `.impeccable/preview/${name}.png` })
  checks.push(await page.evaluate(name => ({ name, overflow: document.documentElement.scrollWidth > innerWidth, rail: !!document.querySelector('.desktop-rail') }), name))
}
console.log(JSON.stringify({ checks, errors }))
await fs.writeFile('.impeccable/preview/desktop-checks.json', JSON.stringify({ checks, errors }, null, 2))
await browser.close()
