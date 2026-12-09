import { useEffect, useId, useRef, useState } from 'react'
import type { FormEvent } from 'react'
import type { RewardsSummary } from '../../../api/creators'
import type { Messages } from '../../../i18n/en'
import { useI18n } from '../../../i18n'
import {
  charCount,
  EXCLUSIVE_TEXT_MAX,
  EXCLUSIVE_URL_MAX,
  readOwnExclusive,
  rewardsErrorKey,
  THRESHOLD_MAX,
  THRESHOLD_MIN,
  updateRewards,
  wouldDeleteExclusive,
} from '../../../services/supporter'
import type { RewardsDraft, RewardsErrorKey, SignPhase } from '../../../services/supporter'
import { sep53Signer } from '../../../wallet'
import type { Wallet } from '../../../wallet'

/** The text of a rewards error: field problems name their limits. */
function rewardsErrorText(t: Messages, key: RewardsErrorKey): string {
  switch (key) {
    case 'threshold':
      return t.rewardsErrors.threshold(THRESHOLD_MIN, THRESHOLD_MAX)
    case 'text':
      return t.rewardsErrors.text(EXCLUSIVE_TEXT_MAX)
    case 'url':
      return t.rewardsErrors.url(EXCLUSIVE_URL_MAX)
    default:
      return t.rewardsErrors[key]
  }
}

/** Reading the saved text and link when the form opens, so an edit starts from them. */
type Preload = { state: 'idle' } | { state: 'loading'; phase: SignPhase | null } | { state: 'loaded' } | { state: 'failed' }

/**
 * "Edit rewards" for the page's owner: tips needed for the Supporter
 * credential, and the exclusive text and link it unlocks. Signed with the
 * wallet (SEP-53) and saved off-chain by the backend, like the profile.
 * The text and link are private: when there are some, opening the form asks
 * the wallet to sign the access message and fills them in, so changing only
 * the threshold keeps them. If that read fails the fields start empty, and
 * saving with both empty (which deletes them) needs an explicit confirmation.
 */
