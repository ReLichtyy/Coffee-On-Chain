import { useCallback, useEffect, useId, useRef, useState } from 'react'
import type { FormEvent, ReactNode } from 'react'
import { ApiError } from '../../../api/client'
import { fetchCurrentGoal, fetchGoal } from '../../../api/goals'
import type { Goal } from '../../../api/goals'
import { accountUrl, contractUrl, txUrl } from '../../../config'
import { useI18n } from '../../../i18n'
import type { Phase, PhaseListener } from '../../../lib/contract'
import { ago, clockTime, dateTime, money, parseUsdc, shortAddress } from '../../../lib/format'
import {
  afterTrustlessFee,
  completeGoal,
  contributeToGoal,
  createGoal,
  GOAL_CONTRIBUTION_MIN,
  GOAL_DESCRIPTION_MAX,
  GOAL_EVIDENCE_MAX,
  GOAL_MAX_DURATION_S,
  GOAL_MIN_DURATION_S,
  GOAL_TARGET_MAX,
  GOAL_TARGET_MIN,
  GOAL_TITLE_MAX,
  goalErrorKey,
  goalOpen,
  goalRemaining,
  goalTxDeadOnResend,
  goalTxDiscardableAt,
  GoalTxUnconfirmedError,
  loadPendingGoalTx,
  resendGoalTx,
  storePendingGoalTx,
} from '../../../services/goals'
import type { GoalErrorKey, GoalTxKind, SignedGoalTx } from '../../../services/goals'
import type { Wallet } from '../../../wallet'
import { useWallet } from '../../../wallet/useWallet'
import { AccountSetup, useAccount } from '../../../components/AccountSetup'

type GoalLoad =
  | { state: 'loading' }
  | { state: 'none' }
  | { state: 'unavailable' }
  | { state: 'error' }
  | { state: 'ok'; goal: Goal }

/** How often to re-read a goal while the backend's worker moves it (release, refund). */
const WAITING_POLL_MS = 10_000
/** Longest single timer (setTimeout overflows past ~24.8 days and fires at once). */
const MAX_TIMER_MS = 24 * 60 * 60 * 1000
/** How often relative times ("ends in 5 minutes") and the open/closed state are recomputed. */
const CLOCK_TICK_MS = 30_000

/** The current time, updated every `CLOCK_TICK_MS`: render reads this instead of `Date.now()`. */
function useNow(): number {
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), CLOCK_TICK_MS)
    return () => clearInterval(timer)
  }, [])
  return now
}

/**
 * The creator's goal with a Trustless Work escrow (docs/decisiones/0011):
 * progress, contributions and the action that fits who is looking (chip in,
 * mark as done, create one). Failures here never break the rest of the page.
 */
