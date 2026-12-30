import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import assert from 'node:assert/strict'

const browser = await chromium.launch({ executablePath: 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', headless: true })
try {
  for (const desktop of [true, false]) {
    const context = await browser.newContext({ viewport: { width: 1280, height: 820 } })
    const page = await context.newPage()
    const errors = []
    page.on('pageerror', error => errors.push(error.message))
    if (desktop) await page.addInitScript(() => {
      window.isTauri = true
      window.__TAURI_INTERNALS__ = { invoke: async (command, args) => {
        if (command === 'collector_status') return 'waitingForLol'
        if (command === 'collector_stop') return
        if (command === 'api_request') {
          const response = await fetch('/api' + args.path, {
            method: args.body == null ? 'GET' : 'POST',
            headers: { 'X-Bridge-Tab': args.tab, 'Content-Type': 'application/json' },
            ...(args.body == null ? {} : { body: args.body }),
          })
          return { status: response.status, body: await response.text() }
        }
        throw Error('Unexpected native call ' + command)
      } }
    })
    let scenario = 'saved'
    let storedDraftId
    let submitted
    await page.route('**/api/state', async route => {
      const response = await route.fetch()
      const state = await response.json()
      if (state.room?.draft) {
        storedDraftId = state.room.draft.id
        if (scenario !== 'saved') {
          state.room.draft.simulation = false
          state.room.draft.settled = scenario === 'settled'
          state.room.draft.prepared = false
          state.room.draft.options = []
          state.room.draft.locked = state.room.draft.participants
        }
      }
      await route.fulfill({ response, json: state })
    })
    await page.route('**/api/rooms/draft/start', async route => {
      submitted = route.request().postDataJSON()
      await route.fulfill({ status: 409, json: { message: '测试请求，未发牌。' } })
    })
    await page.goto('http://127.0.0.1:5173')
    await page.locator('[name=username]').fill('admin')
    await page.locator('[name=password]').fill('12345678')
    await page.locator('button[type=submit]').click()
    await page.locator('.settlement-entry').first().waitFor()
    await page.evaluate(() => document.fonts.ready)
    await page.evaluate(() => fetch('/api/state', { headers: { 'X-Bridge-Tab': sessionStorage.getItem('bridge-tab') } }))
    assert.equal(await page.locator('.room-round-city').count(), 0, 'saved simulation is hidden')
    await page.getByLabel('房间更多操作').click()
    assert.equal(await page.getByRole('button', { name: '模拟选牌' }).count(), 0)
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: '手动发牌' }).click()
    await page.getByText('测试请求，未发牌。', { exact: true }).first().waitFor()
    assert.equal(submitted.previousRoundId, storedDraftId)
    assert.equal(submitted.manual, true)
    assert.notEqual(submitted.simulation, true)

    scenario = 'active'
    await page.reload()
    await page.locator('.settlement-entry').first().waitFor()
    await page.locator('.room-round-city[aria-label="本局城邦"]').waitFor()
    const team = await page.locator('.room-team-card').boundingBox()
    const summary = await page.evaluate(() => {
      const rows = [...document.querySelectorAll('.settlement-entry')]
      return { count: rows.length, bottom: Math.max(...rows.map(row => row.getBoundingClientRect().bottom)), height: innerHeight, scrollHeight: document.documentElement.scrollHeight }
    })
    assert.equal(summary.count, 5)
    const padding = await page.locator('.settlement-entry').first().evaluate(el => getComputedStyle(el).paddingTop)
    assert.equal(padding, desktop ? '6px' : '13px')
    if (desktop) {
      assert(summary.bottom < summary.height, JSON.stringify(summary))
      assert(summary.scrollHeight <= summary.height, JSON.stringify(summary))
      // Removing only the new CSS must leave the room header geometry unchanged.
      const originalCss = await page.locator('style[data-vite-dev-id$="/room-results.css"]').evaluate(style => {
        const css = style.textContent
        style.textContent = ''
        return css
      })
      assert.deepEqual(await page.locator('.room-team-card').boundingBox(), team)
      await page.locator('style[data-vite-dev-id$="/room-results.css"]').evaluate((style, css) => { style.textContent = css }, originalCss)
    }
    await page.screenshot({ path: `.impeccable/preview/room-compact-${desktop ? 'desktop' : 'web'}.png`, fullPage: true })
    const detail = page.locator('.settlement-entry .settlement-detail-button').first()
    await detail.click()
    await page.locator('.settlement-calculation').waitFor()
    const steps = page.locator('.settlement-calculation .settlement-step')
    assert.equal(await steps.count(), 2)
    assert.equal(await steps.locator('[open]').count(), 0)
    await steps.first().locator('summary').click()
    assert((await steps.first().innerText()).includes('9,260'))
    assert.equal(await page.locator('.settlement-seal-chains').evaluate(el => getComputedStyle(el).opacity), '0.12')
    await steps.last().locator('summary').click()
    await page.getByRole('button', { name: '查看城邦计算 ↑', exact: true }).click()
    await page.locator('.history-city-detail:not([hidden])').waitFor()
    await page.locator('.city-members-detail > summary').click()
    assert.equal(await page.locator('.city-members-detail dl > div').count(), 4)
    await page.locator('.city-members-detail > summary').click()
    await page.setViewportSize({ width: 1440, height: 1150 })
    await page.evaluate(() => scrollTo(0, 0))
    await page.screenshot({ path: `.impeccable/preview/settlement-details-${desktop ? 'desktop' : 'web'}.png`, fullPage: true })
    await page.getByRole('button', { name: '孤立无援的计算详情', exact: true }).click()
    await page.locator('.settlement-entry').last().scrollIntoViewIfNeeded()
    assert(await page.locator('.settlement-entry').last().isVisible())
    await detail.click()
    await page.getByRole('button', { name: '孤立无援的计算详情', exact: true }).click()
    await page.locator('.history-city-detail:not([hidden])').waitFor()
    await page.getByRole('button', { name: '孤立无援的计算详情', exact: true }).click()
    await page.getByRole('button', { name: '原始战绩', exact: true }).click()
    await page.locator('.match-view-panel.is-active .history-team').first().waitFor()
    await page.getByRole('button', { name: '图表', exact: true }).click()
    await page.locator('.match-view-panel.is-active .history-team').first().waitFor({ state: 'detached' })
    assert.equal(await page.getByRole('button', { name: '图表', exact: true }).getAttribute('aria-pressed'), 'true')
    await page.getByRole('button', { name: '海克斯结算', exact: true }).click()
    await page.getByRole('button', { name: '数据表', exact: true }).click()
    for (const width of [1440, 1280, 1100, 900, 390]) {
      await page.setViewportSize({ width, height: 820 })
      assert(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), 'horizontal overflow ' + width)
    }
    scenario = 'settled'
    await page.reload()
    await page.locator('.settlement-entry').first().waitFor()
    assert.equal(await page.locator('.room-round-city').count(), 0, 'settled city only appears in match results')
    assert.equal(errors.length, 0, errors.join('\n'))
    console.log(JSON.stringify({ desktop, summary, team, tests: 'city states, no simulation entry, manual payload, summary fit, details, views, widths' }))
    await context.close()
  }
} finally {
  await browser.close()
}




