import { useState } from 'react'
import { errorKey, loadCreator, registerCreator, resolveHandle } from '../lib/contract'
import type { Phase } from '../lib/contract'
import { toUnits } from '../lib/format'
import { navigate } from '../lib/router'
import { useI18n } from '../i18n'
import { AccountSetup, useAccount } from '../components/AccountSetup'

const HANDLE_RE = /^[a-z0-9_]{3,24}$/

export function Create() {
  const { t } = useI18n()
  const { address, account, refresh } = useAccount()
  const [handle, setHandle] = useState(() => new URLSearchParams(window.location.search).get('handle') ?? '')
  const [price, setPrice] = useState(3)
  const [phase, setPhase] = useState<Phase | null>(null)
  const [error, setError] = useState<string | null>(null)

  const valid = HANDLE_RE.test(handle) && price > 0
  const ready = !!address && !!account?.exists && account.hasUsdc

  async function submit(e: React.FormEvent) {
    e.preventDefault()
    if (!address || !valid) return
    setError(null)
    try {
      setPhase('preparing')
      if (await loadCreator(address)) return setError(t.create.alreadyHas)
      if (await resolveHandle(handle)) return setError(t.create.taken)
      await registerCreator(address, handle, toUnits(price), setPhase)
      navigate(`/${handle}`)
    } catch (err) {
      setError(t.errors[errorKey(err)])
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
          {!ready ? (
            <>
              <h2 className="panel-title">{t.create.walletFirst}</h2>
              <AccountSetup account={account} refresh={refresh} />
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