export function GoalSection({ handle, owner }: { handle: string; owner: string }) {
  const { t } = useI18n()
  const { wallet } = useWallet()
  const headingId = useId()
  const headingRef = useRef<HTMLHeadingElement>(null)
  const now = useNow()
  const [load, setLoad] = useState<GoalLoad>({ state: 'loading' })
  const tx = useGoalTx(handle, wallet?.address ?? null)
  const [done, setDone] = useState<Done | null>(null)

  const read = useCallback(async (): Promise<GoalLoad> => {
    try {
      const goal = await fetchCurrentGoal(handle)
      return goal ? { state: 'ok', goal } : { state: 'none' }
    } catch (err) {
      if (err instanceof ApiError && err.code === 'goals_unavailable') {
        console.warn(`[goal] goals are off on the backend; hiding the goal of @${handle}`, err)
        return { state: 'unavailable' }
      }
      console.error(`[goal] loading the goal of @${handle} failed`, err)
      return { state: 'error' }
    }
  }, [handle])

  useEffect(() => {
    let live = true
    read().then((next) => live && setLoad(next))
    return () => {
      live = false
    }
  }, [read])

  const goal = load.state === 'ok' ? load.goal : null

  // The backend's worker releases, refunds and expires goals on its own, and an
  // open goal closes at its deadline: re-read then, so the page follows along.
  // A failed re-read keeps what is shown.
  useEffect(() => {
    if (!goal) return
    const untilDeadline = goal.deadline.getTime() - Date.now()
    const waiting = goal.status === 'completed' || goal.status === 'refunding' || (goal.status === 'active' && untilDeadline <= 0)
    if (!waiting && goal.status !== 'active') return
    const delay = waiting ? WAITING_POLL_MS : Math.min(untilDeadline + 1_000, MAX_TIMER_MS)
    let live = true
    const timer = setTimeout(() => {
      fetchGoal(goal.id)
        .then((next) => live && setLoad({ state: 'ok', goal: next }))
        .catch((err: unknown) => {
          console.warn(`[goal] re-reading goal ${goal.id} failed; keeping the current one`, err)
          // Same goal, new object: schedules the next try.
          if (live) setLoad({ state: 'ok', goal: { ...goal } })
        })
    }, delay)
    return () => {
      live = false
      clearTimeout(timer)
    }
  }, [goal])

  /** After a transaction went through: say so and bring focus back to the section. */
  const announce = useCallback((kind: GoalTxKind) => {
    setDone((d) => ({ kind, seq: (d?.seq ?? 0) + 1 }))
    headingRef.current?.focus()
  }, [])

  /** After a transaction went through: show the goal it returned and say so. */
  const succeed = useCallback(
    (kind: GoalTxKind, next: Goal) => {
      setLoad({ state: 'ok', goal: next })
      announce(kind)
    },
    [announce],
  )

  /** After a `goal_conflict` (or a transaction of another goal): show how the current goal stands now. A failed read keeps what is shown (`read` logs it). */
  const reread = useCallback(() => {
    void read().then((next) => {
      if (next.state === 'ok' || next.state === 'none') setLoad(next)
    })
  }, [read])

  const { run, retry, clearError } = tx

  const act = useCallback<GoalActions['act']>(
    async (kind, what, action) => {
      setDone(null)
      const result = await run(what, action, false)
      if (!result) return false
      if (result.ok) {
        succeed(kind, result.goal)
        return true
      }
      if (result.key === 'conflict') reread()
      return false
    },
    [run, succeed, reread],
  )

  /**
   * "Check whether it went through": sends the same signed XDR again. The
   * backend looks its hash up on-chain first, so this records it if it already
   * landed, sends it if it did not, and never lets it land twice. Reading the
   * goal instead could miss a transaction that landed before the worker
   * recorded it, and lead to signing a second one. A transaction restored
   * from sessionStorage may belong to an earlier goal of this page: then the
   * goal it returns is not the one shown, so the current one is read instead.
   */
  const checkPending = useCallback(async () => {
    if (!retry) return
    setDone(null)
    const result = await run(`checking transaction ${retry.transactionId} (sending it again)`, (onPhase) => resendGoalTx(retry, onPhase), true)
    if (result?.ok) {
      if (result.goal.id === goal?.id) succeed(retry.kind, result.goal)
      else {
        announce(retry.kind)
        reread()
      }
    } else if (result?.ok === false && result.key === 'conflict') reread()
  }, [retry, run, succeed, announce, reread, goal?.id])

  const clearStatus = useCallback(() => {
    clearError()
    setDone(null)
  }, [clearError])

  const actions: GoalActions = { act, busy: tx.busy, locked: tx.locked, phase: tx.phase, done, clearStatus }
  const isOwner = wallet?.address === owner
  const quiet = tx.retry === null && tx.error === null && done === null

  // Visitors see the section only once there is a goal to show (nothing while
  // it loads, so a page without a goal never flashes one); a failed load is
  // already logged by `read`, and only the owner gets the retry button.
  if (!isOwner && quiet && load.state !== 'ok') return null

  let body: ReactNode
  if (load.state === 'loading')
    body = (
      <div className="skel goal-skel" role="status">
        <span className="sr-only">{t.goal.loading}</span>
      </div>
    )
  else if (load.state === 'unavailable') body = <p className="muted">{t.goal.unavailable}</p>
  else if (load.state === 'error')
    body = (
      <div className="setup" role="alert">
        <p className="error">{t.goal.loadError}</p>
        <div className="setup-row">
          <button
            type="button"
            className="btn btn-ghost"
            onClick={() => {
              setLoad({ state: 'loading' })
              read().then(setLoad)
            }}
          >
            {t.goal.retryLoad}
          </button>
        </div>
      </div>
    )
  else if (load.state === 'none') body = wallet && <CreateGoal wallet={wallet} handle={handle} first now={now} actions={actions} />
  else body = <GoalView goal={load.goal} handle={handle} wallet={wallet} isOwner={isOwner} now={now} actions={actions} />

  return (
    <section className="card goal" aria-labelledby={headingId}>
      <h2 className="card-title goal-section-title" id={headingId} ref={headingRef} tabIndex={-1}>
        {t.goal.title}
      </h2>
      {body}
      <GoalTxStatus tx={tx} done={done} now={now} onCheck={() => void checkPending()} />
    </section>
  )
}

