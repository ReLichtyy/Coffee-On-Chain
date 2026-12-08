import { Component, createContext, lazy, Suspense, useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { CAVOS_APP_ID } from '../config'
import { AUTH_CALLBACK_PATH, navigate, parse } from '../lib/router'
import type { CavosControls } from './cavos'
import { extensionSession, extensionWallet } from './stellarWalletsKit'
import type { Wallet } from './types'

const CavosBridge = lazy(() => import('./CavosBridge'))

if (!CAVOS_APP_ID && import.meta.env.DEV) {
  console.warn('[wallet] VITE_CAVOS_APP_ID is not set: Cavos sign-in is off and only browser wallets are offered (see frontend/.env.example)')
}

/** Cavos sign-in, offered only when an App ID is configured and the SDK loaded. */
export interface CavosLogin {
  /** False until the Cavos SDK has loaded: the sign-in buttons wait for it. */
  ready: boolean
  /** A sign-in is in flight: the return from Google, or an email code being verified. */
  loading: boolean
  /**
   * Why the last sign-in the person started failed (SDK text, untranslated):
   * an email code step, Google before leaving the page, or the Google sign-in
   * this page load came back from. Null otherwise: a failed silent reconnect
   * at startup is not a sign-in the person asked for.
   */
  error: string | null
  needsDeviceApproval: boolean
  /** The email the last code went to, while that code waits to be entered. */
  codeSentTo: string | null
  loginWithGoogle(): Promise<void>
  sendEmailCode(email: string): Promise<void>
  verifyEmailCode(email: string, code: string): Promise<void>
  /** Leaves the code step to type another email. */
  cancelEmailCode(): void
}

interface WalletState {
  /** The wallet on-chain writes go through: Cavos when signed in there, else the browser wallet. */
  wallet: Wallet | null
  address: string | null
  connecting: boolean
  /** Opens the browser wallet picker (Freighter and others). Signs out of Cavos first. */
  connectExtension: () => Promise<string | null>
  disconnect: () => Promise<void>
  /** Null when Cavos is not configured or failed to load: only browser wallets then. */
  cavos: CavosLogin | null
}

const WalletContext = createContext<WalletState | null>(null)

/**
 * The SDK sends Google `origin + pathname` of the page the sign-in starts from
 * as redirect_uri, and the Cavos dashboard accepts only exact callback URLs.
 * So every Google sign-in starts from AUTH_CALLBACK_PATH (one URL to register:
 * `<origin>/auth/callback`) and the page the person was on is restored after
 * the callback.
 */
const RETURN_KEY = 'coc.cavosReturnTo'

/**
 * Where to send this page load, if it landed on the callback route: the page
 * the Google sign-in started from (also when it came back without a code, e.g.
 * the person cancelled at Google), or home when there is nothing to return to
 * (an old bookmark, a reload, a sign-in started in another tab). The saved
 * page is read once and cleared, so it never applies to a later visit.
 */
function takeReturnPath(): { to: string; waitForSdk: boolean } | null {
  const hasCode = new URLSearchParams(window.location.search).has('cavos_auth_code')
  const saved = sessionStorage.getItem(RETURN_KEY)
  sessionStorage.removeItem(RETURN_KEY)
  if (parse(window.location.pathname).name !== 'authCallback') return null
  // With a code, the SDK has to read it from this URL before the page moves on.
  return { to: saved || '/', waitForSdk: hasCode && !!CAVOS_APP_ID }
}

// Read once per page load, before React renders (StrictMode runs effects twice in dev).
const returnPathAtLoad = takeReturnPath()

export function WalletProvider({ children }: { children: ReactNode }) {
  const [extAddress, setExtAddress] = useState<string | null>(null)
  const [connecting, setConnecting] = useState(false)
  const [controls, setControls] = useState<CavosControls | null>(null)
  const [cavosFailed, setCavosFailed] = useState(false)
  // Lives here, not in the connect form, so closing the connect dialog mid sign-in keeps the code step.
  const [codeSentTo, setCodeSentTo] = useState<string | null>(null)
  const returnTo = useRef(returnPathAtLoad)
  // True while this page load is the return from Google (it carried a callback
  // code) and the person has not started another sign-in since. The SDK finishes
  // that sign-in on its own, so its outcome only reaches us as the SDK's error.
  const [googleReturn, setGoogleReturn] = useState(() => returnPathAtLoad?.waitForSdk ?? false)
  // Why the last sign-in started from the connect form failed. Lives here, not
  // in the form, for the same reason as codeSentTo: the connect dialog unmounts
  // the form when it closes, and the wallet connect after a verified code can
  // take up to 45 s, so a failure would land in a form that is gone.
  const [signInError, setSignInError] = useState<string | null>(null)
  // The SDK's loading flag stays false while an email code is verified, so a
  // connect form reopened meanwhile would look idle without this.
  const [verifying, setVerifying] = useState(false)

  // A new sign-in, or a browser wallet instead, makes earlier failures moot.
  const clearSignIn = useCallback(() => {
    setGoogleReturn(false)
    setSignInError(null)
  }, [])

  useEffect(() => {
    extensionSession.restore().then(setExtAddress)
  }, [])

  // The SDK reads the callback code from the URL as soon as it mounts, so by
  // its first report the page can go back to where the sign-in started; the
  // sign-in finishes there (or shows its error there). Replace, so Back does
  // not land on the callback URL again.
  const bridgeLoaded = controls !== null
  useEffect(() => {
    const pending = returnTo.current
    if (!pending || (pending.waitForSdk && !bridgeLoaded && !cavosFailed)) return
    returnTo.current = null
    navigate(pending.to, { replace: true })
  }, [bridgeLoaded, cavosFailed])

  const cavosWalletNow = controls?.wallet ?? null

  const connectExtension = useCallback(async () => {
    setConnecting(true)
    try {
      const a = await extensionSession.connect()
      if (controls?.wallet) controls.logout()
      setCodeSentTo(null)
      clearSignIn()
      setExtAddress(a)
      return a
    } catch (err) {
      // Closing the wallet picker rejects too: stay as we were.
      console.error('[wallet] connecting a browser wallet failed or was cancelled', err)
      return null
    } finally {
      setConnecting(false)
    }
  }, [controls, clearSignIn])

  const disconnect = useCallback(async () => {
    setCodeSentTo(null)
    clearSignIn()
    if (controls?.wallet) controls.logout()
    if (extAddress) {
      await extensionSession.disconnect()
      setExtAddress(null)
    }
  }, [controls, extAddress, clearSignIn])

  // Signing in with Cavos replaces a connected browser wallet.
  const dropExtension = useCallback(async () => {
    if (!extAddress) return
    await extensionSession.disconnect()
    setExtAddress(null)
  }, [extAddress])

  const cavos = useMemo<CavosLogin | null>(() => {
    if (!CAVOS_APP_ID || cavosFailed) return null
    const notLoaded = () => Promise.reject(new Error('cavos: the SDK has not loaded yet'))
    const cancelEmailCode = () => {
      setCodeSentTo(null)
      setSignInError(null)
    }
    if (!controls)
      return {
        ready: false,
        loading: true,
        error: null,
        needsDeviceApproval: false,
        codeSentTo,
        loginWithGoogle: notLoaded,
        sendEmailCode: notLoaded,
        verifyEmailCode: notLoaded,
        cancelEmailCode,
      }
    // Runs a sign-in step the person started and keeps why it failed. The
    // promise still rejects, so the caller can log it and stop its spinner.
    async function attempt(step: () => Promise<void>) {
      clearSignIn()
      try {
        await step()
      } catch (err) {
        setSignInError(err instanceof Error ? err.message : String(err))
        throw err
      }
    }
    return {
      ready: true,
      loading: controls.loading || verifying,
      // The SDK also sets its error when the silent reconnect at startup fails
      // (e.g. a stored identity with no login token in this tab, which is just
      // "not signed in"); the SDK logs that one itself. Email steps reject
      // their promise (verifyOtp awaits the wallet connect and rethrows its
      // failure), so their error is ours; only the Google return has no promise
      // of ours and reaches us as the SDK's error.
      error: signInError ?? (googleReturn ? controls.error : null),
      needsDeviceApproval: controls.needsDeviceApproval,
      codeSentTo,
      loginWithGoogle: () =>
        attempt(async () => {
          await dropExtension()
          const here = window.location.pathname + window.location.search + window.location.hash
          sessionStorage.setItem(RETURN_KEY, here)
          // The SDK builds redirect_uri from the current URL (origin + pathname).
          window.history.replaceState(window.history.state, '', AUTH_CALLBACK_PATH)
          try {
            await controls.loginWithGoogle()
          } catch (err) {
            // Never left the page: put the URL back as it was.
            sessionStorage.removeItem(RETURN_KEY)
            window.history.replaceState(window.history.state, '', here)
            throw err
          }
        }),
      sendEmailCode: (email) =>
        attempt(async () => {
          await controls.sendEmailCode(email)
          setCodeSentTo(email)
        }),
      verifyEmailCode: (email, code) =>
        attempt(async () => {
          setVerifying(true)
          try {
            await dropExtension()
            await controls.verifyEmailCode(email, code)
            setCodeSentTo(null)
          } finally {
            setVerifying(false)
          }
        }),
      cancelEmailCode,
    }
  }, [controls, cavosFailed, codeSentTo, dropExtension, googleReturn, signInError, verifying, clearSignIn])

  const wallet = useMemo(() => cavosWalletNow ?? (extAddress ? extensionWallet(extAddress) : null), [cavosWalletNow, extAddress])

  const value = useMemo(
    () => ({ wallet, address: wallet?.address ?? null, connecting, connectExtension, disconnect, cavos }),
    [wallet, connecting, connectExtension, disconnect, cavos],
  )

  const onCavosFailed = useCallback(() => setCavosFailed(true), [])

  return (
    <WalletContext.Provider value={value}>
      {children}
      {CAVOS_APP_ID && !cavosFailed && (
        <CavosBoundary onError={onCavosFailed}>
          <Suspense fallback={null}>
            <CavosBridge appId={CAVOS_APP_ID} onChange={setControls} />
          </Suspense>
        </CavosBoundary>
      )}
    </WalletContext.Provider>
  )
}

/** A Cavos SDK that fails to load or crashes leaves browser wallets working. */
class CavosBoundary extends Component<{ onError: () => void; children: ReactNode }, { failed: boolean }> {
  state = { failed: false }

  static getDerivedStateFromError() {
    return { failed: true }
  }

  componentDidCatch(error: unknown) {
    console.error('[wallet] Cavos failed to load; only browser wallets are offered', error)
    this.props.onError()
  }

  render() {
    return this.state.failed ? null : this.props.children
  }
}

export function useWallet(): WalletState {
  const ctx = useContext(WalletContext)
  if (!ctx) throw new Error('useWallet must be used inside WalletProvider')
  return ctx
}
