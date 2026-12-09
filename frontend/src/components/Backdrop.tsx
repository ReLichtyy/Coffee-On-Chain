import type { CSSProperties, ReactNode } from 'react'

/** Shapes that drift behind the hero: a coffee bean, a coffee leaf and a dotted ring. */
export const SHAPES = {
  bean: {
    viewBox: '0 0 40 52',
    body: (
      <>
        <path d="M20 2C31 2 38 13 38 26S31 50 20 50 2 39 2 26 9 2 20 2Z" fill="currentColor" />
        <path d="M20 4c-6 9 6 15 0 22s6 14 0 23" fill="none" stroke="rgba(0,0,0,.28)" strokeWidth="2.4" strokeLinecap="round" />
      </>
    ),
  },
  leaf: {
    viewBox: '0 0 64 30',
    body: (
      <>
        <path d="M2 15C14 2 42-2 62 15 42 32 14 28 2 15Z" fill="currentColor" />
        <path
          d="M4 15h54M18 15l8-6M30 15l8-7M42 15l7-5M18 15l8 6M30 15l8 7M42 15l7 5"
          fill="none"
          stroke="rgba(255,255,255,.35)"
          strokeWidth="1.4"
          strokeLinecap="round"
        />
      </>
    ),
  },
  ring: {
    viewBox: '0 0 100 100',
    body: <circle cx="50" cy="50" r="46" fill="none" stroke="currentColor" strokeWidth="1.6" strokeDasharray="2 7" strokeLinecap="round" />,
  },
} satisfies Record<string, { viewBox: string; body: ReactNode }>

export type Shape = keyof typeof SHAPES
export type Tone = 'roast' | 'caramel' | 'leaf' | 'leaf2' | 'line'

/** [shape, left %, top px, size px, rotation deg, tone, blur level, drift delay s], from the prototype. */
const FLOATERS: [Shape, number, number, number, number, Tone, 0 | 1 | 2 | 3, number][] = [
  ['bean', 4, 120, 34, -24, 'roast', 0, 0],
  ['leaf', 40, 96, 74, 18, 'leaf', 0, 1.2],
  ['bean', 46, 640, 22, 40, 'caramel', 1, 2.1],
  ['ring', 52, 250, 150, 0, 'line', 0, 0],
  ['leaf', 2, 720, 90, -30, 'leaf2', 2, 0.6],
  ['bean', 92, 110, 26, 60, 'caramel', 0, 1.6],
  ['bean', 95, 700, 40, -12, 'roast', 3, 2.6],
  ['leaf', 88, 470, 60, 120, 'leaf', 1, 0.3],
  ['ring', 82, 600, 96, 0, 'line', 0, 0],
]

export function size(shape: Shape, s: number): { width: number; height: number } {
  if (shape === 'bean') return { width: Math.round((s * 40) / 52), height: s }
  if (shape === 'leaf') return { width: s, height: Math.round((s * 30) / 64) }
  return { width: s, height: s }
}

/**
 * Background light (leaf and roast glows) and, optionally, slow floaters.
 * Sits behind the top of a page; the page's root must be position: relative.
 * Purely decorative and hidden from assistive tech.
 */
export function Backdrop({ floaters = false }: { floaters?: boolean }) {
  return (
    <div className="backdrop" aria-hidden="true">
      <div className="glow" />
      {floaters && (
        <div className="floaters">
          {FLOATERS.map(([shape, left, top, s, rot, tone, blur, delay], i) => {
            const style = { left: `${left}%`, top, ...size(shape, s), '--r': `${rot}deg`, '--d': `${delay}s` } as CSSProperties
            const mid = left > 20 && left < 80
            return (
              <svg
                key={i}
                className={`fl tone-${tone}${blur ? ` blur-${blur}` : ''}${mid ? ' fl-mid' : ''}`}
                style={style}
                viewBox={SHAPES[shape].viewBox}
              >
                {SHAPES[shape].body}
              </svg>
            )
          })}
        </div>
      )}
    </div>
  )
}