function GoalView({
  goal,
  handle,
  wallet,
  isOwner,
  now,
  actions,
}: {
  goal: Goal
  handle: string
  wallet: Wallet | null
  isOwner: boolean
  now: number
  actions: GoalActions
}) {
  const ended = goal.status === 'released' || goal.status === 'refunded' || goal.status === 'expired'
  const pastDeadline = now >= goal.deadline.getTime()

  let action: ReactNode = null
  if (isOwner && wallet) {
    if (ended) action = <CreateGoal wallet={wallet} handle={handle} first={false} now={now} actions={actions} />
    else if (goal.status === 'active' && !pastDeadline)
      action = goalRemaining(goal) === 0n ? <CompleteGoal wallet={wallet} goal={goal} actions={actions} /> : <OwnerShare />
  } else if (goalOpen(goal, now)) {
    action = <Contribute goal={goal} actions={actions} />
  }

  return (
    <div className={action ? 'goal-grid' : undefined}>
      <GoalDetails goal={goal} handle={handle} now={now} />
      {action}
    </div>
  )
}

function GoalDetails({ goal, handle, now }: { goal: Goal; handle: string; now: number }) {
  const { t, lang } = useI18n()
  const labelId = useId()
  const pct = goal.target > 0n ? Math.min(100, Number((goal.raised * 10_000n) / goal.target) / 100) : 0
  const past = now >= goal.deadline.getTime()
  const when = ago(goal.deadline, lang) ?? (past ? t.goal.justNow : t.goal.soon)
  const at = dateTime(goal.deadline, lang)
  // Funds still in the escrow, waiting on the deadline or the release.
  const live = goal.status === 'active' || goal.status === 'completed' || goal.status === 'refunding'
  // A completed or released goal ended by reaching its target, not at the deadline.
  const showDeadline = goal.status !== 'completed' && goal.status !== 'released'

  let note: ReactNode = null
  if (goal.status === 'active' && past) note = <p className="muted">{t.goal.closingNote}</p>
  else if (goal.status === 'active' && goalRemaining(goal) === 0n) note = <p className="muted">{t.goal.fullNote}</p>
  else if (goal.status === 'completed') note = <p className="success">{t.goal.completedNote}</p>
  else if (goal.status === 'refunding') note = <p className="muted">{t.goal.refundingNote}</p>
  else if (goal.status === 'expired') note = <p className="muted">{t.goal.expiredNote}</p>
  else if (goal.status === 'released')
    note = (
      <p className="success">
        {t.goal.released(handle, money(afterTrustlessFee(goal.raised), lang))}{' '}
        {goal.releaseTxHash && (
          <a href={txUrl(goal.releaseTxHash)} target="_blank" rel="noreferrer">
            {t.goal.viewRelease}
          </a>
        )}
      </p>
    )
  else if (goal.status === 'refunded')
    note = (
      <p className="success">
        {t.goal.refunded}{' '}
        {goal.refundTxHash && (
          <a href={txUrl(goal.refundTxHash)} target="_blank" rel="noreferrer">
            {t.goal.viewRefund}
          </a>
        )}
      </p>
    )

  return (
    <article className="panel goal-card">
      <div className="goal-head">
        <h3 className="panel-title goal-title">{goal.title}</h3>
        <span className="goal-status">{t.goal.status[goal.status]}</span>
      </div>
      <p className="goal-desc">{goal.description}</p>

      <div className="goal-progress">
        <div className="goal-numbers">
          <strong id={labelId}>{t.goal.progress(money(goal.raised, lang), money(goal.target, lang))}</strong>
          <span className="muted">{t.goal.supporters(goal.contributors)}</span>
        </div>
        <div
          className="goal-bar"
          role="progressbar"
          aria-labelledby={labelId}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.floor(pct)}
          aria-valuetext={t.goal.progress(money(goal.raised, lang), money(goal.target, lang))}
        >
          <div className="goal-bar-fill" style={{ width: `${pct}%` }} />
        </div>
        {showDeadline && (
          <p className="muted goal-deadline">
            <time dateTime={goal.deadline.toISOString()}>{past ? t.goal.ended(when, at) : t.goal.endsIn(when, at)}</time>
          </p>
        )}
      </div>

      {note}

      {goal.evidence && (
        <div className="goal-evidence">
          <strong>{t.goal.evidence}</strong>
          <p>{goal.evidence}</p>
        </div>
      )}

      {(live || goal.escrowId) && (
        <p className="fine">
          {live && <>{t.goal.escrowNote} </>}
          {goal.escrowId && (
            <a href={contractUrl(goal.escrowId)} target="_blank" rel="noreferrer">
              {t.goal.escrowLink}
            </a>
          )}
        </p>
      )}
      {goal.status === 'active' && (
        <p className="fine">{t.goal.fee(handle, money(afterTrustlessFee(goal.target), lang), money(goal.target, lang))}</p>
      )}

      <h4 className="goal-subtitle">{t.goal.contributions}</h4>
      {goal.contributions.length === 0 ? (
        <p className="muted">{t.goal.noContributions}</p>
      ) : (
        <>
          <ul className="goal-contribs">
            {goal.contributions.map((c) => (
              <li key={c.txHash}>
                <a className="mono" href={accountUrl(c.contributor)} target="_blank" rel="noreferrer">
                  {shortAddress(c.contributor)}
                </a>
                <strong>{money(c.amount, lang)} USDC</strong>
                <span className="muted">{ago(c.at, lang) ?? t.goal.justNow}</span>
                <a href={txUrl(c.txHash)} target="_blank" rel="noreferrer">
                  {t.goal.viewTx}
                </a>
              </li>
            ))}
          </ul>
          {goal.contributionCount > goal.contributions.length && (
            <p className="muted goal-more">{t.goal.contributionsShown(goal.contributions.length, goal.contributionCount)}</p>
          )}
        </>
      )}
    </article>
  )
}

