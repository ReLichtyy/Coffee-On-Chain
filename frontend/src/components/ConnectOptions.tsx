import { useState } from 'react'
import type { Messages } from '../i18n/en'
import { useI18n } from '../i18n'
import { useWallet } from '../wallet/useWallet'

type ConnectError = keyof Messages['connect']['errors']

/**
 * Cavos email codes: 9 letters or digits. The SDK lowercases them and drops
 * spaces and dashes before verifying (EMAIL_CODE_LENGTH and normalizeEmailCode
 * in @cavos/kit 0.7.0, not exported), so the field does the same as you type
 * or paste. No native maxLength: it would cut a pasted code that has dashes.
 */
const EMAIL_CODE_LENGTH = 9
const normalizeCode = (raw: string) => raw.toLowerCase().replace(/[\s-]/g, '').slice(0, EMAIL_CODE_LENGTH)

/** Maps a Cavos sign-in error (English text from the SDK) to a translatable key. */
function connectErrorKey(err: unknown): ConnectError {
  const text = err instanceof Error ? err.message : String(err)
  if (/wrong or has expired/i.test(text)) return 'codeRejected'
  if (/not supported yet/i.test(text)) return 'emailUnsupported'
  if (/wait a minute|too many attempts/i.test(text)) return 'cooldown'
  return 'generic'
}

/**
 * The ways to connect. Cavos first (email with a code or Google: an embedded
 * wallet, no fees), browser wallets second. Without Cavos configured, or with
 * `extensionOnly`, only the browser wallet button.
 */
export function ConnectOptions({ extensionOnly = false }: { extensionOnly?: boolean }) {
  const { t } = useI18n()
  const { cavos, connectExtension, connecting } = useWallet()
  const [email, setEmail] = useState('')
  const [code, setCode] = useState('')
  const [busy, setBusy] = useState<'google' | 'send' | 'verify' | null>(null)
  const [error, setError] = useState<ConnectError | null>(null)

  if (extensionOnly || !cavos)
    return (
      <button type="button" className="btn btn-primary btn-block" onClick={connectExtension} disabled={connecting}>
        {connecting ? t.nav.connecting : t.setup.connectBtn}
      </button>
    )

  async function run(step: 'google' | 'send' | 'verify', fn: () => Promise<void>) {
    setError(null)
    setBusy(step)
    try {
      await fn()
    } catch (err) {
      console.error(`[connect] Cavos ${step} failed`, err)
      setError(connectErrorKey(err))
    } finally {
      setBusy(null)
    }
  }

  const sentTo = cavos.codeSentTo
  const disabled = !cavos.ready || cavos.loading || busy !== null
  const sdkError = !error && cavos.error ? 'generic' : null
  const shownError = error ?? sdkError

  return (
    <div className="connect">
      <p>{t.connect.lead}</p>
      {cavos.loading && cavos.ready && <p className="muted">{t.connect.signingIn}</p>}
      {!cavos.ready && <p className="muted">{t.connect.loading}</p>}

      <button type="button" className="btn btn-primary btn-block" disabled={disabled} onClick={() => run('google', cavos.loginWithGoogle)}>
        {t.connect.google}
      </button>

      {sentTo === null ? (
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
          <label className="field">
            <span>{t.connect.emailLabel}</span>
            <input
              type="email"
              autoComplete="email"
              required
              value={email}
              placeholder={t.connect.emailPlaceholder}
              onChange={(e) => setEmail(e.target.value)}
              disabled={disabled}
            />
          </label>
          <button className="btn btn-ghost btn-block" disabled={disabled}>
            {busy === 'send' ? t.connect.sendingCode : t.connect.email}
          </button>
        </form>
      ) : (
        <form
          className="connect-form"
          onSubmit={(e) => {
            e.preventDefault()
            run('verify', () => cavos.verifyEmailCode(sentTo, code))
          }}
        >
          <p>{t.connect.codeSent(sentTo)}</p>
          <label className="field">
            <span>{t.connect.codeLabel}</span>
            <input
              autoComplete="one-time-code"
              inputMode="text"
              autoCapitalize="none"
              autoCorrect="off"
              spellCheck={false}
              required
              minLength={EMAIL_CODE_LENGTH}
              value={code}
              onChange={(e) => setCode(normalizeCode(e.target.value))}
              disabled={disabled}
              autoFocus
            />
          </label>
          <button className="btn btn-primary btn-block" disabled={disabled}>
            {busy === 'verify' ? t.connect.verifying : t.connect.verify}
          </button>
          <button
            type="button"
            className="btn btn-ghost btn-block"
            disabled={disabled}
            onClick={() => {
              cavos.cancelEmailCode()
              setCode('')
              setError(null)
            }}
          >
            {t.connect.otherEmail}
          </button>
        </form>
      )}

      {shownError && <p className="error" role="alert">{t.connect.errors[shownError]}</p>}

      <div className="connect-alt">
        <button type="button" className="btn btn-ghost btn-block" onClick={connectExtension} disabled={connecting}>
          {connecting ? t.nav.connecting : t.connect.extension}
        </button>
        <small className="muted">{t.connect.extensionHint}</small>
      </div>
    </div>
  )
}
