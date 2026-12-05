/**
 * Hand-made-looking art pieces, used sparingly: the page should feel
 * authored, not decorated.
 */

/** Rubber stamp pressed on a fresh receipt. */
export function Stamp({ label }: { label: string }) {
  return (
    <svg className="stamp" width="64" height="64" viewBox="0 0 64 64" aria-hidden="true">
      <defs>
        <path id="stamp-ring" d="M32 32m-21 0a21 21 0 1 1 42 0a21 21 0 1 1-42 0" />
      </defs>
      <circle cx="32" cy="32" r="29" fill="none" stroke="currentColor" strokeWidth="2" />
      <circle cx="32" cy="32" r="16" fill="none" stroke="currentColor" strokeWidth="1" strokeDasharray="2 2.6" />
      <text fontFamily="Geist Mono, monospace" fontSize="7.2" letterSpacing="1.4" fill="currentColor">
        <textPath href="#stamp-ring">{`${label} · ${label} · `}</textPath>
      </text>
      <path d="M25 32.5l4.6 4.6L39.5 27" fill="none" stroke="currentColor" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  )
}

/* ------------------------------------------------------------ doodles
   Line drawings for the empty margins of the hero and the closing section.
   They only sit where there is no content, so nothing is ever hidden behind
   them. Only the cup's steam and one bean move, slowly. */

const line = { fill: 'none', stroke: 'currentColor', strokeWidth: 1.8, strokeLinecap: 'round', strokeLinejoin: 'round' } as const

function DoodleBean({ size = 64 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 48 48" aria-hidden="true">
      <g transform="rotate(-30 24 24)" {...line}>
        <path d="M24.6 4.6C34 4.8 39.6 13.4 39.4 24.4C39.2 35.4 32.4 43.2 23 42.8C13.8 42.4 8.4 34.2 8.6 23.8C8.8 13.2 15.4 4.4 24.6 4.6Z" />
        <path d="M24.4 7C19.6 13.6 29.4 19 24 24.4S28.6 35.6 23.6 40.6" />
      </g>
    </svg>
  )
}

function DoodleCup({ size = 92 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 64 64" aria-hidden="true">
      <g {...line}>
        <path className="doodle-steam" d="M24 20c-3-3.4 3-5.6 0-9.6s3-5.6 0-9" />
        <path className="doodle-steam doodle-steam-2" d="M33 20c-3-3.4 3-5.6 0-9.6s3-5.6 0-9" />
        <path d="M12 26h33v9a14 14 0 0 1-14 14h-5a14 14 0 0 1-14-14Z" />
        <path d="M45 30h3a5.5 5.5 0 0 1 0 11h-3.4" />
        <path d="M6 54h46" />
      </g>
    </svg>
  )
}

function DoodleBranch({ size = 110 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 80 80" aria-hidden="true">
      <g {...line}>
        <path d="M8 72C22 58 36 44 70 12" />
        <path d="M30 51C24 40 28 30 40 26C42 38 38 46 30 51Z" />
        <path d="M30 51l8-20" />
        <path d="M52 30C60 30 68 36 70 46C58 48 52 42 52 30Z" />
        <path d="M52 30l14 13" />
        <circle cx="48" cy="40" r="4.6" />
        <circle cx="42" cy="44.5" r="4.6" />
        <circle cx="21" cy="52" r="4.2" />
      </g>
    </svg>
  )
}

function DoodleLink({ size = 54 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 48 48" aria-hidden="true">
      <g transform="rotate(-40 24 24)" {...line}>
        <rect x="9" y="17" width="18" height="11" rx="5.5" />
        <rect x="21" y="20" width="18" height="11" rx="5.5" />
      </g>
    </svg>
  )
}

function DoodleSpark({ size = 26 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
      <path d="M12 2.5l1.9 7.6 7.6 1.9-7.6 1.9L12 21.5l-1.9-7.6L2.5 12l7.6-1.9Z" {...line} />
    </svg>
  )
}

export function HeroDoodles() {
  return (
    <div className="doodles" aria-hidden="true">
      <span className="doodle d-bean doodle-float">
        <DoodleBean />
      </span>
      <span className="doodle d-spark">
        <DoodleSpark />
      </span>
      <span className="doodle d-link">
        <DoodleLink />
      </span>
      <span className="doodle d-branch">
        <DoodleBranch />
      </span>
      <span className="doodle d-cup">
        <DoodleCup />
      </span>
    </div>
  )
}

export function ClosingDoodles() {
  return (
    <div className="doodles" aria-hidden="true">
      <span className="doodle c-branch">
        <DoodleBranch size={120} />
      </span>
      <span className="doodle c-bean">
        <DoodleBean size={52} />
      </span>
    </div>
  )
}