// ------------------------------------------------------------------ signing

type RunResult = { ok: true; goal: Goal } | { ok: false; key: GoalErrorKey }

/** Whether the last "check whether it went through" found the transaction still unconfirmed. */
type PendingCheck = 'idle' | 'notLanded'

/** The last action that went through, for the success message (`seq` tells two in a row apart). */
interface Done {
  kind: GoalTxKind
  seq: number
}

/** Where a waiting transaction is stored: this creator page and the connected wallet. */
interface PendingSlot {
  handle: string
  address: string
}

/**
 * Phase, error and the signed transaction waiting to be sent again, for the
 * whole section: one goal action runs at a time, and this outlives the form
 * that started it (it unmounts when the goal fills up, closes or changes).
 * The waiting transaction also outlives a reload: it is kept in
 * sessionStorage for this page and wallet (`storePendingGoalTx`).
 */
function useGoalTx(handle: string, address: string | null) {
  const [phase, setPhase] = useState<Phase | null>(null)
  const [error, setError] = useState<GoalErrorKey | null>(null)
  const [retry, setRetryState] = useState<SignedGoalTx | null>(null)
  const [check, setCheck] = useState<PendingCheck>('idle')
  // Refs, not state: read synchronously so a double click can't start a second run.
  const retryRef = useRef<SignedGoalTx | null>(null)
  const inFlight = useRef(false)
  const slotRef = useRef<PendingSlot | null>(null)

  /** Keeps (or forgets) the waiting transaction of `slot`, in storage and, while it is still the current one, on screen. */
  const settle = useCallback((slot: PendingSlot | null, signed: SignedGoalTx | null) => {
    if (slot) storePendingGoalTx(slot.handle, slot.address, signed)
    if (slotRef.current !== slot) return
    retryRef.current = signed
    setRetryState(signed)
  }, [])

  // Another page or wallet (or the first render): show the transaction waiting
  // there, if any. Adjusted while rendering, so no frame shows the forms unlocked.
  const slotKey = address ? `${handle}:${address}` : null
  const [shownSlot, setShownSlot] = useState<string | null | undefined>(undefined)
  if (shownSlot !== slotKey) {
    setShownSlot(slotKey)
    const restored = address ? loadPendingGoalTx(handle, address) : null
    if (restored) console.warn(`[goal] restored signed transaction ${restored.transactionId} waiting to be checked`)
    setRetryState(restored)
    setError(restored ? 'unconfirmed' : null)
    setCheck('idle')
  }
  useEffect(() => {
    slotRef.current = address ? { handle, address } : null
  }, [handle, address])
  useEffect(() => {
    retryRef.current = retry
  }, [retry])

  /**
   * Runs `action`. Resolves to its outcome, or `null` when it did not start:
   * another one is in flight, or (`resend` false) a signed transaction is still
   * waiting, and a new one could pay or deploy twice. The waiting transaction
   * is kept until it goes through, the backend says it can never land, or the
   * person discards it once it expired.
   */
  const run = useCallback(
    async (what: string, action: (onPhase: PhaseListener) => Promise<Goal>, resend: boolean): Promise<RunResult | null> => {
      if (inFlight.current) return null
      if (!resend && retryRef.current) {
        console.warn(`[goal] ${what}: not started, transaction ${retryRef.current.transactionId} is still waiting to be sent again`)
        return null
      }
      const slot = slotRef.current
      inFlight.current = true
      setError(null)
      setCheck('idle')
      try {
        const goal = await action(setPhase)
        settle(slot, null)
        return { ok: true, goal }
      } catch (err) {
        console.error(`[goal] ${what} failed`, err)
        const key = goalErrorKey(err)
        if (err instanceof GoalTxUnconfirmedError) {
          settle(slot, err.signed)
          // A check that still finds nothing: it may be on its way, not failed.
          if (resend && key === 'unconfirmed') setCheck('notLanded')
          else setError(key)
        } else {
          setError(key)
          // Only a definite "it can never land" drops it: a goal_conflict, say,
          // may come while an earlier send of it is still in the mempool.
          if (resend && goalTxDeadOnResend(err)) settle(slot, null)
        }
        return { ok: false, key }
      } finally {
        inFlight.current = false
        setPhase(null)
      }
    },
    [settle],
  )

  /** Drops the waiting transaction; only once it can no longer land (`goalTxDiscardableAt`). */
  const discard = useCallback(() => {
    const signed = retryRef.current
    if (!signed || inFlight.current) return
    const at = goalTxDiscardableAt(signed)
    if (at === null || Date.now() < at) {
      console.warn(`[goal] not discarding signed transaction ${signed.transactionId}: it may still land`)
      return
    }
    console.warn(`[goal] discarding signed transaction ${signed.transactionId}: it expired (maxTime ${signed.maxTime}) and can no longer land`)
    settle(slotRef.current, null)
    setError(null)
    setCheck('idle')
  }, [settle])

  /** Clears an old error, except the one that explains a waiting transaction. */
  const clearError = useCallback(() => {
    if (!retryRef.current) setError(null)
  }, [])

  const busy = phase !== null
  // Leaving now could lose a signed transaction: warn while one is in flight or
  // waits (the stored copy survives a reload, not closing the tab).
  const unsettled = busy || retry !== null
  useEffect(() => {
    if (!unsettled) return
    const warn = (e: BeforeUnloadEvent) => e.preventDefault()
    window.addEventListener('beforeunload', warn)
    return () => window.removeEventListener('beforeunload', warn)
  }, [unsettled])

  return { phase, error, retry, check, busy, locked: busy || retry !== null, run, discard, clearError }
}

