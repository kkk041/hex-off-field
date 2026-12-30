import { chromium } from 'file:///C:/Users/柯行烊/.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright/index.mjs'
const browser = await chromium.launch({executablePath:'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe',headless:true})
const page = await browser.newPage({viewport:{width:1819,height:1000}})
await page.goto('http://127.0.0.1:5173')
await page.locator('[name=username]').fill('admin')
await page.locator('[name=password]').fill('12345678')
await page.locator('button[type=submit]').click()
await page.locator('.settlement-entry').first().waitFor()
console.log(await page.locator('.settlement-entry').last().evaluate(e => {
  const rows=[]
  for(let element=e; element; element=element.parentElement) {
    const b=element.getBoundingClientRect(), s=getComputedStyle(element)
    rows.push({class:element.className,top:b.top,bottom:b.bottom,height:b.height,minHeight:s.minHeight,padding:s.padding,margin:s.margin,display:s.display,children:[...element.children].map(c=>({class:c.className,bottom:c.getBoundingClientRect().bottom,height:c.getBoundingClientRect().height}))})
  }
  return rows
}))
await browser.close()
