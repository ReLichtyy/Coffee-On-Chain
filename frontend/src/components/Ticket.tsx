import { txUrl } from '../config'
import { ago, shortAddress } from '../lib/format'
import { useI18n } from '../i18n'
import { Stamp } from './Art'

/**
 * The receipt: every tip is shown as a coffee-shop ticket with its
 * transaction hash. It's the visual motif of the whole brand.
 */
export interface TicketData {
  from: string
  coffees: number
  amount: string
  message: string
  at?: Date
  txHash?: string
}

export function Ticket({ t, fresh = false, demo = false }: { t: TicketData; fresh?: boolean; demo?: boolean }) {
  const { t: m, lang } = useI18n()
  return (
    <article className={`ticket ${fresh ? 'is-fresh' : ''}`}>
      {fresh && <Stamp label="on-chain" />}
      <div className="ticket-top">
        <span className="ticket-cups" aria-label={`${t.coffees}`}>
          {Array.from({ length: Math.min(t.coffees, 5) }, (_, i) => (
            <Cup key={i} />
          ))}
          {t.coffees > 5 && <span className="ticket-more">+{t.coffees - 5}</span>}
        </span>
        <span className="ticket-amount">{t.amount} USDC</span>
      </div>
      {t.message ? <p className="ticket-msg">{t.message}</p> : <p className="ticket-msg is-empty">{m.ticket.noMessage}</p>}
      <div className="ticket-meta">
        <span>{shortAddress(t.from)}</span>
        <span>{(t.at && ago(t.at, lang)) ?? m.ticket.justNow}</span>
      </div>
      <div className="ticket-tear" aria-hidden="true" />
      <div className="ticket-foot">
        {t.txHash && !demo ? (
          <a href={txUrl(t.txHash)} target="_blank" rel="noreferrer">
            tx {t.txHash.slice(0, 10)}… {m.ticket.verify}
          </a>
        ) : (
          <span>{demo ? m.ticket.demo : m.ticket.confirming}</span>
        )}
      </div>
    </article>
  )
}

export function Cup({ size = 16 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true" className="cup">
      <path d="M4 9h12v5a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5V9Z" fill="currentColor" />
      <path d="M16 10.5h1.5a2.5 2.5 0 0 1 0 5H16" fill="none" stroke="currentColor" strokeWidth="2" />
    </svg>
  )
}