/** What the goal actions get from GoalSection. */
interface GoalActions {
  /** Runs a signed action; resolves to true once it went through. */
  act: (kind: GoalTxKind, what: string, action: (onPhase: PhaseListener) => Promise<Goal>) => Promise<boolean>
  /** Something is in flight: the form shows its phase. */
  busy: boolean
  /** Busy, or a signed transaction waits to be sent again: no new submit. */
  locked: boolean
  phase: Phase | null
  done: Done | null
  /** Clears the section's old message, e.g. when a form opens. */
  clearStatus: () => void
}

function usePhaseLabel() {
  const { t } = useI18n()
  return (phase: Phase | null, idle: string) =>
    phase === 'signing' ? t.goal.signing : phase === 'sending' ? t.goal.sending : phase ? t.goal.preparing : idle
}

/** The section's status: phase for screen readers, error, success, and the controls of a waiting transaction. */
function GoalTxStatus({
  tx,
  done,
  now,
  onCheck,
}: {
  tx: ReturnType<typeof useGoalTx>
  done: Done | null
  now: number
  onCheck: () => void
}) {
  const { t, lang } = useI18n()
  const label = usePhaseLabel()
  const doneText: Record<GoalTxKind, string> = { create: t.goal.created, contribute: t.goal.contributed, complete: t.goal.completed }
  const discardAt = tx.retry ? goalTxDiscardableAt(tx.retry) : null
  const canDiscard = discardAt !== null && now >= discardAt
  return (
    <div className="goal-tx">
      <div aria-live="polite">
        {tx.phase && (tx.retry ? <p className="muted">{t.goal.checking}</p> : <p className="sr-only">{label(tx.phase, '')}</p>)}
        {tx.error && <p className="error">{t.goalErrors[tx.error]}</p>}
        {tx.retry && !tx.busy && tx.check === 'notLanded' && <p className="muted">{t.goal.notLanded}</p>}
        {done && <p className="success">{doneText[done.kind]}</p>}
      </div>
      {tx.retry && !tx.busy && (
        <>
          <p className="fine">
            {discardAt === null
              ? t.goal.noDiscard
              : canDiscard
                ? t.goal.discardReady
                : t.goal.discardAfter(clockTime(new Date(discardAt), lang))}
          </p>
          <div className="setup-row">
            <button type="button" className="btn btn-primary" onClick={onCheck}>
              {t.goal.checkLanded}
            </button>
            {canDiscard && (
              <button type="button" className="btn btn-ghost" onClick={tx.discard}>
                {t.goal.discard}
              </button>
            )}
          </div>
        </>
      )}
    </div>
  )
}

