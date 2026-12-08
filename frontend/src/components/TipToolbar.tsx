import { useI18n } from '../i18n'
import { TIP_ACCENTS, TIP_BANNERS } from '../lib/tipLook'
import type { TipLook } from '../lib/tipLook'

/**
 * Customisation bar for a tip box: accent colour, banner, and switches for
 * the message field and the wall peek. Visual only: the parent keeps the
 * look in local state and nothing is saved.
 */
export function TipToolbar({ look, onChange }: { look: TipLook; onChange: (look: TipLook) => void }) {
  const { t } = useI18n()
  const m = t.tipbox.customize
  return (
    <div className="toolbar" role="group" aria-label={m.label}>
      <div className="tb-group" role="group" aria-label={m.color}>
        <span className="tb-k" aria-hidden="true">
          {m.color}
        </span>
        <div className="sw">
          {TIP_ACCENTS.map((a) => (
            <button
              key={a.id}
              type="button"
              style={{ background: a.color }}
              aria-label={m.accents[a.id]}
              aria-pressed={look.accent === a.id}
              onClick={() => onChange({ ...look, accent: a.id })}
            />
          ))}
        </div>
      </div>
      <div className="tb-group" role="group" aria-label={m.banner}>
        <span className="tb-k" aria-hidden="true">
          {m.banner}
        </span>
        <div className="bn">
          {TIP_BANNERS.map((b) => (
            <button
              key={b}
              type="button"
              className={`banner is-${b}`}
              aria-label={m.banners[b]}
              aria-pressed={look.banner === b}
              onClick={() => onChange({ ...look, banner: b })}
            />
          ))}
        </div>
      </div>
      <div className="tb-group tb-tg">
        <Switch label={m.message} on={look.showMessage} onToggle={() => onChange({ ...look, showMessage: !look.showMessage })} />
        <Switch label={m.wall} on={look.showWall} onToggle={() => onChange({ ...look, showWall: !look.showWall })} />
      </div>
    </div>
  )
}

/** On/off switch with its label before the track. */
export function Switch({ label, on, onToggle }: { label: string; on: boolean; onToggle: () => void }) {
  return (
    <button type="button" className="tg" role="switch" aria-checked={on} onClick={onToggle}>
      {label}
      <i aria-hidden="true" />
    </button>
  )
}
