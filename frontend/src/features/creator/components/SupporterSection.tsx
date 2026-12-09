import { useCallback, useEffect, useId, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import type { RewardsSummary } from '../../../api/creators'
import { claimSupporterCredential, fetchSupporterStatus } from '../../../api/supporter'
import type { ExclusiveContent, SupporterStatus } from '../../../api/supporter'
import { txUrl } from '../../../config'
import { useI18n } from '../../../i18n'
import { dateTime } from '../../../lib/format'
import {
  afterTipRead,
  claimErrorAfterRead,
  isSupporterUnavailable,
  pendingPollDelay,
  revealExclusive,
  supporterErrorKey,
  supporterProgress,
} from '../../../services/supporter'
import type { SignPhase, SupporterErrorKey } from '../../../services/supporter'
import type { Wallet } from '../../../wallet'
import { useWallet } from '../../../wallet/useWallet'
import { ConnectOptions } from '../../../components/ConnectOptions'
import { RewardsEditor } from './RewardsEditor'

type StatusLoad = { state: 'loading' } | { state: 'unavailable' } | { state: 'error' } | { state: 'ok'; status: SupporterStatus }

/**
 * The Supporter credential (ACTA): a visitor's progress toward it, the claim,
 * the badge and the exclusive content it unlocks; for the owner, the settings.
 * Failures here never break the rest of the page.
 */
export function SupporterSection({
  handle,
  owner,
  rewards,
  refreshKey,
  onRewardsSaved,
}: {
  handle: string
  owner: string
  rewards: RewardsSummary
  /** Changes after a tip went through: the progress is read again. */
  refreshKey: number
  onRewardsSaved: (saved: RewardsSummary) => void
}) {
  const { t } = useI18n()
  const { wallet } = useWallet()
  const headingId = useId()
  // What the last read or claim learned: credentials are off on this backend.
  // Kept across wallets so a disconnected visitor is not invited to claim either.
  const [unavailable, setUnavailable] = useState(false)
  const onAvailability = useCallback((available: boolean) => setUnavailable(!available), [])

  let body: ReactNode
  if (!wallet) body = <ConnectPrompt rewards={rewards} unavailable={unavailable} />
  else if (wallet.address === owner)
    body = (
      <div className="panel supporter-card">
        <p>{t.supporter.ownerLead(rewards.supporterThreshold)}</p>
        <p className="muted">{rewards.hasExclusive ? t.supporter.ownerHasContent : t.supporter.ownerNoContent}</p>
        <RewardsEditor wallet={wallet} handle={handle} rewards={rewards} onSaved={onRewardsSaved} />
      </div>
    )
  // Keyed by address: another wallet starts from scratch (no status, content or error of the previous one).
  else
    body = (
      <SupporterPanel
        key={wallet.address}
        wallet={wallet}
        handle={handle}
        rewards={rewards}
        refreshKey={refreshKey}
        onAvailability={onAvailability}
      />
    )

  return (
    <section className="card sup supporter" aria-labelledby={headingId}>
      <div className="sup-top">
        <span className="medal" aria-hidden="true">
          <span>{t.supporter.medal}</span>
        </span>
        <div>
          <h2 className="card-title" id={headingId}>
            {t.supporter.title}
          </h2>
          <p className="sup-by">{t.supporter.by}</p>
        </div>
      </div>
      {body}
    </section>
  )
}

function Lead({ threshold, hasExclusive }: { threshold: number; hasExclusive: boolean }) {
  const { t } = useI18n()
  return (
    <p>
      {t.supporter.lead(threshold)} {hasExclusive ? t.supporter.leadContent : t.supporter.leadNoContent}
    </p>
  )
}

/** No wallet yet: what the credential is and a way to connect (Cavos or a browser wallet), unless credentials are off. */
function ConnectPrompt({ rewards, unavailable }: { rewards: RewardsSummary; unavailable: boolean }) {
  const { t } = useI18n()
  const { cavos, connectExtension, connecting } = useWallet()
  const [open, setOpen] = useState(false)
  if (unavailable)
    return (
      <div className="panel supporter-card">
        <p className="muted">{t.supporter.unavailable}</p>
      </div>
    )
  return (
    <div className="panel supporter-card">
      <Lead threshold={rewards.supporterThreshold} hasExclusive={rewards.hasExclusive} />
      <p className="muted">{t.supporter.connect}</p>
      {open ? (
        <ConnectOptions />
      ) : (
        <div className="setup-row">
          <button
            type="button"
            className="btn btn-primary"
            onClick={cavos ? () => setOpen(true) : () => void connectExtension()}
            disabled={connecting}
          >
            {connecting ? t.nav.connecting : t.supporter.connectBtn}
          </button>
        </div>
      )}
    </div>
  )
}

function SupporterPanel({
  wallet,
  handle,
  rewards,
  refreshKey,
  onAvailability,
}: {
  wallet: Wallet
  handle: string
  rewards: RewardsSummary
  refreshKey: number
  /** Told after each read or claim whether credentials are on (false: off on the backend). */
  onAvailability: (available: boolean) => void
}) {
  const { t, lang } = useI18n()
  const labelId = useId()
  const address = wallet.address
  const [load, setLoad] = useState<StatusLoad>({ state: 'loading' })
  const [claiming, setClaiming] = useState(false)
  const claimInFlight = useRef(false)
  const [claimed, setClaimed] = useState(false)
  const [revealPhase, setRevealPhase] = useState<SignPhase | null>(null)
  const [content, setContent] = useState<ExclusiveContent | null>(null)
  const [revealed, setRevealed] = useState(false)
  const [error, setError] = useState<SupporterErrorKey | null>(null)
  // Re-reads of a pending credential so far; past the last one the panel offers "Check again".
  const [pollAttempt, setPollAttempt] = useState(0)
  // Bumped when a claim starts and when it settles: a read begun before either may describe the
  // state before the claim, so its answer is dropped instead of overwriting the claim's.
  const generation = useRef(0)
  const revealRef = useRef<HTMLButtonElement>(null)
  // Set when the content is hidden: focus goes back to the button that shows it.
  const focusReveal = useRef(false)

  useEffect(() => {
    if (!focusReveal.current) return
    focusReveal.current = false
    revealRef.current?.focus()
  })

  const read = useCallback(async (): Promise<StatusLoad> => {
    try {
      const status = await fetchSupporterStatus(handle, address)
      onAvailability(true)
      return { state: 'ok', status }
    } catch (err) {
      if (isSupporterUnavailable(err)) {
        console.warn(`[supporter] credentials are off on the backend (or it has no supporter route); hiding the progress on @${handle}`, err)
        onAvailability(false)
        return { state: 'unavailable' }
      }
      console.error(`[supporter] reading the progress of ${address} on @${handle} failed`, err)
      return { state: 'error' }
    }
  }, [handle, address, onAvailability])

  /** `read`, or null when a claim started or settled while it was in flight. */
  const readCurrent = useCallback(async (): Promise<StatusLoad | null> => {
    const started = generation.current
    const next = await read()
    return started === generation.current ? next : null
  }, [read])

  /** Shows a fresh read; a failed one keeps what is shown (the caller decides what else to do). */
  const applyRead = useCallback((next: StatusLoad | null) => {
    if (!next || next.state === 'loading') return
    setLoad((prev) => (prev.state === 'ok' && next.state === 'error' ? prev : next))
  }, [])

  // Tips shown now, and the refreshKey of the first read: a later key means a tip just went through.
  const shownTips = useRef<number | null>(null)
  const firstRefreshKey = useRef(refreshKey)
  useEffect(() => {
    if (load.state === 'ok') shownTips.current = load.status.tips
  }, [load])

  // First read, and again after every tip. The backend counts a tip once its indexer sees it, a few
  // seconds later: after a tip, read again until the count changes or the tries run out (also when
  // no count was shown yet; see afterTipRead). A failed re-read keeps what is shown.
  useEffect(() => {
    let live = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const afterTip = refreshKey !== firstRefreshKey.current
    let baseline = shownTips.current
    const attempt = (n: number) => {
      void readCurrent().then((next) => {
        if (!live) return
        applyRead(next)
        if (!afterTip) return
        const step = afterTipRead(n, baseline, next?.state === 'ok' ? next.status : null)
        baseline = step.baseline
        if (step.delay !== null) timer = setTimeout(() => attempt(n + 1), step.delay)
      })
    }
    attempt(0)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [readCurrent, applyRead, refreshKey])

  // The platform may still be issuing the credential: follow it, further apart each time, until it settles or the tries run out.
  const pending = load.state === 'ok' && load.status.credential?.status === 'pending'
  useEffect(() => {
    if (!pending) return
    const delay = pendingPollDelay(pollAttempt)
    if (delay === null) return
    let live = true
    const timer = setTimeout(() => {
      readCurrent().then((next) => {
        if (!live) return
        applyRead(next)
        if (next?.state === 'ok' && next.status.credential?.status === 'issued') setClaimed(true)
        setPollAttempt((n) => n + 1)
      })
    }, delay)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [pending, pollAttempt, readCurrent, applyRead])

  async function claim() {
    if (claimInFlight.current) return
    claimInFlight.current = true
    generation.current++
    setClaiming(true)
    setError(null)
    setClaimed(false)
    try {
      const next = await claimSupporterCredential(handle, address)
      generation.current++
      setLoad({ state: 'ok', status: next })
      setPollAttempt(0)
      if (next.credential?.status === 'issued') setClaimed(true)
    } catch (err) {
      generation.current++
      if (isSupporterUnavailable(err)) {
        console.warn(`[supporter] credentials are off on the backend; claiming on @${handle} is not possible`, err)
        onAvailability(false)
        setLoad({ state: 'unavailable' })
        return
      }
      console.error(`[supporter] claiming the credential of ${address} on @${handle} failed`, err)
      const key = supporterErrorKey(err)
      // A rate limit would only be hit again by a read: say so and stop.
      if (key === 'rateLimited') {
        setError(key)
        return
      }
      // Show where it stands now: the count may have changed, or the credential may have gone
      // through after all (ACTA or the network can fail after issuing). A chain error usually means
      // "sent, not confirmed yet": the read decides whether that is an error or the pending state.
      if (key !== 'chain') setError(key)
      void readCurrent().then((next) => {
        if (next === null) return
        applyRead(next)
        setPollAttempt(0)
        if (key === 'chain') setError(claimErrorAfterRead(key, next.state === 'ok' ? next.status : null))
      })
    } finally {
      claimInFlight.current = false
      setClaiming(false)
    }
  }

  async function reveal() {
    setError(null)
    setRevealed(false)
    try {
      setContent(await revealExclusive(wallet, handle, setRevealPhase))
      setRevealed(true)
    } catch (err) {
      console.error(`[supporter] reading the exclusive content of @${handle} as ${address} failed`, err)
      setError(supporterErrorKey(err))
    } finally {
      setRevealPhase(null)
    }
  }

  function hide() {
    setContent(null)
    setRevealed(false)
    focusReveal.current = true
  }

  const status = (
    <div className="supporter-status" aria-live="polite">
      {claiming && <p className="muted">{t.supporter.claiming}</p>}
      {claimed && <p className="success">{t.supporter.claimed}</p>}
      {error && <p className="error">{t.supporterErrors[error]}</p>}
      {revealPhase && <p className="sr-only">{revealPhase === 'signing' ? t.supporter.revealSigning : t.supporter.revealLoading}</p>}
      {revealed && <p className="sr-only">{t.supporter.revealed}</p>}
    </div>
  )

  if (load.state === 'loading')
    return (
      <div className="skel supporter-skel" role="status">
        <span className="sr-only">{t.supporter.loading}</span>
      </div>
    )
  if (load.state === 'unavailable')
    return (
      <div className="panel supporter-card">
        <p className="muted">{t.supporter.unavailable}</p>
      </div>
    )
  if (load.state === 'error')
    return (
      <div className="panel supporter-card" role="alert">
        <p className="error">{t.supporter.loadError}</p>
        <div className="setup-row">
          <button
            type="button"
            className="btn btn-ghost"
            onClick={() => {
              setLoad({ state: 'loading' })
              void readCurrent().then((next) => next && setLoad(next))
            }}
          >
            {t.supporter.retryLoad}
          </button>
        </div>
      </div>
    )

  const { status: supporter } = load
  const credential = supporter.credential
  const { counted, pct } = supporterProgress(supporter)
  const progressText = t.supporter.progress(counted, supporter.threshold)
  const canClaim = supporter.eligible && (credential === null || credential.status === 'failed')

  let action: ReactNode = null
  if (canClaim)
    action = (
      <>
        {/* After a failed claim its own error says what happened: one message, not two. */}
        {credential?.status === 'failed' && !claiming && !error && <p className="error">{t.supporter.failed}</p>}
        <p className="fine">{t.supporter.claimNote}</p>
        <div className="setup-row">
          <button type="button" className="btn btn-primary" onClick={() => void claim()} disabled={claiming}>
            {claiming ? t.supporter.claimBusy : credential?.status === 'failed' ? t.supporter.retryClaim : t.supporter.claim}
          </button>
        </div>
      </>
    )
  // Still pending once the re-reads ran out: claiming again is safe (the backend sends the same
  // stored issue again, or starts over once that one can no longer land) and is never stuck.
  else if (credential?.status === 'pending')
    action =
      pendingPollDelay(pollAttempt) === null ? (
        <>
          <p className="muted">{t.supporter.pendingSlow}</p>
          <div className="setup-row">
            <button type="button" className="btn btn-primary" onClick={() => void claim()} disabled={claiming}>
              {claiming ? t.supporter.claimBusy : t.supporter.claimAgain}
            </button>
          </div>
        </>
      ) : (
        <p className="muted">{t.supporter.pending}</p>
      )
  else if (credential?.status === 'revoked') action = <p className="muted">{t.supporter.revoked}</p>
  // Failed, and no longer eligible (the creator raised the threshold): say why there is nothing to retry.
  else if (credential?.status === 'failed') action = <p className="muted">{t.supporter.failedNotEligible}</p>
  else if (credential?.status === 'issued')
    action = (
      <>
        <p className="supporter-verified">
          <span className="supporter-badge">{t.supporter.verified}</span>
          {credential.issuedAt && (
            <span className="muted">
              <time dateTime={credential.issuedAt.toISOString()}>{t.supporter.issuedAt(dateTime(credential.issuedAt, lang))}</time>
            </span>
          )}
          {credential.txHash && (
            <a href={txUrl(credential.txHash)} target="_blank" rel="noreferrer">
              {t.supporter.viewTx}
            </a>
          )}
        </p>
        {content ? (
          <Exclusive content={content} onHide={hide} />
        ) : rewards.hasExclusive ? (
          <>
            <p className="fine">{t.supporter.revealNote}</p>
            <div className="setup-row">
              <button type="button" className="btn btn-primary" ref={revealRef} onClick={() => void reveal()} disabled={revealPhase !== null}>
                {revealPhase === 'signing'
                  ? t.supporter.revealSigning
                  : revealPhase === 'sending'
                    ? t.supporter.revealLoading
                    : t.supporter.reveal}
              </button>
            </div>
          </>
        ) : (
          <p className="muted">{t.supporter.exclusiveEmpty}</p>
        )}
      </>
    )

  return (
    <div className="panel supporter-card">
      {credential?.status !== 'issued' && <Lead threshold={supporter.threshold} hasExclusive={rewards.hasExclusive} />}
      <div className="goal-progress">
        <div className="goal-numbers">
          <strong id={labelId}>{progressText}</strong>
        </div>
        <div
          className="goal-bar"
          role="progressbar"
          aria-labelledby={labelId}
          aria-valuemin={0}
          aria-valuemax={supporter.threshold}
          aria-valuenow={counted}
          aria-valuetext={progressText}
        >
          <div className="goal-bar-fill" style={{ width: `${pct}%` }} />
        </div>
      </div>
      {action}
      {status}
    </div>
  )
}

/** The unlocked content: plain text (line breaks kept) and an https:// link. Takes focus when it appears. */
function Exclusive({ content, onHide }: { content: ExclusiveContent; onHide: () => void }) {
  const { t } = useI18n()
  const headingRef = useRef<HTMLHeadingElement>(null)
  useEffect(() => {
    headingRef.current?.focus()
  }, [])
  const empty = content.text.length === 0 && content.url === null
  return (
    <div className="supporter-exclusive">
      <h3 className="goal-subtitle" ref={headingRef} tabIndex={-1}>
        {t.supporter.exclusiveTitle}
      </h3>
      {empty && <p className="muted">{t.supporter.exclusiveEmpty}</p>}
      {content.text.length > 0 && <p className="supporter-exclusive-text">{content.text}</p>}
      {content.url && (
        <p>
          <a href={content.url} target="_blank" rel="noreferrer">
            {t.supporter.exclusiveLink}
          </a>
        </p>
      )}
      <div className="setup-row">
        <button type="button" className="btn btn-ghost" onClick={onHide}>
          {t.supporter.hide}
        </button>
      </div>
    </div>
  )
}