/** Shown instead of a goal action when the connected wallet is Cavos. */
function CavosNotice() {
  const { t } = useI18n()
  const { connectExtension, connecting } = useWallet()
  return (
    <div className="setup">
      <p>{t.goal.needsBrowserWallet}</p>
      <button type="button" className="btn btn-primary btn-block" onClick={connectExtension} disabled={connecting}>
        {connecting ? t.nav.connecting : t.goal.connectExtension}
      </button>
    </div>
  )
}

// ------------------------------------------------------------------ actions

function Contribute({ goal, actions }: { goal: Goal; actions: GoalActions }) {
  const { t, lang } = useI18n()
  const { wallet } = useWallet()
  const { account, loadFailed, refresh } = useAccount()
  const formId = useId()
  const label = usePhaseLabel()
  const inputRef = useRef<HTMLInputElement>(null)
  const [text, setText] = useState('')
  const [problem, setProblem] = useState<'amount' | 'amountOver' | null>(null)
  const { act, done, locked, phase } = actions

  const remaining = goalRemaining(goal)
  const amount = parseUsdc(text)
  const valid = amount !== null && amount >= GOAL_CONTRIBUTION_MIN && amount <= remaining
  const needUsdc = valid ? amount : 0n
  const ready = !!wallet && wallet.kind !== 'cavos' && !!account?.exists && account.hasUsdc && account.usdc >= needUsdc

  // A confirmed contribution (from this form or "send it again") changed the wallet's balance.
  useEffect(() => {
    if (done?.kind !== 'contribute') return
    refresh().catch((err: unknown) => console.error('[goal] refreshing the wallet after a contribution failed', err))
  }, [done, refresh])

  async function submit(e: FormEvent) {
    e.preventDefault()
    if (locked) return
    if (amount === null || amount < GOAL_CONTRIBUTION_MIN || amount > remaining) {
      setProblem(amount !== null && amount > remaining ? 'amountOver' : 'amount')
      inputRef.current?.focus()
      return
    }
    setProblem(null)
    if (!wallet) return
    const ok = await act('contribute', `contributing to goal ${goal.id}`, (onPhase) => contributeToGoal(wallet, goal, amount, onPhase))
    if (ok) setText('')
  }

  return (
    <form className="panel goal-action" aria-labelledby={`${formId}-title`} onSubmit={submit} noValidate>
      <h3 className="panel-title" id={`${formId}-title`}>
        {t.goal.contributeTitle}
      </h3>
      <label className="field">
        <span>{t.goal.amount}</span>
        <input
          ref={inputRef}
          inputMode="decimal"
          autoComplete="off"
          value={text}
          placeholder="5"
          onChange={(e) => {
            setText(e.target.value)
            setProblem(null)
          }}
          disabled={locked}
          aria-invalid={problem !== null}
          aria-describedby={`${formId}-help ${formId}-problem`}
        />
        <small className="muted" id={`${formId}-help`}>
          {t.goal.amountHelp(money(remaining, lang))}
        </small>
      </label>
      <p id={`${formId}-problem`} className={problem ? 'error' : 'sr-only'} role={problem ? 'alert' : undefined}>
        {problem === 'amount' ? t.goalProblems.amount : problem === 'amountOver' ? t.goalProblems.amountOver(money(remaining, lang)) : ''}
      </p>
      {valid && <p className="fine">{t.goal.refundNote(money(afterTrustlessFee(amount), lang))}</p>}

      {wallet?.kind === 'cavos' ? (
        <CavosNotice />
      ) : !ready ? (
        <AccountSetup account={account} refresh={refresh} loadFailed={loadFailed} needUsdc={needUsdc} extensionOnly />
      ) : (
        <button type="submit" className="btn btn-primary btn-block btn-lg" disabled={locked}>
          {label(phase, valid ? t.goal.contributeAmount(money(amount, lang)) : t.goal.contribute)}
        </button>
      )}
    </form>
  )
}

