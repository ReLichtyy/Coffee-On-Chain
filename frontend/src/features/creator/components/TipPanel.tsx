import { useEffect, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { USDC_FAUCET } from '../../../config'
import type { Tip } from '../../../api/tips'
import { errorKey } from '../../../lib/contract'
import type { Creator, ErrorKey, Phase, Support } from '../../../lib/contract'
import { money } from '../../../lib/format'
import { DEFAULT_LOOK, parseInitialCoffees } from '../../../lib/tipLook'
import type { TipLook } from '../../../lib/tipLook'
import {
  clearLoadedHeroSetup,
  clearPendingHeroSetup,
  peekPendingHeroSetup,
  savePendingHeroSetup,
} from '../../../lib/heroSetup'
import { linkProps } from '../../../lib/router'
import { tipCreator } from '../../../services/tips'
import type { SentTip } from '../../../services/tips'
import { useWallet } from '../../../wallet/useWallet'
import { useI18n } from '../../../i18n'
import { AccountSetup, useAccount } from '../../../components/AccountSetup'
import { Icon } from '../../../components/Icon'
import { TipBox } from '../../../components/TipBox'
import type { PayMethod, WallPeekRow } from '../../../components/TipBox'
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
  look = DEFAULT_LOOK,
  wall,
  initialCoffees,
  deferSetup = false,
  startSetup = false,
  afterReceipt,
}: {
  owner: string
  creator: Creator
  name: string
  subtitle: string
  avatar: ReactNode
  onSent: (sent: TipSent) => void
  look?: TipLook
  wall?: WallPeekRow[]
  initialCoffees?: number
  /** Keep the pay button visible until clicked when the wallet isn't ready yet (used on the home hero). */
  deferSetup?: boolean
  /** Open the deferred setup right away on mount (e.g. visitor clicked pay while the creator loaded). */
  startSetup?: boolean
  /** Extra content under the receipt pass (e.g. link to the creator's full page from the home hero). */
  afterReceipt?: ReactNode
}) {
  const { t, lang } = useI18n()
  const { wallet, cavos } = useWallet()
  const address = wallet?.address ?? null
  const isOwner = !!wallet && wallet.address === owner
  const { account, loadFailed, refresh } = useAccount()
  const [coffees, setCoffees] = useState(() => initialCoffees ?? parseInitialCoffees(window.location.search))
  useEffect(() => {
    if (initialCoffees !== undefined) return
    const onPop = () => setCoffees(parseInitialCoffees(window.location.search))
    window.addEventListener('popstate', onPop)
    return () => window.removeEventListener('popstate', onPop)
  }, [initialCoffees])
  const [message, setMessage] = useState('')
  const [method, setMethod] = useState<PayMethod>('social')
  const [phase, setPhase] = useState<Phase | null>(null)
  const [error, setError] = useState<ErrorKey | null>(null)
  const [selfTipAddress, setSelfTipAddress] = useState<string | null>(null)
  const [setupOpen, setSetupOpen] = useState(() => deferSetup && (startSetup || peekPendingHeroSetup(creator.handle)))
  const [done, setDone] = useState<{ support?: Support; pass: PassData } | null>(null)
  const passRef = useRef<HTMLDivElement>(null)
  const unloading = useRef(false)
  const selfTipTried = isOwner && selfTipAddress === address

  // Keep a deferred setup open across a full-page redirect (Cavos Google OAuth),
  // but clear it on plain SPA navigation so revisiting starts compact again.
  useEffect(() => {
    if (!deferSetup) return
    const onPageHide = () => {
      unloading.current = true
    }
    window.addEventListener('pagehide', onPageHide)
    return () => {
      window.removeEventListener('pagehide', onPageHide)
      if (!unloading.current) {
        clearLoadedHeroSetup()
        clearPendingHeroSetup()
      }
    }
  }, [deferSetup])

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
  const ready = !!address && !isOwner && !!account?.exists && account.hasUsdc && account.usdc >= amount
  // Email or Google is only offered when Cavos is configured; the switch only
  // matters before connecting (after that the connected wallet pays).
  const payMethod: PayMethod = cavos ? method : 'wallet'
  const showSetup = !isOwner && !ready && (!deferSetup || setupOpen)

  useEffect(() => {
    if (!deferSetup) return
    if (setupOpen && !ready && !isOwner) {
      savePendingHeroSetup(creator.handle)
    } else {
      clearPendingHeroSetup()
      if (ready) clearLoadedHeroSetup()
    }
  }, [deferSetup, setupOpen, ready, isOwner, creator.handle])

  async function tip() {
    if (!wallet || isOwner) return
    setError(null)
    setDone(null)
    const sent = { coffees, amount, message: look.showMessage ? message.trim() : '' }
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

  function handlePay() {
    if (isOwner) {
      setSelfTipAddress(address)
      return
    }
    if (!ready) {
      if (deferSetup) setSetupOpen(true)
      return
    }
    void tip()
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
        look={look}
        wall={wall}
        amountLabel={(n) => money(creator.price * BigInt(n), lang)}
        coffees={coffees}
        onCoffeesChange={setCoffees}
        message={message}
        onMessageChange={setMessage}
        messageHelp={t.creator.messageHelp}
        showMethod={!wallet && !!cavos}
        method={payMethod}
        onMethodChange={setMethod}
        onPay={handlePay}
        payLabel={payLabel}
        busy={!!phase}
        action={
          showSetup ? (
            <div className="tipw-setup">
              <AccountSetup account={account} refresh={refresh} loadFailed={loadFailed} needUsdc={amount} extensionOnly={payMethod === 'wallet'} />
              {deferSetup && (
                <button type="button" className="link tipw-setup-back" onClick={() => setSetupOpen(false)}>
                  {t.tipbox.backToBox}
                </button>
              )}
            </div>
          ) : undefined
        }
      >
        {selfTipTried && isOwner && (
          <div className="notice is-info" role="status">
            <Icon name="info" />
            <span>
              {t.errors.SelfTip}{' '}
              <a className="link" {...linkProps(`/${creator.handle}`)}>
                {t.hero.openDemoPage(creator.handle)}
              </a>
            </span>
          </div>
        )}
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
            {afterReceipt}
          </>
        )}
      </div>
    </div>
  )
}