export function RewardsEditor({
  wallet,
  handle,
  rewards,
  onSaved,
}: {
  wallet: Wallet
  handle: string
  rewards: RewardsSummary
  onSaved: (saved: RewardsSummary) => void
}) {
  const { t } = useI18n()
  const formId = useId()
  const [open, setOpen] = useState(false)
  const [draft, setDraft] = useState<RewardsDraft>(() => toDraft(rewards))
  const [preload, setPreload] = useState<Preload>({ state: 'idle' })
  const [confirmingDelete, setConfirmingDelete] = useState(false)
  const [phase, setPhase] = useState<SignPhase | null>(null)
  const [error, setError] = useState<RewardsErrorKey | null>(null)
  const [saved, setSaved] = useState(false)
  // Bumped on every new read of the current content and when the form closes: a late answer is dropped.
  const preloadRun = useRef(0)
  const editRef = useRef<HTMLButtonElement>(null)
  const titleRef = useRef<HTMLHeadingElement>(null)
  // Where focus goes once the next render is on screen (the form opened or closed).
  const focusNext = useRef<'edit' | 'title' | null>(null)

  useEffect(() => {
    const target = focusNext.current === 'edit' ? editRef.current : focusNext.current === 'title' ? titleRef.current : null
    if (!target) return
    focusNext.current = null
    target.focus()
  })

  const loadingCurrent = preload.state === 'loading'
  const busy = phase !== null
  const set = (field: keyof RewardsDraft) => (e: { target: { value: string } }) => {
    setConfirmingDelete(false)
    setDraft((d) => ({ ...d, [field]: e.target.value }))
  }

  async function loadCurrent() {
    const run = ++preloadRun.current
    setPreload({ state: 'loading', phase: null })
    try {
      const current = await readOwnExclusive(wallet, handle, (p) => {
        if (run === preloadRun.current) setPreload({ state: 'loading', phase: p })
      })
      if (run !== preloadRun.current) return
      setDraft((d) => ({ ...d, ...current }))
      setPreload({ state: 'loaded' })
    } catch (err) {
      if (run !== preloadRun.current) return
      console.error(`[rewards] reading the current exclusive content of @${handle} failed; the form starts it empty`, err)
      setPreload({ state: 'failed' })
    }
  }

  function start() {
    setDraft(toDraft(rewards))
    setError(null)
    setSaved(false)
    setConfirmingDelete(false)
    setOpen(true)
    focusNext.current = 'title'
    if (rewards.hasExclusive) void loadCurrent()
    else setPreload({ state: 'idle' })
  }

  function close() {
    preloadRun.current++
    setPreload({ state: 'idle' })
    setConfirmingDelete(false)
    setOpen(false)
    focusNext.current = 'edit'
  }

  async function save(e: FormEvent) {
    e.preventDefault()
    if (loadingCurrent || busy) return
    setError(null)
    setSaved(false)
    // A save that may delete what is saved: say so first, sign on the second press.
    if (wouldDeleteExclusive(rewards.hasExclusive, draft, preload.state === 'loaded') && !confirmingDelete) {
      setConfirmingDelete(true)
      return
    }
    try {
      const result = await updateRewards(wallet, handle, draft, setPhase)
      onSaved(result)
      close()
      setSaved(true)
    } catch (err) {
      console.error(`[rewards] saving the rewards of @${handle} failed`, err)
      setError(rewardsErrorKey(err))
    } finally {
      setPhase(null)
    }
  }

  const status = (
    <div aria-live="polite">
      {error && <p className="error">{rewardsErrorText(t, error)}</p>}
      {saved && <p className="success">{t.rewards.saved}</p>}
      {/* The submit button shows the phase; this announces it. */}
      {phase && <p className="sr-only">{phase === 'signing' ? t.rewards.signing : t.rewards.saving}</p>}
    </div>
  )

  if (!sep53Signer(wallet)) return <p className="muted">{t.rewards.needsBrowserWallet}</p>

  if (!open)
    return (
      <div className="supporter-edit">
        <button type="button" className="btn btn-ghost" ref={editRef} onClick={start}>
          {t.rewards.edit}
        </button>
        {status}
      </div>
    )

  const textCount = charCount(draft.exclusiveText)
  const textOver = textCount > EXCLUSIVE_TEXT_MAX
  const fieldsLocked = busy || loadingCurrent

  return (
    <form className="supporter-edit supporter-form" aria-labelledby={`${formId}-title`} onSubmit={save}>
      <h3 className="panel-title" id={`${formId}-title`} ref={titleRef} tabIndex={-1}>
        {t.rewards.title}
      </h3>
      <p className="muted">{t.rewards.lead}</p>
      <p className="goal-privacy">{t.rewards.privacy}</p>

      <div className="supporter-preload" aria-live="polite">
        {preload.state === 'loading' && (
          <p className="muted">{preload.phase === 'sending' ? t.rewards.preloadLoading : t.rewards.preloadSigning}</p>
        )}
        {preload.state === 'failed' && <p className="error">{t.rewards.preloadFailed}</p>}
      </div>
      {preload.state === 'failed' && (
        <div className="setup-row supporter-preload-retry">
          <button type="button" className="btn btn-ghost" onClick={() => void loadCurrent()} disabled={busy}>
            {t.rewards.preloadRetry}
          </button>
        </div>
      )}

      <label className="field">
        <span>{t.rewards.threshold}</span>
        <input
          type="number"
          inputMode="numeric"
          min={THRESHOLD_MIN}
          max={THRESHOLD_MAX}
          step={1}
          value={draft.threshold}
          onChange={set('threshold')}
          disabled={busy}
          required
          aria-describedby={`${formId}-threshold-help`}
        />
        <small className="muted" id={`${formId}-threshold-help`}>
          {t.rewards.thresholdHelp(THRESHOLD_MIN, THRESHOLD_MAX)}
        </small>
      </label>

      {/* No native maxLength: it counts UTF-16 units, the backend counts characters (code points). */}
      <label className="field">
        <span>{t.rewards.text}</span>
        <textarea
          value={draft.exclusiveText}
          rows={5}
          onChange={set('exclusiveText')}
          disabled={fieldsLocked}
          aria-invalid={textOver || undefined}
          aria-describedby={`${formId}-text-help`}
        />
        <small className={textOver ? 'supporter-counter-over' : 'muted'} id={`${formId}-text-help`}>
          {t.rewards.textHelp} {t.rewards.counter(textCount, EXCLUSIVE_TEXT_MAX)}
          {textOver && ` ${t.rewardsErrors.text(EXCLUSIVE_TEXT_MAX)}`}
        </small>
      </label>

      <label className="field">
        <span>{t.rewards.url}</span>
        <input
          type="url"
          inputMode="url"
          value={draft.exclusiveUrl}
          placeholder={t.rewards.urlPlaceholder}
          onChange={set('exclusiveUrl')}
          disabled={fieldsLocked}
          aria-describedby={`${formId}-url-help`}
        />
        <small className="muted" id={`${formId}-url-help`}>
          {t.rewards.urlHelp}
        </small>
      </label>

      {confirmingDelete && (
        <p className="error" role="alert">
          {draft.exclusiveText.trim().length === 0 && draft.exclusiveUrl.trim().length === 0
            ? t.rewards.deleteWarning
            : t.rewards.replaceWarning}
        </p>
      )}

      <div className="setup-row">
        <button type="submit" className="btn btn-primary" disabled={fieldsLocked}>
          {phase === 'signing'
            ? t.rewards.signing
            : phase === 'sending'
              ? t.rewards.saving
              : confirmingDelete
                ? t.rewards.deleteConfirm
                : t.rewards.save}
        </button>
        <button type="button" className="btn btn-ghost" onClick={close} disabled={busy}>
          {t.rewards.cancel}
        </button>
      </div>
      {status}
    </form>
  )
}

function toDraft(rewards: RewardsSummary): RewardsDraft {
  return { threshold: String(rewards.supporterThreshold), exclusiveText: '', exclusiveUrl: '' }
}