function CompleteGoal({ wallet, goal, actions }: { wallet: Wallet; goal: Goal; actions: GoalActions }) {
  const { t } = useI18n()
  const formId = useId()
  const label = usePhaseLabel()
  const [evidence, setEvidence] = useState('')
  const { act, locked, phase } = actions

  async function submit(e: FormEvent) {
    e.preventDefault()
    if (locked) return
    await act('complete', `completing goal ${goal.id}`, (onPhase) => completeGoal(wallet, goal, evidence, onPhase))
  }

  if (wallet.kind === 'cavos')
    return (
      <div className="panel goal-action">
        <h3 className="panel-title">{t.goal.completeTitle}</h3>
        <CavosNotice />
      </div>
    )

  return (
    <form className="panel goal-action" aria-labelledby={`${formId}-title`} onSubmit={submit}>
      <h3 className="panel-title" id={`${formId}-title`}>
        {t.goal.completeTitle}
      </h3>
      <p className="muted">{t.goal.completeLead}</p>
      <label className="field">
        <span>{t.goal.evidenceLabel}</span>
        <textarea
          value={evidence}
          maxLength={GOAL_EVIDENCE_MAX}
          rows={3}
          onChange={(e) => setEvidence(e.target.value)}
          disabled={locked}
          aria-describedby={`${formId}-help`}
        />
        <small className="muted" id={`${formId}-help`}>
          {t.goal.evidenceHelp} {t.goal.counter(evidence.length, GOAL_EVIDENCE_MAX)}
        </small>
      </label>
      <button type="submit" className="btn btn-primary btn-block" disabled={locked}>
        {label(phase, t.goal.complete)}
      </button>
    </form>
  )
}

function OwnerShare() {
  const { t } = useI18n()
  return (
    <div className="panel goal-action">
      <p className="setup muted">{t.goal.ownerShare}</p>
    </div>
  )
}

interface CreateDraft {
  title: string
  description: string
  target: string
  deadline: string
}

type CreateProblem = 'title' | 'description' | 'target' | 'deadline'

