import fs from 'node:fs'
import postcss from '../frontend/node_modules/postcss/lib/postcss.mjs'
const path = 'frontend/src/snow-ink.css'
const ast = postcss.parse(fs.readFileSync(path, 'utf8'))
function render(node, depth = 0) {
  const indent = '  '.repeat(depth)
  if (node.type === 'root') return node.nodes.map(child => render(child)).join('\n\n') + '\n'
  if (node.type === 'comment') return indent + '/* ' + node.text + ' */'
  if (node.type === 'decl') return indent + node.prop + ': ' + node.value + (node.important ? ' !important' : '') + ';'
  const label = node.type === 'rule' ? node.selector : '@' + node.name + (node.params ? ' ' + node.params : '')
  if (!node.nodes) return indent + label + ';'
  return indent + label + ' {\n' + node.nodes.map(child => render(child, depth + 1)).join(node.nodes.some(child => child.type !== 'decl') ? '\n\n' : '\n') + '\n' + indent + '}'
}
fs.writeFileSync(path, render(ast))

