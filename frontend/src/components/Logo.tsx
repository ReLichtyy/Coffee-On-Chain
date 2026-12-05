import { useId } from 'react'

/** Coffee bean, drawn upright and then tilted; slightly asymmetric like a real one. */
const BEAN = 'M24.6 3.6C34.8 3.8 40.8 13 40.6 24.6C40.4 36.4 33 44.6 23 44.2C13.2 43.8 7.4 35 7.6 23.8C7.8 12.4 14.6 3.4 24.6 3.6Z'
/** The bean's S crease, used to split it into a lit half and a shaded half. */
const SHADE = 'M24.5 0C19 12 30 20 24 24.5C18 29 29 36 23.5 48H48V0Z'
const LIT = 'M24.5 0C19 12 30 20 24 24.5C18 29 29 36 23.5 48H0V0Z'
const link1 = { x: 21, y: 7.4, width: 7.6, height: 18.8, rx: 3.8, transform: 'rotate(5 24.8 16.8)' }
const link2 = { x: 19.6, y: 21.8, width: 7.6, height: 18.8, rx: 3.8, transform: 'rotate(5 23.4 31.2)' }

/**
 * Mark: a two-tone coffee bean whose crease is two interlocked chain links.
 * The upper link passes over the lower one on one side and under it on the
 * other, so they read as a real chain.
 */
export function LogoMark({ size = 30, onDark = false }: { size?: number; onDark?: boolean }) {
  const id = useId().replace(/:/g, '')
  const lit = onDark ? 'var(--roast-light)' : 'var(--roast)'
  const shade = onDark ? 'var(--roast-light-2)' : 'var(--roast-dark)'
  const cut = onDark ? 'var(--ink)' : 'var(--paper)'
  const line = { fill: 'none', stroke: cut, strokeWidth: 2.4 }
  // The gap around a crossing takes the color of the half of the bean it sits on.
  const gapped = (l: typeof link1) => (
    <>
      <g clipPath={`url(#${id}l)`}>
        <rect {...l} fill="none" stroke={lit} strokeWidth={4.8} />
      </g>
      <g clipPath={`url(#${id}s)`}>
        <rect {...l} fill="none" stroke={shade} strokeWidth={4.8} />
      </g>
    </>
  )
  return (
    <svg width={size} height={size} viewBox="0 0 48 48" aria-hidden="true">
      <defs>
        <clipPath id={`${id}s`}>
          <path d={SHADE} />
        </clipPath>
        <clipPath id={`${id}l`}>
          <path d={LIT} />
        </clipPath>
        <clipPath id={`${id}w`}>
          <rect x="24.2" y="19" width="10" height="9" />
        </clipPath>
      </defs>
      <g transform="rotate(-34 24 24)">
        <path d={BEAN} fill={lit} />
        <path d={BEAN} fill={shade} clipPath={`url(#${id}s)`} />
        <rect {...link1} {...line} />
        {gapped(link2)}
        <rect {...link2} {...line} />
        <g clipPath={`url(#${id}w)`}>
          {gapped(link1)}
          <rect {...link1} {...line} />
        </g>
      </g>
    </svg>
  )
}

export function Logo({ onDark = false }: { onDark?: boolean }) {
  return (
    <span className="logo">
      <LogoMark onDark={onDark} />
      <span className="logo-word">
        Coffee<span>OnChain</span>
      </span>
    </span>
  )
}
