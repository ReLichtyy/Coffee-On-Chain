import { useCallback, useEffect, useState } from 'react'
import { USDC_FAUCET } from '../config'
import { errorKey } from '../lib/contract'
import type { ErrorKey, Phase } from '../lib/contract'
import { addUsdcTrustline, fundWithFriendbot, loadAccount } from '../services/account'
import type { Account } from '../services/account'
import { useWallet } from '../wallet/useWallet'
import { useI18n } from '../i18n'

/** Loads the connected wallet's account (exists, USDC trustline, balances). */
export function useAccount() {
  const { address } = useWallet()
  const [account, setAccount] = useState<Account | null>(null)
  const refresh = useCallback(async () => {
    setAccount(address ? await loadAccount(address) : null)
  }, [address])
  useEffect(() => {
    let live = true
    if (address) loadAccount(address).then((a) => live && setAccount(a))
    return () => {
      live = false
    }
  }, [address])
  return { address, account: address ? account : null, refresh }
}

/**
 * Walks the wallet up to being able to use USDC on testnet: connected,
 * account activated and USDC trustline added. `needUsdc` also asks for balance.
 * Renders nothing once everything is in place.
 */
export function AccountSetup({
  account,
  refresh,
  needUsdc = 0,
}: {
  account: Account | null
  refresh: () => Promise<void>
  needUsdc?: number
}) {
  const { t } = useI18n()
  const { address, connect, connecting } = useWallet()
  const [busy, setBusy] = useState<Phase | 'activating' | null>(null)
  const [error, setError] = useState<ErrorKey | null>(null)

  async function run(fn: () => Promise<unknown>) {
    setError(null)
    try {
      await fn()
      await refresh()
    } catch (e) {
      setError(errorKey(e))
    } finally {
      setBusy(null)
    }
  }

  const errorLine = error && <p className="error">{t.errors[error]}</p>

  if (!address)
    return (
      <div className="setup">
        <p>{t.setup.connect}</p>
        <button className="btn btn-primary btn-block" onClick={connect} disabled={connecting}>
          {connecting ? t.nav.connecting : t.setup.connectBtn}
        </button>
      </div>
    )

  if (!account) return <div className="setup muted">{t.setup.checking}</div>

  if (!account.exists)
    return (
      <div className="setup">
        <p>{t.setup.activate}</p>
        <button
          className="btn btn-primary btn-block"
          disabled={!!busy}
          onClick={() => {
            setBusy('activating')
            run(() => fundWithFriendbot(address))
          }}
        >
          {busy ? t.setup.activating : t.setup.activateBtn}
        </button>
        {errorLine}
      </div>
    )

  if (!account.hasUsdc)
    return (
      <div className="setup">
        <p>{t.setup.trust}</p>
        <button className="btn btn-primary btn-block" disabled={!!busy} onClick={() => run(() => addUsdcTrustline(address, setBusy))}>
          {busy === 'signing' ? t.setup.trustSigning : busy ? t.setup.trustAdding : t.setup.trustBtn}
        </button>
        {errorLine}
      </div>
    )

  if (account.usdc < needUsdc)
    return (
      <div className="setup">
        <p>{t.setup.funds(account.usdc.toFixed(2), needUsdc)}</p>
        <div className="setup-row">
          <a className="btn btn-primary" href={USDC_FAUCET} target="_blank" rel="noreferrer">
            {t.setup.faucet}
          </a>
          <button className="btn btn-ghost" onClick={() => refresh()}>
            {t.setup.haveThem}
          </button>
        </div>
        <code className="addr">{address}</code>
      </div>
    )

  return null
}
