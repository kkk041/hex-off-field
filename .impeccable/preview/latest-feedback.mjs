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
await page.waitForTimeout(500)
assert.equal(await page.locator('.room-member-action-trigger').count(),0)
assert.equal(await page.locator('.room-member-avatar-button').count(),3)
const badge=page.locator('.room-member-rows .hex-card-badge').first()
assert(await badge.locator('.hex-emblem').isVisible())
await badge.hover()
await page.locator('.hex-card-tooltip').waitFor()
await page.mouse.move(0,0)
await page.screenshot({path:'.impeccable/preview/final-room.png'})
const bottomGap=await page.locator('.settlement-entry').last().evaluate(e=>e.closest('.room-studio-grid').getBoundingClientRect().bottom-e.getBoundingClientRect().bottom)
assert(bottomGap<35,`底部空白 ${bottomGap}`)
await page.locator('.settlement-entry').last().scrollIntoViewIfNeeded()
await page.screenshot({path:'.impeccable/preview/final-room-bottom.png'})
await page.evaluate(()=>scrollTo(0,0))
await page.getByRole('button',{name:'调整页面透明度'}).click()
await page.getByRole('slider',{name:'页面透明度'}).fill('100')
await page.screenshot({path:'.impeccable/preview/final-transparency.png'})
await page.keyboard.press('Escape')

// Fixture data is confined to this browser context, with all writes intercepted.
const overview={status:'online',message:'',groups:[{id:81,name:'大乱斗'}],incoming:[],outgoing:[],friends:[
  {id:9901,friendId:'9901',nickname:'布鲁斯',note:'布鲁斯',groupId:81,online:true,status:'online',activity:'playing',message:'',avatarUpdatedAt:null},
  {id:9902,friendId:'9902',nickname:'史留香',note:'',groupId:81,online:true,status:'away',activity:'online',message:'吃饭去了',avatarUpdatedAt:null},
  {id:9903,friendId:'9903',nickname:'老B毛',note:'',groupId:null,online:true,status:'busy',activity:'inRoom',message:'',avatarUpdatedAt:null},
  {id:9904,friendId:'9904',nickname:'刚哥',note:'',groupId:null,online:false,status:'online',activity:null,message:'',avatarUpdatedAt:null}
]}
const writes=[]
await page.route('**/api/friends**',async route=>{
  const req=route.request(),path=new URL(req.url()).pathname
  let data=overview
  if(req.method()==='POST'){
    const body=req.postDataJSON();writes.push({path,body})
    if(path.endsWith('/status'))Object.assign(overview,body)
    if(path.endsWith('/groups')){
      if(body.id)overview.groups=overview.groups.filter(g=>g.id!==body.id)
      if(body.name)overview.groups.push({id:body.id??82,name:body.name})
    }
    if(path.endsWith('/preferences'))Object.assign(overview.friends.find(f=>f.friendId===body.friendId),{note:body.note,groupId:body.groupId})
    if(path.endsWith('/request'))overview.outgoing.push({id:9905,friendId:'9905',nickname:'测试朋友',note:''})
  }
  if(path.endsWith('/search'))data=[{id:9905,friendId:'9905',nickname:'测试朋友',note:''}]
  await route.fulfill({json:data})
})
await page.route('**/api/rooms/invite',async route=>{writes.push({path:'/rooms/invite',body:route.request().postDataJSON()});await route.fulfill({json:{ok:true}})})
await page.getByRole('button',{name:'打开好友抽屉'}).click()
await page.getByText('史留香',{exact:true}).waitFor()
await page.waitForTimeout(250)
await page.locator('.social-group').filter({has:page.locator('summary').filter({hasText:/^离线/})}).locator('summary').click()
await page.screenshot({path:'.impeccable/preview/final-friends-simulated.png'})
await page.locator('.social-own-status').click()
await page.locator('[name=status]').selectOption('away')
await page.locator('[name=message]').fill('晚点回来')
await page.getByRole('button',{name:'保存',exact:true}).click()
await page.locator('.social-own-status[data-status=away]').waitFor()
await page.getByRole('button',{name:'添加分组',exact:true}).click()
await page.locator('[name=name]').fill('固定车队')
await page.getByRole('button',{name:'保存',exact:true}).click()
await page.getByRole('button',{name:'编辑分组固定车队'}).waitFor()
await page.getByRole('button',{name:'编辑布鲁斯的备注和分组'}).click()
await page.locator('[name=note]').fill('阿布')
await page.locator('[name=group]').selectOption('82')
await page.getByRole('button',{name:'保存',exact:true}).click()
await page.getByRole('button',{name:'编辑阿布的备注和分组'}).waitFor()
await page.locator('.social-person').filter({hasText:'阿布'}).getByRole('button',{name:'邀请',exact:true}).click()
await page.getByRole('button',{name:'已邀请',exact:true}).waitFor()
await page.getByRole('button',{name:'添加好友',exact:true}).click()
await page.locator('[name=query]').fill('测试朋友')
await page.getByRole('button',{name:'查找',exact:true}).click()
await page.getByRole('button',{name:'添加测试朋友'}).click()
await page.getByText('已申请',{exact:true}).waitFor()
await page.keyboard.press('Escape')
await page.setViewportSize({width:390,height:844})
await page.getByRole('button',{name:'调整页面透明度'}).click()
const bounds=await page.locator('.surface-control').boundingBox()
assert(bounds.x>=0&&bounds.x+bounds.width<=390)
await page.screenshot({path:'.impeccable/preview/final-transparency-mobile.png'})
await page.keyboard.press('Escape')
assert.equal(errors.length,0,errors.join('\n'))
console.log(JSON.stringify({bottomGap,errors,writes},null,2))
await browser.close()