/** `date` as the value of a `datetime-local` input, in the browser's time zone. */
function toLocalInput(date: Date): string {
  const pad = (n: number) => String(n).padStart(2, '0')
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(date.getHours())}:${pad(date.getMinutes())}`
}

const DEFAULT_DURATION_MS = 7 * 24 * 60 * 60 * 1000

function emptyDraft(): CreateDraft {
  return { title: '', description: '', target: '', deadline: toLocalInput(new Date(Date.now() + DEFAULT_DURATION_MS)) }
}

function CreateGoal({
  wallet,
  handle,
  first,
  now,
  actions,
}: {
  wallet: Wallet
  handle: string
  /** No goal yet (vs. after one ended): only changes the button text. */
  first: boolean
  /** For the deadline input's bounds; the submit checks against the real clock. */
  now: number
  actions: GoalActions
}) {
  const { t } = useI18n()
  const formId = useId()
  const label = usePhaseLabel()
  const [open, setOpen] = useState(false)
  const [draft, setDraft] = useState<CreateDraft>(emptyDraft)
  const [problem, setProblem] = useState<CreateProblem | null>(null)
  const fields = {
    title: useRef<HTMLInputElement>(null),
    description: useRef<HTMLTextAreaElement>(null),
    target: useRef<HTMLInputElement>(null),
    deadline: useRef<HTMLInputElement>(null),
  }
  const { act, busy, locked, phase, clearStatus } = actions
  const problemId = `${formId}-problem`
  const set = (field: keyof CreateDraft) => (e: { target: { value: string } }) => {
    setDraft((d) => ({ ...d, [field]: e.target.value }))
    setProblem(null)
  }
  /** The field's help, plus the problem text while that field is the invalid one. */
  const describedBy = (field: CreateProblem, helpId: string) => (problem === field ? `${helpId} ${problemId}` : helpId)

  function start() {
    setDraft(emptyDraft())
    setProblem(null)
    clearStatus()
    setOpen(true)
  }

  function invalid(field: CreateProblem) {
    setProblem(field)
    fields[field].current?.focus()
  }

  async function submit(e: FormEvent) {
    e.preventDefault()
    if (locked) return
    const title = draft.title.trim()
    const description = draft.description.trim()
    const target = parseUsdc(draft.target)
    const deadlineMs = new Date(draft.deadline).getTime()
    const now = Date.now()
    if (!title) return invalid('title')
    if (!description) return invalid('description')
    if (target === null || target < GOAL_TARGET_MIN || target > GOAL_TARGET_MAX) return invalid('target')
    if (Number.isNaN(deadlineMs) || deadlineMs - now < GOAL_MIN_DURATION_S * 1000 || deadlineMs - now > GOAL_MAX_DURATION_S * 1000)
      return invalid('deadline')
    setProblem(null)
    const deadline = Math.floor(deadlineMs / 1000)
    const ok = await act('create', `creating a goal for @${handle}`, (onPhase) =>
      createGoal(wallet, handle, { title, description, target, deadline }, onPhase),
    )
    if (ok) setOpen(false)
  }

  if (wallet.kind === 'cavos')
    return (
      <div className="panel goal-action">
        <h3 className="panel-title">{t.goal.createTitle}</h3>
        <CavosNotice />
      </div>
    )

  if (!open)
    return (
      <div className="goal-action">
        <button type="button" className="btn btn-primary" onClick={start} disabled={locked}>
          {first ? t.goal.createOpen : t.goal.createAnother}
        </button>
      </div>
    )

  const problemText = problem ? t.goalProblems[problem] : ''
  return (
    <form className="panel goal-action goal-form" aria-labelledby={`${formId}-title`} onSubmit={submit} noValidate>
      <h3 className="panel-title" id={`${formId}-title`}>
        {t.goal.createTitle}
      </h3>
      <p className="muted">{t.goal.createLead}</p>
      <p className="goal-privacy">{t.goal.privacy}</p>

      <label className="field">
        <span>{t.goal.goalTitle}</span>
        <input
          ref={fields.title}
          value={draft.title}
          maxLength={GOAL_TITLE_MAX}
          onChange={set('title')}
          disabled={locked}
          aria-invalid={problem === 'title'}
          aria-describedby={describedBy('title', `${formId}-title-help`)}
        />
        <small className="muted" id={`${formId}-title-help`}>
          {t.goal.counter(draft.title.length, GOAL_TITLE_MAX)}
        </small>
      </label>

      <label className="field">
        <span>{t.goal.goalDescription}</span>
        <textarea
          ref={fields.description}
          value={draft.description}
          maxLength={GOAL_DESCRIPTION_MAX}
          rows={3}
          onChange={set('description')}
          disabled={locked}
          aria-invalid={problem === 'description'}
          aria-describedby={describedBy('description', `${formId}-desc-help`)}
        />
        <small className="muted" id={`${formId}-desc-help`}>
          {t.goal.counter(draft.description.length, GOAL_DESCRIPTION_MAX)}
        </small>
      </label>

      <label className="field">
        <span>{t.goal.target}</span>
        <input
          ref={fields.target}
          inputMode="decimal"
          autoComplete="off"
          value={draft.target}
          placeholder="50"
          onChange={set('target')}
          disabled={locked}
          aria-invalid={problem === 'target'}
          aria-describedby={describedBy('target', `${formId}-target-help`)}
        />
        <small className="muted" id={`${formId}-target-help`}>
          {t.goal.targetHelp}
        </small>
      </label>

      <label className="field">
        <span>{t.goal.deadline}</span>
        <input
          ref={fields.deadline}
          type="datetime-local"
          value={draft.deadline}
          min={toLocalInput(new Date(now + GOAL_MIN_DURATION_S * 1000 + 60_000))}
          max={toLocalInput(new Date(now + GOAL_MAX_DURATION_S * 1000))}
          onChange={set('deadline')}
          disabled={locked}
          aria-invalid={problem === 'deadline'}
          aria-describedby={describedBy('deadline', `${formId}-deadline-help`)}
        />
        <small className="muted" id={`${formId}-deadline-help`}>
          {t.goal.deadlineHelp}
        </small>
      </label>

      <p id={problemId} className={problem ? 'error' : 'sr-only'} role={problem ? 'alert' : undefined}>
        {problemText}
      </p>

      <div className="setup-row">
        <button type="submit" className="btn btn-primary" disabled={locked}>
          {label(phase, t.goal.create)}
        </button>
        <button type="button" className="btn btn-ghost" onClick={() => setOpen(false)} disabled={busy}>
          {t.goal.cancel}
        </button>
      </div>
    </form>
  )
}
