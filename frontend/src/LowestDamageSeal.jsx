import { useEffect, useRef } from 'react'
import { ArrowDown } from 'lucide-react'
import './settlement.css'

const LINK_WIDTH = 42
const LINK_HEIGHT = 24
const LINK_SPACING = 23
const LINK_SCALE = 2
const HALF_STRAIGHT = 9
const RING_RADIUS = 7.2
const TUBE_RADIUS = 3.2
let linkTextures

function renderLink(angle) {
  const sprite = document.createElement('canvas')
  sprite.width = LINK_WIDTH * LINK_SCALE
  sprite.height = LINK_HEIGHT * LINK_SCALE
  const context = sprite.getContext('2d')
  const image = context.createImageData(sprite.width, sprite.height)
  const cosine = Math.cos(angle)
  const sine = Math.sin(angle)

  for (let row = 0; row < sprite.height; row += 1) {
    const y = (row + .5) / LINK_SCALE - LINK_HEIGHT / 2
    for (let column = 0; column < sprite.width; column += 1) {
      const x = (column + .5) / LINK_SCALE - LINK_WIDTH / 2
      const endX = x - Math.max(-HALF_STRAIGHT, Math.min(HALF_STRAIGHT, x))

      // Find the visible surface of the rounded tube after the link is tilted.
      let z = LINK_HEIGHT / 2
      for (let sample = 0; sample < 36 && z >= -LINK_HEIGHT / 2; sample += 1) {
        const ringY = y * cosine + z * sine
        const ringZ = z * cosine - y * sine
        const radial = Math.hypot(endX, ringY)
        const tubeX = radial - RING_RADIUS
        const distance = Math.hypot(tubeX, ringZ) - TUBE_RADIUS
        if (distance > .08) {
          z -= distance
          continue
        }

        const normalX = endX / radial * tubeX / TUBE_RADIUS
        const localY = ringY / radial * tubeX / TUBE_RADIUS
        const localZ = ringZ / TUBE_RADIUS
        const normalY = localY * cosine - localZ * sine
        const normalZ = localY * sine + localZ * cosine
        const light = Math.max(0, -.36 * normalX - .63 * normalY + .68 * normalZ)
        const reflection = Math.max(0, -.19 * normalX - .34 * normalY + .92 * normalZ) ** 25
        const rim = Math.max(0, .35 * normalX + .79 * normalY + .5 * normalZ) ** 4
        const grain = 3 * Math.sin(x * 8.9 + y * 19.7 + z * 5.3)

        const pixel = (row * sprite.width + column) * 4
        image.data[pixel] = 50 + 120 * light + 98 * reflection + 21 * rim + grain
        image.data[pixel + 1] = 16 + 39 * light + 123 * reflection + 10 * rim + grain
        image.data[pixel + 2] = 22 + 36 * light + 110 * reflection + 15 * rim + grain
        image.data[pixel + 3] = 255
        break
      }
    }
  }
  context.putImageData(image, 0, 0)
  return sprite
}

function drawChain(context, startX, startY, endX, endY) {
  const distance = Math.hypot(endX - startX, endY - startY)
  const links = Math.max(2, Math.ceil(distance / LINK_SPACING))
  const step = distance / links
  linkTextures ??= [renderLink(.27), renderLink(1.34)]

  context.save()
  context.translate(startX, startY)
  context.rotate(Math.atan2(endY - startY, endX - startX))
  for (let index = 0; index <= links; index += 1) {
    const texture = linkTextures[index % linkTextures.length]
    context.drawImage(texture, index * step - LINK_WIDTH / 2, -LINK_HEIGHT / 2, LINK_WIDTH, LINK_HEIGHT)
  }
  context.restore()
}

function paintChains(context, width, height, scale) {
  const inset = 12
  drawChain(context, inset, inset, width - inset, height - inset)
  context.shadowColor = '#10060b'
  context.shadowOffsetY = 2 * scale
  context.shadowBlur = 2 * scale
  drawChain(context, width - inset, inset, inset, height - inset)
}

export const lowestDamageEffects = [{ id: 'simple', label: '简洁标记' }, { id: 'chains', label: '鬼链', paint: paintChains }]

export function resolveLowestDamageEffect(id) {
  return lowestDamageEffects.find(effect => effect.id === id) ?? lowestDamageEffects[0]
}

export default function LowestDamageSeal({ count, effect }) {
  const { paint } = resolveLowestDamageEffect(effect)
  const canvasRef = useRef(null)

  useEffect(() => {
    const canvas = canvasRef.current
    if (!canvas || !paint) return
    const context = canvas.getContext('2d')
    if (!context) return

    const observer = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect
      if (width < 1 || height < 1) return
      const scale = Math.min(window.devicePixelRatio || 1, 2)
      canvas.width = Math.ceil(width * scale)
      canvas.height = Math.ceil(height * scale)
      context.setTransform(scale, 0, 0, scale, 0, 0)
      paint(context, width, height, scale)
    })
    observer.observe(canvas)
    return () => observer.disconnect()
  }, [paint])

  return <>
    {paint && <canvas className="settlement-seal-chains" ref={canvasRef} aria-hidden="true" />}
    <div className="settlement-seal-heading" data-effect={paint ? 'chains' : 'simple'}>
      <span className="settlement-seal-strip">{!paint && <ArrowDown aria-hidden="true" />}伤害最低</span>
      {count > 1 && <span className="settlement-seal-tie">{count} 人并列</span>}
    </div>
  </>
}
