import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
import { writeFile } from 'node:fs/promises'

const browser = await chromium.launch({ executablePath: 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', headless: true })
const page = await browser.newPage({ viewport: { width: 1440, height: 900 } })
page.setDefaultTimeout(10000)
const checks = [], errors = []
page.on('pageerror', error => errors.push(error.message))
async function check(name, task) {
  try { await task(); checks.push({ name, ok: true }) }
  catch (error) { checks.push({ name, ok: false, error: error.message }) }
}
function assert(value, message) { if (!value) throw new Error(message) }
async function capture(name) { await page.screenshot({ path: `.impeccable/preview/verified-${name}.png` }) }
async function route(hash, selector) {
  await page.keyboard.press('Escape')
  await page.goto('http://127.0.0.1:5173/#' + hash)
  await page.locator(selector).first().waitFor()
  await page.waitForTimeout(300)
}
await page.goto('http://127.0.0.1:5173')
await page.locator('[name=username]').fill('admin')
await page.locator('[name=password]').fill('12345678')
await page.locator('button[type=submit]').click()
await page.locator('#room-result-detail').waitFor()

await check('房间精简与同步图标', async () => {
  assert(await page.locator('.room-recap,.room-loadout-strip').count() === 0, '旧摘要还在')
  await page.locator('.room-collector-indicator button').hover()
  assert(await page.locator('.room-collector-tooltip').isVisible(), '状态解释未显示')
  await capture('room-status')
  await page.mouse.move(0, 0)
})
await check('踢人浮层与取消无布局抖动', async () => {
  const roster = page.locator('.room-member-rows')
  const before = await roster.boundingBox()
  await page.locator('.room-member-avatar-button').first().click()
  await page.locator('.room-member-popover:popover-open').waitFor()
  const after = await roster.boundingBox()
  assert(JSON.stringify(before) === JSON.stringify(after), '打开操作导致布局改变')
  await capture('member-actions')
  await page.locator('.room-member-popover:popover-open button').click()
  await page.locator('.room-kick-dialog[open]').waitFor()
  await capture('kick-confirm')
  await page.locator('.room-kick-dialog').getByRole('button', { name: '取消', exact: true }).click()
  assert(await page.locator('.room-kick-dialog').count() === 0, '取消未关闭确认')
})
await check('战绩切换与展开', async () => {
  const result = page.locator('#room-result-detail')
  await result.getByRole('button', { name: '原始战绩', exact: true }).click()
  await page.waitForTimeout(300)
  await result.getByRole('button', { name: '图表', exact: true }).click()
  await page.waitForTimeout(300)
  await capture('room-chart')
  await result.getByRole('button', { name: '海克斯结算', exact: true }).click()
  await result.getByRole('button', { name: '数据表', exact: true }).click()
  const detail = result.getByRole('button', { name: /详情/ }).first()
  await detail.click()
  assert(await result.isVisible(), '详情消失')
  await detail.click()
})

const routes = [['', '.room-team-card', 'room'], ['cards', '.library-card', 'cards'], ['history', '.room-history', 'history'], ['profile', '.profile-page', 'profile'], ['admin', '.admin-page', 'admin']]
for (const [hash, selector, name] of routes) {
  await check(`${name}全站好友抽屉`, async () => {
    await route(hash, selector)
    await page.getByRole('button', { name: '打开好友抽屉' }).click()
    await page.locator('.social-toolbar').waitFor()
    await page.waitForTimeout(300)
    const bounds = await page.locator('.friends-drawer').boundingBox()
    assert(bounds.x + bounds.width <= 1441 && bounds.y === 0, '抽屉未贴右侧')
    const layout = await page.locator('.friends-drawer').evaluate(e => ({ width: e.clientWidth, padding: getComputedStyle(e).padding }))
    assert(layout.width <= 361 && layout.padding === '0px', '抽屉样式被覆盖')
    await capture(name + '-friends')
    await page.keyboard.press('Escape')
    await page.locator('.friends-drawer').waitFor({ state: 'detached' })
    if (name === 'profile') assert(await page.locator('.profile-page .social-panel,.profile-friends').count() === 0, '个人中心仍有好友区')
    await capture(name)
  })
}
await check('牌库选中详情及金紫分类', async () => {
  await route('cards', '.library-card')
  const card = page.locator('.library-card').nth(1)
  const name = await card.locator('.library-card-name').innerText()
  await card.click()
  assert(await page.locator('.library-inspector h2').innerText() === name, '详情未跟随所选卡牌')
  const gold = await page.locator('.library-card[data-category="增伤"]').first().evaluate(e => getComputedStyle(e).getPropertyValue('--card-accent'))
  const purple = await page.locator('.library-card[data-category="趣味"]').first().evaluate(e => getComputedStyle(e).getPropertyValue('--card-accent'))
  assert(gold !== purple, '分类颜色相同')
})
await check('透明度端点与五页面滚动', async () => {
  for (const value of ['0', '50', '100']) {
    const quick = page.locator('.surface-trigger')
    if (await quick.getAttribute('aria-expanded') !== 'true') await quick.click()
    await page.getByRole('slider', { name: '页面透明度' }).fill(value)
    await page.waitForTimeout(220)
    for (const [hash, selector, name] of routes) {
      await route(hash, selector)
      const opacity = await page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--site-surface-opacity'))
      assert(Math.abs(parseFloat(opacity) - (98 - Number(value) * .16)) < .01, '透明度未跨页面保持')
      await page.evaluate(() => scrollTo(0, document.documentElement.scrollHeight / 2))
      await page.waitForTimeout(100)
      if (value === '100') await capture(name + '-scroll')
      await page.evaluate(() => scrollTo(0, 0))
    }
  }
})

for (const [hash, selector, name] of routes) {
  await check(`${name}窄屏`, async () => {
    await page.setViewportSize({ width: 390, height: 844 })
    await route(hash, selector)
    const width = await page.evaluate(() => document.documentElement.scrollWidth)
    assert(width <= 391, `页面横向溢出 ${width}`)
    await capture(name + '-mobile')
    await page.getByRole('button', { name: '打开好友抽屉' }).click()
    await page.locator('.social-toolbar').waitFor()
    await page.waitForTimeout(250)
    const box = await page.locator('.friends-drawer').boundingBox()
    assert(box.x >= -1 && box.width <= 391, '窄屏抽屉溢出')
    await page.keyboard.press('Escape')
  })
}
checks.push({ name: '浏览器运行错误', ok: errors.length === 0, errors })
await writeFile('.impeccable/preview/acceptance-results.json', JSON.stringify(checks, null, 2))
console.log(JSON.stringify(checks, null, 2))
await browser.close()
