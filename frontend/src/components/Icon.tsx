import type { ReactNode } from 'react'

/**
 * The redesign's icon set (from the prototype in frontend/prototipo-app/_gen).
 * Inline SVG, coloured with currentColor, so each icon follows the text it
 * sits in. Decorative by default: give the surrounding control a label.
 */
const S = { fill: 'none', stroke: 'currentColor', strokeWidth: 1.6 } as const

const ICONS = {
  cup: {
    viewBox: '0 0 32 32',
    body: (
      <>
        <path fill="currentColor" d="M5 11h18v8a7 7 0 0 1-7 7h-4a7 7 0 0 1-7-7v-8Zm18 2h2.5a3.5 3.5 0 0 1 0 7H23v-2h2.5a1.5 1.5 0 0 0 0-3H23v-2Z" />
        <path d="M11 4c-1 1.5 1 2.5 0 4M15.5 4c-1 1.5 1 2.5 0 4" {...S} strokeLinecap="round" />
      </>
    ),
  },
  shield: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <path {...S} d="M10 2 3.5 4.5v5c0 4 2.8 6.9 6.5 8.5 3.7-1.6 6.5-4.5 6.5-8.5v-5L10 2Z" />
        <path {...S} d="m7 10 2 2 4-4" />
      </>
    ),
  },
  check: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <circle cx="10" cy="10" r="8" {...S} />
        <path d="m6.5 10.2 2.3 2.3 4.7-4.8" {...S} />
      </>
    ),
  },
  alert: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <circle cx="10" cy="10" r="8" {...S} />
        <path d="M10 6v5M10 13.6v.4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      </>
    ),
  },
  info: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <circle cx="10" cy="10" r="8" {...S} />
        <path d="M10 9v5M10 6.2v.4" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
      </>
    ),
  },
  lock: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <rect x="4" y="9" width="12" height="8.5" rx="2.2" {...S} />
        <path d="M7 9V6.5a3 3 0 0 1 6 0V9" {...S} />
      </>
    ),
  },
  chain: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <rect x="2.5" y="7" width="9" height="6" rx="3" {...S} />
        <rect x="8.5" y="7" width="9" height="6" rx="3" {...S} />
      </>
    ),
  },
  tick: {
    viewBox: '0 0 20 20',
    body: <path d="m4.5 10.5 3.6 3.6 7.4-8" {...S} strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />,
  },
  mail: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <rect x="2.5" y="4.5" width="15" height="11" rx="2.2" {...S} />
        <path d="m3.5 6 6.5 5 6.5-5" {...S} />
      </>
    ),
  },
  wallet: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <path d="M3 6.5A2.5 2.5 0 0 1 5.5 4H15v3" {...S} />
        <rect x="3" y="6.5" width="14.5" height="10" rx="2.2" {...S} />
        <circle cx="13.6" cy="11.5" r="1.2" fill="currentColor" />
      </>
    ),
  },
  drop: {
    viewBox: '0 0 20 20',
    body: <path d="M10 2.5S4.5 8.6 4.5 12a5.5 5.5 0 0 0 11 0C15.5 8.6 10 2.5 10 2.5Z" {...S} />,
  },
  spark: {
    viewBox: '0 0 20 20',
    body: (
      <path
        d="M10 2.5v4M10 13.5v4M2.5 10h4M13.5 10h4M4.7 4.7l2.8 2.8M12.5 12.5l2.8 2.8M15.3 4.7l-2.8 2.8M7.5 12.5l-2.8 2.8"
        stroke="currentColor"
        strokeWidth="1.6"
        strokeLinecap="round"
      />
    ),
  },
  coins: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <ellipse cx="8" cy="5.5" rx="5" ry="2.2" {...S} />
        <path d="M3 5.5v3c0 1.2 2.2 2.2 5 2.2s5-1 5-2.2v-3" {...S} />
        <path d="M7 12.6v1.9c0 1.2 2.2 2.2 5 2.2s5-1 5-2.2v-5c0-1.2-2.2-2.2-5-2.2" {...S} />
        <path d="M7 12.6c0 1.2 2.2 2.2 5 2.2s5-1 5-2.2" {...S} />
      </>
    ),
  },
  users: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <circle cx="7.5" cy="7" r="3" {...S} />
        <path d="M2 16.5c.6-2.7 2.8-4.3 5.5-4.3s4.9 1.6 5.5 4.3" {...S} strokeLinecap="round" />
        <path d="M12.8 4.2a3 3 0 0 1 0 5.6M15 12.6c1.5.6 2.6 2 3 3.9" {...S} strokeLinecap="round" />
      </>
    ),
  },
  receipt: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <path d="M4.5 2.5h11v15l-2.2-1.4-2.2 1.4-2.2-1.4-2.2 1.4-2.2-1.4V2.5Z" {...S} strokeLinejoin="round" />
        <path d="M7.5 6.5h5M7.5 9.5h5M7.5 12.5h3" {...S} strokeLinecap="round" />
      </>
    ),
  },
  pen: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <path d="M13.2 3.6a1.9 1.9 0 0 1 2.7 2.7L7 15.2l-3.5.8.8-3.5 8.9-8.9Z" {...S} strokeLinejoin="round" />
        <path d="m11.8 5 3.2 3.2" {...S} />
      </>
    ),
  },
  bolt: {
    viewBox: '0 0 20 20',
    body: <path d="M11 2.5 4.5 11h5l-1 6.5L15.5 9h-5l.5-6.5Z" {...S} strokeLinejoin="round" />,
  },
  badge: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <circle cx="10" cy="8" r="5" {...S} />
        <path d="m7.2 12.2-1.2 5.3 4-2 4 2-1.2-5.3" {...S} strokeLinejoin="round" />
        <path d="m8 8 1.4 1.4L12.2 6.6" {...S} strokeLinecap="round" strokeLinejoin="round" />
      </>
    ),
  },
  google: {
    viewBox: '0 0 20 20',
    body: (
      <>
        <path d="M18 10.2c0-.6-.1-1.2-.2-1.7H10v3.3h4.5a3.9 3.9 0 0 1-1.7 2.5v2.1h2.7c1.6-1.5 2.5-3.6 2.5-6.2Z" fill="#4285F4" />
        <path d="M10 18.3c2.3 0 4.2-.8 5.5-2.1l-2.7-2.1c-.7.5-1.7.8-2.8.8-2.2 0-4-1.5-4.7-3.4H2.5v2.2A8.3 8.3 0 0 0 10 18.3Z" fill="#34A853" />
        <path d="M5.3 11.5a5 5 0 0 1 0-3.1V6.2H2.5a8.3 8.3 0 0 0 0 7.5l2.8-2.2Z" fill="#FBBC05" />
        <path d="M10 5c1.2 0 2.3.4 3.2 1.3l2.4-2.4A8.3 8.3 0 0 0 2.5 6.2l2.8 2.2C6 6.5 7.8 5 10 5Z" fill="#EA4335" />
      </>
    ),
  },
} satisfies Record<string, { viewBox: string; body: ReactNode }>

export type IconName = keyof typeof ICONS

export function Icon({ name, size, className }: { name: IconName; size?: number; className?: string }) {
  const icon = ICONS[name]
  return (
    <svg className={className} width={size} height={size} viewBox={icon.viewBox} aria-hidden="true" focusable="false">
      {icon.body}
    </svg>
  )
}
