import { useId } from 'react'
import { txUrl } from '../../../config'
import type { Tip } from '../../../api/tips'
import { ago, dateTime, shortAddress, usdc } from '../../../lib/format'
import { useI18n } from '../../../i18n'
import { Icon } from '../../../components/Icon'

/** Recent tips read from the network, newest first. The one just sent is highlighted. */
export function Wall({ tips, freshTx }: { tips: Tip[] | null; freshTx: string | null }) {
  const { t, lang } = useI18n()
  const headingId = useId()
  return (
    <section className="card wallc" aria-labelledby={headingId}>
      <div className="card-head">
        <h2 className="card-title" id={headingId}>
          {t.creator.wall}
        </h2>
        <span className="fine">{t.creator.wallNote}</span>
      </div>
      {tips === null && <p className="muted">{t.creator.wallLoading}</p>}
      {tips?.length === 0 && (
        <div className="wall-empty">
          <Icon name="cup" />
          <p>{t.creator.wallEmpty}</p>
        </div>
      )}
      {tips && tips.length > 0 && (
        <ul className="wall-rows">
          {tips.map((tip) => (
            <li key={tip.id} className={`wall-row ${tip.txHash === freshTx ? 'is-new' : ''}`}>
              <span className="wcup">
                <Icon name="cup" />
                <b aria-hidden="true">{tip.coffees}</b>
                <span className="sr-only">{t.demo.coffees(tip.coffees)}</span>
              </span>
              <div className="wall-main">
                {tip.message ? <p className="wall-msg">{tip.message}</p> : <p className="wall-msg is-none">{t.ticket.noMessage}</p>}
                <p className="wall-meta">
                  {shortAddress(tip.from)} · {ago(tip.at, lang) ?? t.ticket.justNow}
                </p>
              </div>
              <p className="wall-amt">
                {usdc(tip.amount)}
                <span className="sr-only"> USDC</span>
                <a
                  href={txUrl(tip.txHash)}
                  target="_blank"
                  rel="noreferrer"
                  aria-label={t.creator.viewTipTx(usdc(tip.amount), shortAddress(tip.from), dateTime(tip.at, lang))}
                >
                  {t.creator.txShort}
                </a>
              </p>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}
