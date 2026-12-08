import { useCallback, useEffect, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { USDC_FAUCET } from '../config'
import { errorKey } from '../lib/contract'
import type { ErrorKey, Phase } from '../lib/contract'
import { activateAccount, addUsdcTrustline, loadAccount } from '../services/account'
import type { Account } from '../services/account'
import type { Wallet } from '../wallet'
import { useWallet } from '../wallet/useWallet'
import { useI18n } from '../i18n'
import { ConnectOptions } from './ConnectOptions'
import { Icon } from './Icon'
import type { IconName } from './Icon'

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
 * A sponsored wallet (Cavos) gets the account and trustline automatically; a
 * browser wallet does each step with a button. `extensionOnly` offers only
 * browser wallets for connecting. Renders nothing once everything is in place.
 */
export function AccountSetup({
  account,
  refresh,
  needUsdc = 0,
  extensionOnly = false,
}: {
  account: Account | null
  refresh: () => Promise<void>
  needUsdc?: number
  extensionOnly?: boolean
}) {
  const { t } = useI18n()
  const { wallet, cavos } = useWallet()
  const [busy, setBusy] = useState<Phase | 'activating' | null>(null)
  const [error, setError] = useState<ErrorKey | null>(null)

  /** With a `signal`, an aborted run leaves the state alone: whoever aborted it owns it. */
  async function run(fn: () => Promise<unknown>, signal?: AbortSignal) {
    setError(null)
    try {
      await fn()
      if (signal?.aborted) return
      await refresh()
    } catch (e) {
      if (signal?.aborted) return
      console.error('[setup] preparing the account failed', e)
      setError(errorKey(e, wallet?.kind))
    } finally {
      if (!signal?.aborted) setBusy(null)
    }
  }

  const needsUsdcSetup = !!account && (!account.exists || !account.hasUsdc)
  const sponsoredSetup = !!wallet?.sponsored && needsUsdcSetup
  // The address a sponsored setup has finished (or given up) for: until then the
  // "Try again" way out stays hidden, so it does not flash before the first run.
  const [triedFor, setTriedFor] = useState<string | null>(null)
  // Runs the sponsored setup once per address on its own; afterwards it waits for "Try again".
  const autoRan = useRef<string | null>(null)

  // The sponsored setup in flight. It is aborted when the address changes (sign
  // out, another wallet) or the component unmounts, so it stops calling Horizon
  // and the relayer and never sets state for an address that is gone.
  const sponsoredRun = useRef<AbortController | null>(null)
  const mounted = useRef(false)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  const address = wallet?.address ?? null
  useEffect(
    () => () => {
      sponsoredRun.current?.abort()
      sponsoredRun.current = null
      // Lets the auto run start again: after a StrictMode remount, or back on this address later.
      autoRan.current = null
    },
    [address],
  )

  function runSponsored(w: Wallet) {
    sponsoredRun.current?.abort()
    const ctrl = new AbortController()
    sponsoredRun.current = ctrl
    const { signal } = ctrl
    setBusy('sending')
    void run(() => prepareSponsored(w, signal), signal).finally(() => {
      if (!signal.aborted) {
        sponsoredRun.current = null
        setTriedFor(w.address)
      } else if (mounted.current && !sponsoredRun.current) {
        // Aborted by an address change with nothing running for the new one: release the buttons.
        setBusy(null)
      }
    })
  }

  useEffect(() => {
    if (!sponsoredSetup || !wallet || autoRan.current === wallet.address) return
    autoRan.current = wallet.address
    runSponsored(wallet)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [sponsoredSetup, wallet])

  const errorLine = error && (
    <div className="notice is-err" role="alert">
      <Icon name="alert" />
      <span>{t.errors[error]}</span>
    </div>
  )

  if (!wallet)
    return extensionOnly || !cavos ? (
      <SetupCard icon="wallet">
        <p>{t.setup.connect}</p>
        <ConnectOptions extensionOnly={extensionOnly} />
      </SetupCard>
    ) : (
      <div className="setup">
        <ConnectOptions />
      </div>
    )

  if (wallet.kind === 'cavos' && cavos?.needsDeviceApproval)
    return (
      <div className="setup">
        <div className="notice is-err">
          <Icon name="alert" />
          <span>{t.connect.deviceApproval}</span>
        </div>
      </div>
    )

  if (!account)
    return (
      <p className="setup setup-checking" role="status">
        <span className="spin" aria-hidden="true" />
        {t.setup.checking}
      </p>
    )

  // Not busy and still not ready: it failed (error shown) or the network has
  // not caught up yet. Either way the person gets a way out.
  if (sponsoredSetup) {
    const stalled = !busy && triedFor === wallet.address
    return (
      <SetupCard icon="shield">
        <p>{t.setup.cavosPreparing}</p>
        {busy && (
          <>
            <span className="setup-bar" aria-hidden="true">
              <i />
            </span>
            <p className="setup-fine" role="status">
              {t.setup.cavosWait}
            </p>
          </>
        )}
        {errorLine}
        {stalled && !error && <p className="setup-fine">{t.setup.cavosSlow}</p>}
        {stalled && (
          <button className="btn btn-primary btn-block" onClick={() => runSponsored(wallet)}>
            {t.setup.retry}
          </button>
        )}
      </SetupCard>
    )
  }

  if (!account.exists)
    return (
      <SetupCard icon="spark">
        <p>{t.setup.activate}</p>
        <button
          className="btn btn-primary btn-block"
          disabled={!!busy}
          onClick={() => {
            setBusy('activating')
            run(() => activateAccount(wallet))
          }}
        >
          {busy && <span className="spin" aria-hidden="true" />}
          {busy ? t.setup.activating : t.setup.activateBtn}
        </button>
        {errorLine}
      </SetupCard>
    )

  if (!account.hasUsdc)
    return (
      <SetupCard icon="drop">
        <p>{t.setup.trust}</p>
        <button className="btn btn-primary btn-block" disabled={!!busy} onClick={() => run(() => addUsdcTrustline(wallet, setBusy))}>
          {busy && <span className="spin" aria-hidden="true" />}
          {busy === 'signing' ? t.setup.trustSigning : busy ? t.setup.trustAdding : t.setup.trustBtn}
        </button>
        {errorLine}
      </SetupCard>
    )

  if (account.usdc < needUsdc)
    return (
      <SetupCard icon="wallet">
        <p>{t.setup.funds(account.usdc.toFixed(2), needUsdc)}</p>
        <AddressBox address={wallet.address} />
        <div className="setup-row">
          <a className="btn btn-primary" href={USDC_FAUCET} target="_blank" rel="noreferrer">
            {t.setup.faucet}
            <span aria-hidden="true">↗</span>
          </a>
          <button className="btn btn-ghost" onClick={() => refresh()}>
            {t.setup.haveThem}
          </button>
        </div>
      </SetupCard>
    )

  return null
}

/** One step of getting the wallet ready: an icon, what is missing and how to fix it. */
export function SetupCard({ icon, children }: { icon: IconName; children: ReactNode }) {
  return (
    <div className="setup setup-card">
      <span className="setup-ico" aria-hidden="true">
        <Icon name={icon} />
      </span>
      {children}
    </div>
  )
}

/** Waits between account checks after the sponsored setup: Horizon can trail the relayer. */
const SETTLE_DELAYS_MS = [1_000, 2_000, 3_000, 5_000]

/**
 * Account and USDC trustline through the relayer: no signature, no XLM. Skips
 * the steps already done, so "Try again" is safe, then waits for Horizon to
 * show the trustline. Stops between steps once `signal` aborts (a request
 * already sent to the relayer still completes there).
 */
async function prepareSponsored(wallet: Wallet, signal: AbortSignal): Promise<void> {
  const before = await loadAccount(wallet.address)
  signal.throwIfAborted()
  if (!before.exists) await activateAccount(wallet)
  signal.throwIfAborted()
  if (!before.hasUsdc) await addUsdcTrustline(wallet, () => {})
  for (const ms of SETTLE_DELAYS_MS) {
    signal.throwIfAborted()
    const now = await loadAccount(wallet.address)
    if (now.exists && now.hasUsdc) return
    await sleep(ms, signal)
  }
  console.warn(`[setup] Horizon does not show the USDC trustline of ${wallet.address} yet; offering "Try again"`)
}

/** Resolves after `ms`, or rejects with the abort reason as soon as `signal` aborts. */
function sleep(ms: number, signal: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal.aborted) return reject(signal.reason)
    const onAbort = () => {
      clearTimeout(timer)
      reject(signal.reason)
    }
    const timer = setTimeout(() => {
      signal.removeEventListener('abort', onAbort)
      resolve()
    }, ms)
    signal.addEventListener('abort', onAbort, { once: true })
  })
}

/** The address to paste in the faucet, with a copy button. */
function AddressBox({ address }: { address: string }) {
  const { t } = useI18n()
  const [copied, setCopied] = useState(false)

  async function copy() {
    try {
      await navigator.clipboard.writeText(address)
      setCopied(true)
      setTimeout(() => setCopied(false), 1600)
    } catch (err) {
      // The address stays on screen to copy by hand.
      console.error('[setup] copying the address failed', err)
    }
  }

  return (
    <div className="addr-box">
      <span className="sr-only">{t.setup.yourAddress}</span>
      <code className="addr-box-value">{address}</code>
      <button type="button" className="addr-box-copy" onClick={copy}>
        {copied ? t.setup.copied : t.setup.copy}
      </button>
    </div>
  )
}
