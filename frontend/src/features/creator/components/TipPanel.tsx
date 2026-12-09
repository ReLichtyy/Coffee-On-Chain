import { useEffect, useState } from 'react'
import type { ReactNode } from 'react'
import { USDC_FAUCET } from '../../../config'
import { errorKey } from '../../../lib/contract'
import type { Creator, ErrorKey, Phase, Support } from '../../../lib/contract'
import { usdc } from '../../../lib/format'
import { DEFAULT_LOOK, parseInitialCoffees } from '../../../lib/tipLook'
import { tipCreator } from '../../../services/tips'
import { useWallet } from '../../../wallet/useWallet'
import { useI18n } from '../../../i18n'
import { AccountSetup, useAccount } from '../../../components/AccountSetup'
import { Icon } from '../../../components/Icon'
import { TipBox } from '../../../components/TipBox'
import type { PayMethod } from '../../../components/TipBox'
import { TipPass } from './TipPass'
import type { PassData } from './TipPass'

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
  onSent: (hash?: string) => Promise<void>
}) {
  const { t } = useI18n()
  const { wallet, cavos } = useWallet()
  const address = wallet?.address ?? null
  const { account, refresh } = useAccount()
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

  const amount = creator.price * BigInt(coffees)
  const amountNum = Number(usdc(amount))
  const ready = !!address && !!account?.exists && account.hasUsdc && account.usdc >= amountNum
  // Email or Google is only offered when Cavos is configured; the switch only
  // matters before connecting (after that the connected wallet pays).
  const payMethod: PayMethod = cavos ? method : 'wallet'

  async function tip() {
    if (!wallet) return
    setError(null)
    setDone(null)
    const sent = { coffees, amount: usdc(amount), message: message.trim() }
    let hash: string | undefined
    try {
      const result = await tipCreator(wallet, creator, amount, sent.message, setPhase)
      hash = result.hash
      setDone({
        support: result.support,
        pass: { ...sent, handle: creator.handle, from: wallet.address, to: owner, at: new Date(), hash, sponsored: !!wallet.sponsored },
      })
      setMessage('')
    } catch (e) {
      console.error(`[creator] tipping @${creator.handle} failed`, e)
      setError(errorKey(e, wallet.kind))
      setPhase(null)
      return
    }
    // The tip is already on-chain: a failed refresh must not show as a failed tip.
    try {
      await Promise.all([
        onSent(hash),
        refresh().catch((err: unknown) => console.error('[creator] refreshing the wallet after a tip failed', err)),
      ])
    } finally {
      setPhase(null)
    }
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
        amountLabel={(n) => usdc(creator.price * BigInt(n))}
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
              <AccountSetup account={account} refresh={refresh} needUsdc={amountNum} extensionOnly={payMethod === 'wallet'} />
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
        {error && (
          <div className="notice is-err" role="alert">
            <Icon name="alert" />
            <span>{t.errors[error]}</span>
          </div>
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
            <TipPass pass={done.pass} />
          </>
        )}
      </div>
    </div>
  )
}
