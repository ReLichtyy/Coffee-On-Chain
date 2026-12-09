import { useEffect, useRef, type CSSProperties } from 'react'
import { SHAPES, size, type Shape, type Tone } from '../../../components/Backdrop'

type Layer = 'back' | 'mid' | 'front'

/**
 * [shape, layer, left %, top %, size px, rotation deg, tone, drift delay s, desktop only].
 * Kept to the page's side gutters and the gap between the two closing cards,
 * so the shapes frame the text instead of crossing it.
 */
const ITEMS: [Shape, Layer, number, number, number, number, Tone, number, boolean][] = [
  ['leaf', 'back', 1, 4, 120, -20, 'leaf2', 0.4, false],
  ['bean', 'back', 93, 10, 46, 30, 'roast', 2.2, true],
  ['bean', 'back', 6, 58, 40, -50, 'caramel', 1.1, true],
  ['leaf', 'back', 84, 70, 130, 160, 'leaf2', 3, false],
  ['leaf', 'mid', 90, 28, 150, 200, 'leaf', 1.4, false],
  ['bean', 'mid', -1, 34, 64, 18, 'roast', 0.2, false],
  ['bean', 'mid', 48, 49, 42, -70, 'caramel', 2.8, true],
  ['leaf', 'mid', 4, 86, 140, 24, 'leaf', 1.9, true],
  ['leaf', 'front', -6, 18, 240, 32, 'leaf', 0.8, false],
  ['bean', 'front', 94, 48, 96, -28, 'roast', 1.6, false],
  ['bean', 'front', 10, 74, 84, 52, 'caramel', 2.4, true],
  ['leaf', 'front', 86, 92, 260, -150, 'leaf', 0.1, false],
]

/**
 * Big beans and leaves floating behind the last stretch of the landing, in
 * three depths: the back is small, blurred and slow, the front large, sharp
 * and fast. Scrolling moves each depth by a different amount (parallax),
 * either way. One rAF write of --p per frame, only while on screen; the
 * shapes move with transform only. Off with prefers-reduced-motion.
 * The parent must be position: relative. Decorative, hidden from assistive tech.
 */
export function FooterParallax() {
  const ref = useRef<HTMLDivElement>(null)

  useEffect(() => {
    const el = ref.current
    if (!el || window.matchMedia('(prefers-reduced-motion: reduce)').matches) return
    let raf = 0
    let visible = false
    const update = () => {
      raf = 0
      const r = el.getBoundingClientRect()
      const half = window.innerHeight / 2
      // 1 when the field is just below the screen, 0 centred, -1 just above.
      const p = (r.top + r.height / 2 - half) / (half + r.height / 2)
      el.style.setProperty('--p', Math.max(-1, Math.min(1, p)).toFixed(4))
    }
    const request = () => {
      if (visible && !raf) raf = requestAnimationFrame(update)
    }
    const io = new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting
      request()
    })
    io.observe(el)
    window.addEventListener('scroll', request, { passive: true })
    window.addEventListener('resize', request)
    return () => {
      io.disconnect()
      window.removeEventListener('scroll', request)
      window.removeEventListener('resize', request)
      cancelAnimationFrame(raf)
    }
  }, [])

  return (
    <div ref={ref} className="depth" aria-hidden="true">
      {ITEMS.map(([shape, layer, left, top, s, rot, tone, delay, desk], i) => {
        const { width, height } = size(shape, s)
        const style = {
          left: `${left}%`,
          top: `${top}%`,
          '--w': `${width}px`,
          '--h': `${height}px`,
        } as CSSProperties
        return (
          <span key={i} className={`depth-i is-${layer}${desk ? ' is-desk' : ''}`} style={style}>
            <svg
              className={`depth-s tone-${tone}`}
              style={{ '--r': `${rot}deg`, '--d': `${delay}s` } as CSSProperties}
              viewBox={SHAPES[shape].viewBox}
            >
              {SHAPES[shape].body}
            </svg>
          </span>
        )
      })}
    </div>
  )
}
