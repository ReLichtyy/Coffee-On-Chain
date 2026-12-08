import { useEffect, useState } from 'react'
import { useI18n } from '../i18n'
import { widgetSnippet } from '../lib/tipLook'

type Where = 'link' | 'widget'
type CopyState = 'idle' | 'copied' | 'failed'

/**
 * Where a creator page lives: its link, with a copy button. `widget` adds a
 * Widget tab that previews the embed snippet marked as coming soon (phase 2,
 * widget.js does not exist yet). Only the home demo shows that tab; real
 * pages show the link alone.
 */
export function WhereBar({ handle, widget = false }: { handle: string; widget?: boolean }) {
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

  function copyLink() {
    if (!navigator.clipboard) {
      console.error('[where] the clipboard API is not available; cannot copy', url)
      setCopy('failed')
      return
    }
    navigator.clipboard.writeText(url).then(
      () => setCopy('copied'),
      (err: unknown) => {
        console.error('[where] copying the page link failed', err)
        setCopy('failed')
      },
    )
  }

  const snippet = widgetSnippet(host, handle)
  const cut = snippet.lastIndexOf(handle)

  return (
    <div className="where" role="group" aria-label={t.where.label}>
      {widget && (
        <div className="where-tabs">
          {(['link', 'widget'] as const).map((w) => (
            <button key={w} type="button" aria-pressed={where === w} onClick={() => setWhere(w)}>
              {t.where[w]}
            </button>
          ))}
        </div>
      )}
      {where === 'link' ? (
        <>
          <span className="where-val" title={url}>
            {host}/<b>{handle}</b>
          </span>
          <button type="button" className="btn btn-primary" onClick={copyLink} aria-live="polite">
            {copy === 'copied' ? t.where.copied : copy === 'failed' ? t.where.copyFailed : t.where.copy}
          </button>
        </>
      ) : (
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
