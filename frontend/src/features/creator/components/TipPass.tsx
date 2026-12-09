import { txUrl } from '../../../config'
import { useI18n } from '../../../i18n'
import { dateTime, money, shortAddress } from '../../../lib/format'
import { Icon } from '../../../components/Icon'
import { LogoMark } from '../../../components/Logo'

/** What the pass shows: the tip as it was sent, kept after the form resets. */
export interface PassData {
  /** Token units; formatted in the reader's locale when shown. */
  amount: bigint
  coffees: number
  handle: string
  message: string
  from: string
  to: string
  at: Date
  /** Missing when a sponsored tip went through but its hash could not be read. */
  hash?: string
  /** Paid through Cavos: the network fee was covered for the supporter. */
  sponsored: boolean
}

/**
 * The receipt of a tip that went through: amount on top, the people and the
 * costs in the middle, and a detachable stub with the transaction to verify.
 */
export function TipPass({ pass }: { pass: PassData }) {
  const { t, lang } = useI18n()
  const p = t.creator.pass
  return (
    <article className="pass" aria-label={p.label}>
      <div className="pass-main">
        <div className="pass-top">
          <div className="pass-brand">
            <span className="pass-logo">
              <LogoMark size={22} onDark />
              <span className="logo-word">
                Coffee<span>OnChain</span>
              </span>
            </span>
            <span className="ok-chip">
              <Icon name="tick" />
              {p.onChain}
            </span>
          </div>
          <p className="pass-amt">
            <b>{money(pass.amount, lang)}</b>
            <span>USDC</span>
          </p>
          <p className="pass-for">
            {p.forWho(pass.coffees)} <b>@{pass.handle}</b>
          </p>
        </div>
        <div className="pass-body">
          {pass.message && <p className="pass-msg">“{pass.message}”</p>}
          <dl className="pf">
            <div>
              <dt>{p.from}</dt>
              <dd>{shortAddress(pass.from)}</dd>
            </div>
            <div>
              <dt>{p.to}</dt>
              <dd>{shortAddress(pass.to)}</dd>
            </div>
          </dl>
          <dl className="pass-cost">
            <div>
              <dt>{p.network}</dt>
              <dd>{pass.sponsored ? p.networkSponsored : p.networkWallet}</dd>
            </div>
            <div>
              <dt>{p.fee}</dt>
              <dd className="zero">{money(0n, lang)} USDC</dd>
            </div>
          </dl>
        </div>
      </div>
      <div className="pass-stub">
        <span className="stub-k">
          <time dateTime={pass.at.toISOString()}>{dateTime(pass.at, lang)}</time>
        </span>
        {pass.hash ? (
          <>
            <p className="stub-v" title={pass.hash}>
              <span className="sr-only">{p.tx}: </span>
              {pass.hash.slice(0, 6)}…{pass.hash.slice(-6)}
            </p>
            <a className="stub-l" href={txUrl(pass.hash)} target="_blank" rel="noreferrer">
              {p.verify} ↗
            </a>
          </>
        ) : (
          <p className="stub-v">{t.ticket.confirming}</p>
        )}
      </div>
    </article>
  )
}
