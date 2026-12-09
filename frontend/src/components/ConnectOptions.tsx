import { useEffect, useId, useState } from 'react'
import type { SyntheticEvent } from 'react'
import { useI18n } from '../i18n'
import { useWallet } from '../wallet/useWallet'
import { connectErrorKey } from '../wallet/connectError'
import { FREIGHTER_URL, isFreighterInstalled } from '../wallet/stellarWalletsKit'
import { Icon } from './Icon'

/**
 * Cavos email codes: 9 letters or digits. The SDK lowercases them and drops
 * spaces and dashes before verifying (EMAIL_CODE_LENGTH and normalizeEmailCode
 * in @cavos/kit 0.7.0, not exported), so the field does the same as you type
 * or paste. No native maxLength: it would cut a pasted code that has dashes.
 */
const EMAIL_CODE_LENGTH = 9
const normalizeCode = (raw: string) => raw.toLowerCase().replace(/[\s-]/g, '').slice(0, EMAIL_CODE_LENGTH)

/** Whether this browser lacks Freighter: false until the check answers. */
function useFreighterMissing(): boolean {
  const [missing, setMissing] = useState(false)
  useEffect(() => {
    let live = true
    isFreighterInstalled().then(
      (installed) => live && setMissing(!installed),
      (err: unknown) => {
        console.error('[connect] checking for Freighter failed; offering the install link', err)
        if (live) setMissing(true)
      },
    )
    return () => {
      live = false
    }
  }, [])
  return missing
}

/** Under the browser wallet button: where to get Freighter when it is missing, and the network to use. */
function ExtensionHelp() {
  const { t } = useI18n()
  const freighterMissing = useFreighterMissing()
  return (
    <div className="connect-hints">
      {freighterMissing && (
        <a href={FREIGHTER_URL} target="_blank" rel="noreferrer">
          {t.connect.installFreighter} <span aria-hidden="true">↗</span>
        </a>
      )}
      <p>{t.connect.checkTestnet}</p>
    </div>
  )
}

/**
 * The ways to connect. Cavos first (email with a code or Google: an embedded
 * wallet, no fees), browser wallets second. Without Cavos configured, or with
 * `extensionOnly`, only the browser wallet button.
 *
 * `titleId`: shown in the connect dialog, which labels itself with the heading
 * rendered here (it follows the step: choose a way in, or enter the code).
 * `onExtension` runs before the browser wallet picker opens, so a dialog can
 * close first (the picker would open under a modal dialog).
 */
