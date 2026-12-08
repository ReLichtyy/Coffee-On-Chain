import { useEffect, useState } from 'react'
import { useI18n } from '../i18n'
import { widgetSnippet } from '../lib/tipLook'

type Where = 'link' | 'readme' | 'widget'
type CopyState = 'idle' | 'copied' | 'failed'

/**
 * Where a creator page lives: its link, an optional live README Markdown embed
 * (copied straight to clipboard), and an optional Widget tab marked as coming
 * soon (phase 2, widget.js does not exist yet).
 */
export function WhereBar({
  handle,
  embed,
  widget = false,
}: {
  handle: string
  /** Ready-to-paste Markdown embed snippet for a GitHub README. */
  embed?: string
  widget?: boolean
}) {
  const { t } = useI18n()
  const [where, setWhere] = useState<Where>('link')
  const [copy, setCopy] = useState<CopyState>('idle')
  const host = window.location.host
  const url = `${window.location.origin}/${handle}`

  useEffect(() => {
    if (copy === 'idle') return
    const id = window.setTimeout(() => setCopy('idle'), 1800)
    return () => window.clearTimeout(id)
  }, [copy])

  function copyText(value: string) {
    if (!navigator.clipboard) {
      console.error('[where] the clipboard API is not available; cannot copy', value)
      setCopy('failed')
      return
    }
    navigator.clipboard.writeText(value).then(
      () => setCopy('copied'),
      (err: unknown) => {
        console.error('[where] copying failed', err)
        setCopy('failed')
      },
    )
  }

  const tabs: Where[] = ['link', ...(embed ? (['readme'] as const) : []), ...(widget ? (['widget'] as const) : [])]
  const active: Where = tabs.includes(where) ? where : 'link'
  const snippet = widgetSnippet(host, handle)
  const cut = snippet.lastIndexOf(handle)

  return (
    <div className="where" role="group" aria-label={t.where.label}>
      {tabs.length > 1 && (
        <div className="where-tabs">
          {tabs.map((w) => (
            <button key={w} type="button" aria-pressed={active === w} onClick={() => setWhere(w)}>
              {t.where[w]}
            </button>
          ))}
        </div>
      )}
      {active === 'link' && (
        <>
          <span className="where-val" title={url}>
            {host}/<b>{handle}</b>
          </span>
          <button type="button" className="btn btn-primary" onClick={() => copyText(url)} aria-live="polite">
            {copy === 'copied' ? t.where.copied : copy === 'failed' ? t.where.copyFailed : t.where.copy}
          </button>
        </>
      )}
      {active === 'readme' && embed && (
        <>
          <span className="where-val" title={embed}>
            {embed}
          </span>
          <button type="button" className="btn btn-primary" onClick={() => copyText(embed)} aria-live="polite">
            {copy === 'copied' ? t.where.copied : copy === 'failed' ? t.where.copyFailed : t.where.copy}
          </button>
        </>
      )}
      {active === 'widget' && (
        <>
          <span className="where-val" title={snippet}>
            {snippet.slice(0, cut)}
            <b>{handle}</b>
            {snippet.slice(cut + handle.length)}
          </span>
          <span className="soon">{t.where.soon}</span>
        </>
      )}
    </div>
  )
}
