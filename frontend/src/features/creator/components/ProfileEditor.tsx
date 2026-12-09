import { useId, useState } from 'react'
import type { FormEvent, ReactNode } from 'react'
import type { CreatorWithProfile, Profile } from '../../../api/creators'
import { useI18n } from '../../../i18n'
import { AVATAR_URL_MAX, BIO_MAX, DISPLAY_NAME_MAX, profileErrorKey, updateProfile } from '../../../services/profile'
import type { ProfileDraft, ProfileErrorKey, ProfilePhase } from '../../../services/profile'
import { sep53Signer } from '../../../wallet'
import type { Wallet } from '../../../wallet'

/**
 * "Edit profile" for the page's owner: a form for name, bio and photo URL,
 * signed with the wallet (SEP-53) and saved off-chain by the backend.
 */
export function ProfileEditor({
  wallet,
  handle,
  profile,
  onSaved,
}: {
  wallet: Wallet
  handle: string
  profile: Profile
  onSaved: (saved: CreatorWithProfile) => void
}) {
  const { t } = useI18n()
  const formId = useId()
  const [open, setOpen] = useState(false)
  const [draft, setDraft] = useState<ProfileDraft>(() => toDraft(profile))
  const [phase, setPhase] = useState<ProfilePhase | null>(null)
  const [error, setError] = useState<ProfileErrorKey | null>(null)
  const [saved, setSaved] = useState(false)

  const busy = phase !== null
  const set = (field: keyof ProfileDraft) => (e: { target: { value: string } }) => setDraft((d) => ({ ...d, [field]: e.target.value }))

  function start() {
    setDraft(toDraft(profile))
    setError(null)
    setSaved(false)
    setOpen(true)
  }

  async function save(e: FormEvent) {
    e.preventDefault()
    setError(null)
    setSaved(false)
    try {
      const result = await updateProfile(wallet, handle, draft, setPhase)
      onSaved(result)
      setOpen(false)
      setSaved(true)
    } catch (err) {
      console.error(`[profile] saving the profile of @${handle} failed`, err)
      setError(profileErrorKey(err))
    } finally {
      setPhase(null)
    }
  }

  const status = (
    <div aria-live="polite">
      {error && (
        <p className="error">
          {error === 'invalid' ? t.profileErrors.invalid(DISPLAY_NAME_MAX, BIO_MAX) : t.profileErrors[error]}
        </p>
      )}
      {saved && <p className="success">{t.profile.saved}</p>}
      {/* The submit button shows the phase; this announces it. */}
      {phase && <p className="sr-only">{phase === 'signing' ? t.profile.signing : t.profile.saving}</p>}
    </div>
  )

  // One card for every state: the title and what the profile is stay put,
  // the body switches between the note, the edit button and the form.
  const titleId = `${formId}-title`
  let body: ReactNode | undefined
  if (!sep53Signer(wallet)) body = <p className="muted">{t.profile.needsBrowserWallet}</p>
  else if (!open)
    body = (
      <>
        <div className="form-actions">
          <button type="button" className="btn btn-ghost" onClick={start}>
            {t.profile.edit}
          </button>
        </div>
        {status}
      </>
    )

  return (
    <section className="card form profile-editor" aria-labelledby={titleId}>
      <div className="form-h">
        <h2 id={titleId}>{t.profile.title}</h2>
      </div>
      <p className="form-lead">{t.profile.lead}</p>
      {body ?? (
        <form className="profile-form" aria-labelledby={titleId} onSubmit={save}>
          <label className="field">
            <span>{t.profile.displayName}</span>
            <input
              value={draft.displayName}
              maxLength={DISPLAY_NAME_MAX}
              onChange={set('displayName')}
              disabled={busy}
              autoComplete="name"
              aria-describedby={`${formId}-name-help`}
            />
            <small className="muted" id={`${formId}-name-help`}>
              {t.profile.displayNameHelp(handle)} {t.profile.counter(draft.displayName.length, DISPLAY_NAME_MAX)}
            </small>
          </label>

          <label className="field">
            <span>{t.profile.bio}</span>
            <textarea
              value={draft.bio}
              maxLength={BIO_MAX}
              rows={4}
              onChange={set('bio')}
              disabled={busy}
              aria-describedby={`${formId}-bio-help`}
            />
            <small className="muted" id={`${formId}-bio-help`}>
              {t.profile.counter(draft.bio.length, BIO_MAX)}
            </small>
          </label>

          <label className="field">
            <span>{t.profile.avatarUrl}</span>
            <input
              type="url"
              inputMode="url"
              value={draft.avatarUrl}
              maxLength={AVATAR_URL_MAX}
              placeholder={t.profile.avatarPlaceholder}
              onChange={set('avatarUrl')}
              disabled={busy}
              aria-describedby={`${formId}-avatar-help`}
            />
            <small className="muted" id={`${formId}-avatar-help`}>
              {t.profile.avatarHelp}
            </small>
          </label>

          <div className="form-actions">
            <button type="button" className="btn btn-ghost" onClick={() => setOpen(false)} disabled={busy}>
              {t.profile.cancel}
            </button>
            <button type="submit" className="btn btn-primary" disabled={busy}>
              {phase === 'signing' ? t.profile.signing : phase === 'saving' ? t.profile.saving : t.profile.save}
            </button>
          </div>
          {status}
        </form>
      )}
    </section>
  )
}

function toDraft(profile: Profile): ProfileDraft {
  return { displayName: profile.displayName ?? '', bio: profile.bio ?? '', avatarUrl: profile.avatarUrl ?? '' }
}
