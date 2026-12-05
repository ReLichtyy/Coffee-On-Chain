import type { Lang } from '../i18n'

/**
 * Flags drawn as SVG: emoji flags don't render on Windows (they show as
 * letters). English uses the US flag; Spanish uses Costa Rica's, where the
 * project is made.
 */
export function Flag({ lang, size = 20 }: { lang: Lang; size?: number }) {
  const h = Math.round((size * 2) / 3)
  if (lang === 'es')
    return (
      <svg className="flag" width={size} height={h} viewBox="0 0 30 20" aria-hidden="true">
        <rect width="30" height="20" fill="#002b7f" />
        <rect y="3.33" width="30" height="13.34" fill="#fff" />
        <rect y="6.67" width="30" height="6.66" fill="#ce1126" />
      </svg>
    )
  return (
    <svg className="flag" width={size} height={h} viewBox="0 0 30 20" aria-hidden="true">
      <rect width="30" height="20" fill="#fff" />
      {[0, 2, 4, 6, 8, 10, 12].map((i) => (
        <rect key={i} y={(i * 20) / 13} width="30" height={20 / 13} fill="#b22234" />
      ))}
      <rect width="13" height={(20 / 13) * 7} fill="#3c3b6e" />
      {[0, 1, 2].map((r) =>
        [0, 1, 2, 3].map((c) => <circle key={`${r}-${c}`} cx={2 + c * 3 + (r % 2) * 1.5} cy={2.2 + r * 3.4} r="0.7" fill="#fff" />),
      )}
    </svg>
  )
}
