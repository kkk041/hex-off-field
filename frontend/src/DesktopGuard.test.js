import test from 'node:test'
import assert from 'node:assert/strict'
import { blockBrowserCommands } from './DesktopGuard.js'

test('desktop guards context menu and printing without affecting editing or normal keys', () => {
  for (const [command, expected] of [
    [{type:'contextmenu'}, true],
    [{key:'ContextMenu'}, true],
    [{key:'F10', shiftKey:true}, true],
    [{key:'p', ctrlKey:true}, true],
    [{code:'KeyP', ctrlKey:true, shiftKey:true}, true],
    [{key:'p'}, false],
    [{key:'c', ctrlKey:true}, false],
    [{key:'v', ctrlKey:true}, false],
    [{key:'F10'}, false],
  ]) {
    let prevented = false
    let stopped = false
    blockBrowserCommands({...command, preventDefault:()=>{prevented=true}, stopPropagation:()=>{stopped=true}})
    assert.equal(prevented, expected)
    assert.equal(stopped, expected)
  }
})
