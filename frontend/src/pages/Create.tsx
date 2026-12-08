import { useState } from 'react'
import { errorKey } from '../lib/contract'
import type { Phase } from '../lib/contract'
import { toUnits } from '../lib/format'
import { navigate } from '../lib/router'
import { claimHandle } from '../services/creators'
import { useI18n } from '../i18n'
import { useWallet } from '../wallet/useWallet'
import { AccountSetup, useAccount } from '../components/AccountSetup'

const HANDLE_RE = /^[a-z0-9_]{3,24}$/

export function Create() {
  const { t } = useI18n()
  const { account, refresh } = useAccount()
  const { wallet, connectExtension, connecting } = useWallet()
  // Registering still goes through a browser wallet: its account pays the fee.
  const cavosOnly = wallet?.kind === 'cavos'
  const [handle, setHandle] = useState(() => new URLSearchParams(window.location.search).get('handle') ?? '')
  const [price, setPrice] = useState(3)
  const [phase, setPhase] = useState<Phase | null>(null)
  const [error, setError] = useState<string | null>(null)

  const valid = HANDLE_RE.test(handle) && price > 0
  const ready = !!wallet && !cavosOnly && !!account?.exists && account.hasUsdc

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!wallet || cavosOnly || !valid) return
    setError(null)
    try {
      const claim = await claimHandle(wallet, handle, toUnits(price), setPhase)
      if (!claim.ok) return setError(t.create[claim.reason])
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

  return (
    <section className="section page-top">
      <div className="wrap form-page">
        <div className="form-intro">
          <h1 className="title">{t.create.title}</h1>
          <p className="lead">{t.create.lead}</p>
          <ul className="checklist">
            {t.create.checklist.map((x) => (
              <li key={x}>{x}</li>
            ))}
          </ul>
        </div>

        <div className="panel">
          {cavosOnly ? (
            <>
              <h2 className="panel-title">{t.create.walletFirst}</h2>
              <div className="setup">
                <p>{t.create.cavosNotYet}</p>
                <button type="button" className="btn btn-primary btn-block" onClick={connectExtension} disabled={connecting}>
                  {connecting ? t.nav.connecting : t.create.connectExtension}
                </button>
              </div>
            </>
          ) : !ready ? (
            <>
              <h2 className="panel-title">{t.create.walletFirst}</h2>
              <AccountSetup account={account} refresh={refresh} extensionOnly />
            </>
          ) : (
            <form onSubmit={submit} className="form">
              <label className="field">
                <span>{t.create.username}</span>
                <div className="field-prefix">
                  <span className="muted">coffeeonchain/</span>
                  <input
                    value={handle}
                    onChange={(e) => setHandle(e.target.value.toLowerCase().replace(/[^a-z0-9_]/g, '').slice(0, 24))}
                    placeholder={t.claim.placeholder}
                    autoFocus
                    required
                  />
                </div>
                <small className="muted">{t.create.usernameHelp}</small>
              </label>

              <label className="field">
                <span>{t.create.price}</span>
                <input type="number" min={0.5} max={100} step={0.5} value={price} onChange={(e) => setPrice(Number(e.target.value))} />
              </label>

              <button className="btn btn-primary btn-block btn-lg" disabled={!valid || !!phase}>
                {label}
              </button>
              {error && <p className="error">{error}</p>}
              <p className="fine">{t.create.profileNote}</p>
            </form>
          )}
        </div>
      </div>
    </section>
  )
}