export function ConnectOptions({
  extensionOnly = false,
  titleId,
  onExtension,
}: {
  extensionOnly?: boolean
  titleId?: string
  onExtension?: () => void
}) {
  const { t } = useI18n()
  const { cavos, connectExtension, connecting } = useWallet()
  const [email, setEmail] = useState('')
  const [code, setCode] = useState('')
  // Caret position in the hidden code input (selectionStart), drawn on the boxes.
  const [caret, setCaret] = useState<number | null>(null)
  const [busy, setBusy] = useState<'google' | 'send' | 'verify' | null>(null)
  const ids = useId()

  function pickExtension() {
    onExtension?.()
    void connectExtension()
  }

  if (extensionOnly || !cavos)
    return (
      <>
        <button type="button" className="btn btn-primary btn-block" onClick={pickExtension} disabled={connecting}>
          <Icon name="wallet" size={18} />
          {connecting ? t.nav.connecting : t.setup.connectBtn}
        </button>
        <ExtensionHelp />
      </>
    )

  // The WalletProvider keeps why a step failed (cavos.error) and the code step
  // (cavos.codeSentTo), so both survive this form unmounting when the connect
  // dialog closes mid sign-in.
  async function run(step: 'google' | 'send' | 'verify', fn: () => Promise<void>) {
    setBusy(step)
    try {
      await fn()
    } catch (err) {
      console.error(`[connect] Cavos ${step} failed`, err)
    } finally {
      setBusy(null)
    }
  }

  const trackCaret = (e: SyntheticEvent<HTMLInputElement>) => setCaret(e.currentTarget.selectionStart)
  // The box the caret sits on: never past the typed code nor the last box.
  const caretBox = Math.min(caret ?? code.length, code.length, EMAIL_CODE_LENGTH - 1)

  const sentTo = cavos.codeSentTo
  const disabled = !cavos.ready || cavos.loading || busy !== null
  const shownError = cavos.error ? connectErrorKey(cavos.error) : null
  const status = !cavos.ready ? t.connect.loading : cavos.loading ? t.connect.signingIn : null

  const statusLine = status && (
    <p className="connect-status" role="status">
      <span className="spin" aria-hidden="true" />
      {status}
    </p>
  )
  const errorLine = shownError && (
    <div className="notice is-err" role="alert">
      <Icon name="alert" />
      <span>{t.connect.errors[shownError]}</span>
    </div>
  )

  if (sentTo !== null)
    return (
      <form
        className="connect"
        onSubmit={(e) => {
          e.preventDefault()
          run('verify', () => cavos.verifyEmailCode(sentTo, code))
        }}
      >
        {titleId && (
          <h2 className="connect-title" id={titleId}>
            {t.connect.codeTitle}
          </h2>
        )}
        <p className="connect-lead">{t.connect.codeSent(sentTo)}</p>
        {statusLine}
        <div>
          <label className="label" htmlFor={`${ids}-code`}>
            {t.connect.codeLabel}
          </label>
          {/* One real input (paste, autofill, screen readers) drawn as one box per character. */}
          <div className="code-boxes">
            <input
              id={`${ids}-code`}
              className="code-input"
              autoComplete="one-time-code"
              inputMode="text"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              required
              minLength={EMAIL_CODE_LENGTH}
              value={code}
              onChange={(e) => {
                const raw = e.target.value
                const next = normalizeCode(raw)
                setCode(next)
                // Normalizing rewrites the value and the browser moves the caret to the end.
                setCaret(next === raw ? e.target.selectionStart : next.length)
              }}
              onSelect={trackCaret}
              onFocus={trackCaret}
              disabled={disabled}
              aria-describedby={`${ids}-code-help`}
              autoFocus
            />
            <span className="code-cells" aria-hidden="true">
              {Array.from({ length: EMAIL_CODE_LENGTH }, (_, i) => (
                <span key={i} className={i === caretBox ? 'is-caret' : undefined}>
                  {code[i] ?? ''}
                </span>
              ))}
            </span>
          </div>
          <p className="help" id={`${ids}-code-help`}>
            {t.connect.codeHelp}
          </p>
        </div>
        <button className="btn btn-primary btn-block" disabled={disabled}>
          {busy === 'verify' && <span className="spin" aria-hidden="true" />}
          {busy === 'verify' ? t.connect.verifying : t.connect.verify}
        </button>
        {errorLine}
        <button
          type="button"
          className="link connect-link"
          disabled={disabled}
          onClick={() => {
            cavos.cancelEmailCode()
            setCode('')
          }}
        >
          {t.connect.otherEmail}
        </button>
      </form>
    )

  return (
    <div className="connect">
      {titleId && (
        <h2 className="connect-title" id={titleId}>
          {t.connect.title}
        </h2>
      )}
      <p className="connect-lead">{t.connect.lead}</p>
      {statusLine}

      <button type="button" className="btn btn-white btn-block" disabled={disabled} onClick={() => run('google', cavos.loginWithGoogle)}>
        <Icon name="google" size={18} />
        {t.connect.google}
      </button>

      <form
        className="connect-form"
        onSubmit={(e) => {
          e.preventDefault()
          const to = email.trim()
          run('send', async () => {
            await cavos.sendEmailCode(to)
            setCode('')
          })
        }}
      >
        <label className="sr-only" htmlFor={`${ids}-email`}>
          {t.connect.emailLabel}
        </label>
        <input
          id={`${ids}-email`}
          className="input"
          type="email"
          autoComplete="email"
          required
          value={email}
          placeholder={t.connect.emailPlaceholder}
          onChange={(e) => setEmail(e.target.value)}
          disabled={disabled}
        />
        <button className="btn btn-primary btn-block" disabled={disabled}>
          {busy === 'send' ? <span className="spin" aria-hidden="true" /> : <Icon name="mail" size={18} />}
          {busy === 'send' ? t.connect.sendingCode : t.connect.email}
        </button>
      </form>

      {errorLine}

      <p className="connect-or">{t.connect.or}</p>

      <button type="button" className="ext-btn" onClick={pickExtension} disabled={connecting}>
        <span className="setup-ico" aria-hidden="true">
          <Icon name="wallet" />
        </span>
        <span className="ext-text">
          <b>{connecting ? t.nav.connecting : t.connect.extension}</b>
          <small>{t.connect.extensionHint}</small>
        </span>
        <span className="ext-arr" aria-hidden="true">
          ›
        </span>
      </button>
      <ExtensionHelp />
    </div>
  )
}
