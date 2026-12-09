import { useEffect, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { USDC_FAUCET } from '../../../config'
import type { Tip } from '../../../api/tips'
import { errorKey } from '../../../lib/contract'
import type { Creator, ErrorKey, Phase, Support } from '../../../lib/contract'
import { money } from '../../../lib/format'
import { DEFAULT_LOOK, parseInitialCoffees } from '../../../lib/tipLook'
import { tipCreator } from '../../../services/tips'
import type { SentTip } from '../../../services/tips'
import { useWallet } from '../../../wallet/useWallet'
import { useI18n } from '../../../i18n'
import { AccountSetup, useAccount } from '../../../components/AccountSetup'
import { Icon } from '../../../components/Icon'
import { TipBox } from '../../../components/TipBox'
import type { PayMethod } from '../../../components/TipBox'
import { TipPass } from './TipPass'
import type { PassData } from './TipPass'

/** A tip that just went through on this page, as TipPanel reports it. */
export interface TipSent {
  /** The tip as it will show on the wall; null when its transaction hash is unknown. */
  tip: Tip | null
  untilIndexed: SentTip['untilIndexed']
}

/** The steps a tip goes through, as shown in the progress row. */
type TipStep = Phase | 'done'

export function TipPanel({
  owner,
  creator,
  name,
  subtitle,
  avatar,
  onSent,
}: {
  owner: string
  creator: Creator
  name: string
  subtitle: string
  avatar: ReactNode
  onSent: (sent: TipSent) => void
}) {
  const { t, lang } = useI18n()
  const { wallet, cavos } = useWallet()
  const address = wallet?.address ?? null
  const { account, loadFailed, refresh } = useAccount()
  const [coffees, setCoffees] = useState(() => parseInitialCoffees(window.location.search))
  useEffect(() => {
    const onPop = () => setCoffees(parseInitialCoffees(window.location.search))
    window.addEventListener('popstate', onPop)
    return () => window.removeEventListener('popstate', onPop)
  }, [])
  const [message, setMessage] = useState('')
  const [method, setMethod] = useState<PayMethod>('social')
  const [phase, setPhase] = useState<Phase | null>(null)
  const [error, setError] = useState<ErrorKey | null>(null)
  const [done, setDone] = useState<{ support?: Support; pass: PassData } | null>(null)
  const passRef = useRef<HTMLDivElement>(null)

  // The receipt can land below the fold: bring it into view and move focus
  // to it, so keyboard and screen reader users land on it too.
  useEffect(() => {
    const el = passRef.current
    if (!done || !el) return
    const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    el.scrollIntoView({ block: 'nearest', behavior: reduceMotion ? 'auto' : 'smooth' })
    el.focus({ preventScroll: true })
  }, [done])

  const amount = creator.price * BigInt(coffees)
  const ready = !!address && !!account?.exists && account.hasUsdc && account.usdc >= amount
  // Email or Google is only offered when Cavos is configured; the switch only
  // matters before connecting (after that the connected wallet pays).
  const payMethod: PayMethod = cavos ? method : 'wallet'

  async function tip() {
    if (!wallet) return
    setError(null)
    setDone(null)
    const sent = { coffees, amount, message: message.trim() }
    let result: SentTip
    try {
      result = await tipCreator(wallet, creator, amount, sent.message, setPhase)
    } catch (e) {
      console.error(`[creator] tipping @${creator.handle} failed`, e)
      setError(errorKey(e, wallet.kind))
      setPhase(null)
      return
    }
    // Confirmed on-chain: the receipt shows now. The wall, the totals and the
    // wallet balance update in the background, and a failure there must not
    // show as a failed tip.
    const at = new Date()
    const { hash } = result
    setDone({
      support: result.support,
      pass: { ...sent, handle: creator.handle, from: wallet.address, to: owner, at, hash, sponsored: !!wallet.sponsored },
    })
    setMessage('')
    setPhase(null)
    onSent({
      tip: hash
        ? { id: `pending:${hash}`, from: wallet.address, amount, coffees: sent.coffees, message: sent.message, at, txHash: hash }
        : null,
      untilIndexed: result.untilIndexed,
    })
    refresh().catch((err: unknown) => console.error('[creator] refreshing the wallet after a tip failed', err))
  }

  const payLabel = phase ? (
    <span className="pay-busy">
      <span className="spin" aria-hidden="true" />
      {phase === 'signing' ? t.creator.signing : phase === 'sending' ? t.creator.sending : t.creator.preparing}
    </span>
  ) : error ? (
    t.creator.retry
  ) : undefined

  // A sponsored wallet (Cavos) never asks for a signature: no "Sign" step.
  const steps: TipStep[] = wallet?.sponsored ? ['preparing', 'sending', 'done'] : ['preparing', 'signing', 'sending', 'done']
  const current = phase ? steps.indexOf(phase) : -1

  return (
    <div className="tip-aside">
      <TipBox
        name={name}
        handle={creator.handle}
        subtitle={subtitle}
        avatar={avatar}
        look={DEFAULT_LOOK}
        amountLabel={(n) => money(creator.price * BigInt(n), lang)}
        coffees={coffees}
        onCoffeesChange={setCoffees}
        message={message}
        onMessageChange={setMessage}
        messageHelp={t.creator.messageHelp}
        showMethod={!wallet && !!cavos}
        method={payMethod}
        onMethodChange={setMethod}
        onPay={() => void tip()}
        payLabel={payLabel}
        busy={!!phase}
        action={
          ready ? undefined : (
            <div className="tipw-setup">
              <AccountSetup account={account} refresh={refresh} loadFailed={loadFailed} needUsdc={amount} extensionOnly={payMethod === 'wallet'} />
            </div>
          )
        }
      >
        {phase && !done && (
          <ol className="pay-steps" aria-label={t.creator.stepsLabel}>
            {steps.map((s, i) => (
              <li key={s} className={i < current ? 'is-done' : i === current ? 'is-now' : undefined} aria-current={i === current ? 'step' : undefined}>
                {t.creator.steps[s]}
              </li>
            ))}
          </ol>
        )}
        {phase === 'signing' && (
          <p className="wallet-pop">
            <Icon name="wallet" />
            <span>{t.creator.walletPopup}</span>
          </p>
        )}
        {error === 'rejected' ? (
          // Cancelling is a choice, not a failure: say so plainly.
          <div className="notice is-info" role="status">
            <Icon name="info" />
            <span>{t.creator.cancelled}</span>
          </div>
        ) : (
          error && (
            <div className="notice is-err" role="alert">
              <Icon name="alert" />
              <span>{t.errors[error]}</span>
            </div>
          )
        )}
        {error === 'balance' && (
          <div className="notice is-info">
            <Icon name="info" />
            <span>
              {t.creator.noFunds[0]}
              <a href={USDC_FAUCET} target="_blank" rel="noreferrer">
                {t.creator.noFunds[1]}
              </a>
              {t.creator.noFunds[2]}
            </span>
          </div>
        )}
        <p className="tipw-fine">{t.creator.fine(creator.handle)}</p>
      </TipBox>

      <div className="done-wrap" aria-live="polite">
        {done && (
          <>
            <div className="notice is-ok">
              <Icon name="check" />
              <span>
                {done.support ? t.creator.done(done.support.coffees, creator.handle) : t.creator.doneSent(creator.handle)}
              </span>
            </div>
            {/* Keyed by the tip, so the entrance plays once per receipt. */}
            <div key={done.pass.hash ?? done.pass.at.getTime()} ref={passRef} className="pass-in" tabIndex={-1}>
              <TipPass pass={done.pass} />
            </div>
          </>
        )}
      </div>
    </div>
  )
}
