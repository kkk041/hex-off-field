from pathlib import Path
import re

root = Path(__file__).resolve().parents[2]
css = root / 'frontend/src/snow-ink.css'
text = css.read_text(encoding='utf-8')
# These surfaces were removed when the room switched to the compact roster.
dead = r'room-recap|room-loadout[\w-]*|room-equipped[\w-]*|room-recent[\w-]*|room-damage-summary|profile-friends[\w-]*|profile-friend[\w-]*|friend-presence|friends-dialog|friends-drawer'
text = re.sub(r'^[ \t]*[^\n{}]*\.(?:' + dead + r')(?=[\s.:[>,{])[^{}]*\{[^{}]*\}\n?', '', text, flags=re.M)
text = text.replace('.room-member-menu summary,', '').replace('.room-member-menu summary:hover,', '').replace('.room-member-menu summary svg,', '')
text = re.sub(r'^[ \t]*\.room-member-menu[^{}]*\{[^{}]*\}\n?', '', text, flags=re.M)
text = re.sub(r'@keyframes friend-drawer-in \{[^\n]+\}\n', '', text)
text = re.sub(r'^[ \t]*@media[^{}]*\{\s*\}\n?', '', text, flags=re.M)
css.write_text(text, encoding='utf-8')
profile = root / 'frontend/src/Profile.jsx'
text = profile.read_text(encoding='utf-8').replace('{<div className="profile-friend-id">', '<div className="profile-friend-id">')
text = text.replace("{friendIdCopied ? '好友 ID 已复制' : ''}</span>\n          </div>}", "{friendIdCopied ? '好友 ID 已复制' : ''}</span>\n          </div>")
profile.write_text(text, encoding='utf-8')
room = root / 'frontend/src/Room.jsx'
text = room.read_text(encoding='utf-8').replace("const roomDamageNumber = new Intl.NumberFormat('zh-CN')\n\n", '')
room.write_text(text, encoding='utf-8')
qa = root / '.impeccable/preview/acceptance.mjs'
text = qa.read_text(encoding='utf-8').replace("'.history-page'", "'.room-history'")
text = text.replace("result.locator('summary').filter({ hasText: '详情' }).first()", "result.getByRole('button', { name: /详情/ }).first()")
text = text.replace("  await page.goto('http://127.0.0.1:5173/#' + hash)", "  await page.keyboard.press('Escape')\n  await page.goto('http://127.0.0.1:5173/#' + hash)")
text = text.replace("checks.push({ name: `${name} drawer layout`, ...layout })", "assert(layout.width <= 353 && layout.padding === '0px', '抽屉样式被覆盖')")
qa.write_text(text, encoding='utf-8')
