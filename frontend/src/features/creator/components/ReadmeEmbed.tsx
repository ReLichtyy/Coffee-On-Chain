import { useEffect, useState } from 'react'
import { API_URL } from '../../../config'
import { useI18n } from '../../../i18n'
import { buttonSvgUrl, cardSvgUrl, DEFAULT_LOOK, README_BUTTON_AMOUNTS, readmeEmbedSnippet, TIP_ACCENTS, TIP_BANNERS } from '../../../lib/tipLook'
import type { TipLook } from '../../../lib/tipLook'
import { Switch } from '../../../components/TipToolbar'

type CopyState = 'idle' | 'copied' | 'failed'

/**
 * Live Markdown / GitHub README embed preview and copy bar for a creator card
 * (`GET /api/creators/{handle}/card.svg`). When `look` is passed, it mirrors
 * the parent's toolbar (owner's `BoxPreview`); otherwise it renders its own
 * compact customizer inside a disclosure so any visitor can preview and copy.
 */
export function ReadmeEmbed({
  handle,
  look: controlledLook,
  collapsible = false,
}: {
  handle: string
  look?: TipLook
  collapsible?: boolean
}) {
  const { t, lang } = useI18n()
  const [localLook, setLocalLook] = useState<TipLook>({ ...DEFAULT_LOOK, showWall: true })
  const [open, setOpen] = useState(!collapsible)
  const [copy, setCopy] = useState<CopyState>('idle')
  const look = controlledLook ?? localLook
  const m = t.creator.embed
  const cm = t.tipbox.customize

  const svgUrl = cardSvgUrl(API_URL, handle, look, lang)
  const snippet = readmeEmbedSnippet(window.location.origin, API_URL, handle, look, lang)

  useEffect(() => {
    if (copy === 'idle') return
    const id = window.setTimeout(() => setCopy('idle'), 1800)
    return () => window.clearTimeout(id)
  }, [copy])

  function copySnippet() {
    if (!navigator.clipboard) {
      setCopy('failed')
      return
    }
    navigator.clipboard.writeText(snippet).then(
      () => setCopy('copied'),
      () => setCopy('failed'),
    )
  }

  const body = (
    <div className="embed-body">
      <p className="form-lead">{m.lead}</p>
      {controlledLook === undefined && (
        <div className="toolbar embed-tb" role="group" aria-label={cm.label}>
          <div className="tb-group" role="group" aria-label={cm.color}>
            <span className="tb-k" aria-hidden="true">
              {cm.color}
            </span>
            <div className="sw">
              {TIP_ACCENTS.map((a) => (
                <button
                  key={a.id}
                  type="button"
                  style={{ background: a.color }}
                  aria-label={cm.accents[a.id]}
                  aria-pressed={localLook.accent === a.id}
                  onClick={() => setLocalLook({ ...localLook, accent: a.id })}
                />
              ))}
            </div>
          </div>
          <div className="tb-group" role="group" aria-label={cm.banner}>
            <span className="tb-k" aria-hidden="true">
              {cm.banner}
            </span>
            <div className="bn">
              {TIP_BANNERS.map((b) => (
                <button
                  key={b}
                  type="button"
                  className={`banner is-${b}`}
                  aria-label={cm.banners[b]}
                  aria-pressed={localLook.banner === b}
                  onClick={() => setLocalLook({ ...localLook, banner: b })}
                />
              ))}
            </div>
          </div>
          <div className="tb-group tb-tg">
            <Switch
              label={cm.wall}
              on={localLook.showWall}
              onToggle={() => setLocalLook({ ...localLook, showWall: !localLook.showWall })}
            />
          </div>
        </div>
      )}
      {open && (
        <div className="embed-preview">
          <img className="embed-img" src={svgUrl} alt={m.previewAlt(handle)} loading="lazy" />
          <div className="embed-btns">
            {README_BUTTON_AMOUNTS.map((n) => (
              <img
                key={n}
                className="embed-btn-img"
                src={buttonSvgUrl(API_URL, handle, n, look.accent, lang)}
                alt={t.demo.coffees(n)}
                loading="lazy"
              />
            ))}
          </div>
        </div>
      )}
      <div className="embed-code">
        <code title={snippet}>{snippet}</code>
      </div>
      <div className="embed-actions">
        <button type="button" className="btn btn-primary" onClick={copySnippet} aria-live="polite">
          {copy === 'copied' ? t.where.copied : copy === 'failed' ? t.where.copyFailed : m.copyMarkdown}
        </button>
        <a className="link" href={svgUrl} target="_blank" rel="noreferrer">
          {m.openSvg} ↗
        </a>
      </div>
    </div>
  )

  if (collapsible) {
    return (
      <details
        className="card form embed-card"
        open={open}
        onToggle={(e) => setOpen(e.currentTarget.open)}
      >
        <summary className="embed-summary">
          <span>{m.title}</span>
          <span className="fine">{m.customize}</span>
        </summary>
        {body}
      </details>
    )
  }

  return <div className="embed-inline">{body}</div>
}
