import { useId, useState } from 'react'
import { errorKey } from '../../../lib/contract'
import type { Phase } from '../../../lib/contract'
import { shortAddress, toUnits } from '../../../lib/format'
import { rememberClaimedHandle } from '../../../lib/ownHandle'
import { navigate } from '../../../lib/router'
import { claimHandle } from '../../../services/creators'
import { useI18n } from '../../../i18n'
import { useWallet } from '../../../wallet/useWallet'
import { AccountSetup, useAccount } from '../../../components/AccountSetup'
import { Backdrop } from '../../../components/Backdrop'
import { Icon } from '../../../components/Icon'
import { Reveal } from '../../../components/Reveal'
import { TipStage } from '../../../components/TipStage'
import { HANDLE_RE } from '../../../lib/handle'
import { Step } from '../components/Step'
import { createSteps } from '../steps'

const PRICE_MIN = 0.5
const PRICE_MAX = 100
const PRICE_STEP = 0.5

export function CreatePage() {
  const { t } = useI18n()
  const { account, loadFailed, refresh } = useAccount()
  const { wallet } = useWallet()
  const [handle, setHandle] = useState(() => new URLSearchParams(window.location.search).get('handle') ?? '')
  const [price, setPrice] = useState(3)
  const [phase, setPhase] = useState<Phase | null>(null)
  const [error, setError] = useState<string | null>(null)
  const handleId = useId()
  const priceId = useId()

  const valid = HANDLE_RE.test(handle) && price > 0
  // Any wallet can register: a browser wallet signs, a Cavos wallet has its relayer submit it.
  const { walletOk, accountOk, sponsored, states } = createSteps(wallet, account)
  const ready = accountOk

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!wallet || !valid) return
    setError(null)
    try {
      const claim = await claimHandle(wallet, handle, toUnits(price), setPhase)
      if (!claim.ok) return setError(t.create[claim.reason])
      // The nav's owner lookup can lag the claim: tell it the new page now.
      rememberClaimedHandle(wallet.address, handle)
      navigate(`/${handle}`)
    } catch (err) {
      console.error(`[create] claiming @${handle} failed`, err)
      setError(t.errors[errorKey(err, wallet.kind)])
    } finally {
      setPhase(null)
    }
  }

  const label =
    phase === 'signing' ? t.create.signing : phase === 'sending' ? t.create.creating : phase ? t.create.checking : t.create.submit

  /** Moves the price one step, kept inside the limits and on the 0.5 grid. */
  const nudge = (dir: 1 | -1) =>
    setPrice((p) => {
      const base = Number.isFinite(p) ? p : PRICE_MIN
      return Math.min(PRICE_MAX, Math.max(PRICE_MIN, Math.round((base + dir * PRICE_STEP) / PRICE_STEP) * PRICE_STEP))
    })

  // The preview follows the form: the username typed so far and the price.
  const previewHandle = handle || t.claim.placeholder
  const previewPrice = Number.isFinite(price) && price > 0 ? price : 0

  return (
    <div className="flow">
      <Backdrop />
      <div className="wrap board">
        <div className="create">
          <Reveal className="create-copy" stagger>
            <h1>
              {t.create.title[0]}
              <em>{t.create.title[1]}</em>
              {t.create.title[2]}
            </h1>
            <p className="create-lead">{t.create.lead}</p>
            <div className="preview-l">
              <p className="state-t">{t.create.preview}</p>
              <TipStage
                flat
                name={`@${previewHandle}`}
                handle={previewHandle}
                subtitle={t.create.previewLater}
                price={previewPrice}
                demoNote={t.create.previewPayNote}
              />
            </div>
          </Reveal>

          <Reveal as="ol" className="card wizard" aria-label={t.create.stepsLabel} delay={2}>
            <Step
              n={1}
              state={states.wallet}
              title={t.create.stepWallet}
              chip={
                wallet && (
                  <span className="chip">
                    <span className="dot" aria-hidden="true" />
                    <span className="mono">{shortAddress(wallet.address)}</span>
                  </span>
                )
              }
            >
              {!wallet && <AccountSetup account={account} refresh={refresh} loadFailed={loadFailed} />}
            </Step>

            <Step n={2} state={states.account} title={t.create.stepAccount} chip={accountOk && <span className="chip">{t.create.testnet}</span>}>
              {walletOk && !accountOk && <AccountSetup account={account} refresh={refresh} loadFailed={loadFailed} />}
            </Step>

            <Step n={3} state={states.page} title={t.create.stepPage}>
              {ready && (
                <form onSubmit={submit} className="create-form">
                  <label className="label" htmlFor={handleId}>
                    {t.create.username}
                  </label>
                  <div className="pre-input">
                    <span aria-hidden="true">{window.location.host}/</span>
                    <input
                      id={handleId}
                      value={handle}
                      onChange={(e) => setHandle(e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, '').slice(0, 24))}
                      placeholder={t.claim.placeholder}
                      aria-describedby={`${handleId}-help`}
                      autoFocus
                      required
                    />
                  </div>
                  <p className="help" id={`${handleId}-help`}>
                    {t.create.usernameHelp}
                  </p>

                  <label className="label" htmlFor={priceId}>
                    {t.create.price}
                  </label>
                  <div className="row2">
                    <div className="stepper">
                      <button type="button" aria-label={t.create.priceDown} onClick={() => nudge(-1)} disabled={!!phase || price <= PRICE_MIN}>
                        −
                      </button>
                      <input
                        id={priceId}
                        type="number"
                        inputMode="decimal"
                        min={PRICE_MIN}
                        max={PRICE_MAX}
                        step={PRICE_STEP}
                        value={price}
                        onChange={(e) => setPrice(Number(e.target.value))}
                        aria-describedby={`${priceId}-help`}
                      />
                      <button type="button" aria-label={t.create.priceUp} onClick={() => nudge(1)} disabled={!!phase || price >= PRICE_MAX}>
                        +
                      </button>
                    </div>
                    <p className="fine" id={`${priceId}-help`}>
                      {t.create.priceHelp}
                    </p>
                  </div>

                  <button className="btn btn-primary btn-block btn-lg" disabled={!valid || !!phase}>
                    {label}
                  </button>
                  {error && (
                    <div className="notice is-err" role="alert">
                      <Icon name="alert" />
                      <span>{error}</span>
                    </div>
                  )}
                  <p className="tipw-fine">{sponsored ? t.create.fineSponsored : t.create.fine}</p>
                </form>
              )}
            </Step>
          </Reveal>
        </div>
      </div>
    </div>
  )
}
