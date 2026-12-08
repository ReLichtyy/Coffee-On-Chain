import { useCallback, useEffect, useState } from 'react'
import { accountUrl, MESSAGE_MAX, txUrl } from '../config'
import type { Tip } from '../api/tips'
import type { CreatorWithProfile, Profile, RewardsSummary } from '../api/creators'
import { errorKey } from '../lib/contract'
import type { Creator, ErrorKey, Phase, Support } from '../lib/contract'
import { shortAddress, usdc } from '../lib/format'
import { linkProps } from '../lib/router'
import { loadCreatorPage } from '../services/creators'
import { tipCreator } from '../services/tips'
import { useWallet } from '../wallet/useWallet'
import { useI18n } from '../i18n'
import { AccountSetup, useAccount } from '../components/AccountSetup'
import { AmountPicker } from '../components/AmountPicker'
import { Cup, Ticket } from '../components/Ticket'
import { ProfileEditor } from '../components/ProfileEditor'
import { GoalSection } from '../components/GoalSection'
import { SupporterSection } from '../components/SupporterSection'

type Load =
  | { state: 'loading' }
  | { state: 'missing' }
  | { state: 'error' }
  | { state: 'ok'; owner: string; creator: Creator; profile: Profile; rewards: RewardsSummary }

export function CreatorPage({ handle }: { handle: string }) {
  const { t } = useI18n()
  const { wallet } = useWallet()
  const [load, setLoad] = useState<Load>({ state: 'loading' })
  const [tips, setTips] = useState<Tip[] | null>(null)

  const fetchAll = useCallback(async (): Promise<[Load, Tip[] | null]> => {
    try {
      const data = await loadCreatorPage(handle)
      if (!data) return [{ state: 'missing' }, null]
      return [{ state: 'ok', owner: data.creator.owner, creator: data.creator, profile: data.profile, rewards: data.rewards }, data.tips]
    } catch (err) {
      console.error(`[creator] loading @${handle} failed`, err)
      return [{ state: 'error' }, null]
    }
  }, [handle])

  // After a tip the page is already showing data: a failed refresh keeps it
  // (and the tip receipt in TipPanel) instead of swapping in the error page.
  const refreshAfterTip = useCallback(async () => {
    try {
      const data = await loadCreatorPage(handle)
      if (!data) {
        console.error(`[creator] @${handle} not found when refreshing after a tip; keeping the current page`)
        return
      }
      setLoad({ state: 'ok', owner: data.creator.owner, creator: data.creator, profile: data.profile, rewards: data.rewards })
      setTips(data.tips)
    } catch (err) {
      console.error(`[creator] refreshing @${handle} after a tip failed; keeping the current page`, err)
    }
  }, [handle])

  // The PUT answers with the saved creator: no second read needed. The
  // rewards stay as shown: only the profile changed.
  const onProfileSaved = useCallback((saved: CreatorWithProfile) => {
    setLoad((prev) =>
      prev.state === 'ok' ? { ...prev, owner: saved.creator.owner, creator: saved.creator, profile: saved.profile } : prev,
    )
  }, [])

  const onRewardsSaved = useCallback((rewards: RewardsSummary) => {
    setLoad((prev) => (prev.state === 'ok' ? { ...prev, rewards } : prev))
  }, [])

  // Tips that went through on this page: the supporter progress reads again on each.
  const [tipSeq, setTipSeq] = useState(0)
  const onTipSent = useCallback(async () => {
    setTipSeq((n) => n + 1)
    await refreshAfterTip()
  }, [refreshAfterTip])

  useEffect(() => {
    let live = true
    fetchAll().then(([l, tp]) => {
      if (!live) return
      setLoad(l)
      setTips(tp)
    })
    return () => {
      live = false
    }
  }, [fetchAll])

  if (load.state === 'loading')
    return (
      <section className="section page-top">
        <div className="wrap muted">{t.creator.loading(handle)}</div>
      </section>
    )

  if (load.state !== 'ok')
    return (
      <section className="section page-top">
        <div className="wrap empty">
          <h1 className="title">{load.state === 'missing' ? t.creator.missingTitle(handle) : t.creator.errorTitle}</h1>
          <p className="lead">{load.state === 'missing' ? t.creator.missingLead : t.creator.errorLead}</p>
          {load.state === 'missing' && (
            <a className="btn btn-primary btn-lg" {...linkProps(`/create?handle=${handle}`)}>
              {t.creator.claim(handle)}
            </a>
          )}
        </div>
      </section>
    )

  const { owner, creator, profile } = load
  const name = profile.displayName ?? `@${creator.handle}`
  return (
    <section className="section page-top">
      <div className="wrap creator">
        <header className="creator-head">
          <CreatorAvatar handle={creator.handle} name={name} url={profile.avatarUrl} />
          <div className="creator-id">
            {/* The @handle is what identifies the page (the name is free text), so it
                stays in the heading, right under the name. <bdi> keeps a
                right-to-left name from reordering it. */}
            <h1 className="creator-name">
              {profile.displayName ? (
                <>
                  <bdi>{profile.displayName}</bdi>
                  <span className="creator-handle">@{creator.handle}</span>
                </>
              ) : (
                `@${creator.handle}`
              )}
            </h1>
            {profile.bio && <p className="creator-bio">{profile.bio}</p>}
            <a className="muted mono" href={accountUrl(owner)} target="_blank" rel="noreferrer">
              {t.creator.explorer(shortAddress(owner))}
            </a>
          </div>
          <dl className="creator-stats">
            <div>
              <dt>{t.creator.stats.coffees}</dt>
              <dd>{creator.coffees}</dd>
            </div>
            <div>
              <dt>{t.creator.stats.tips}</dt>
              <dd>{creator.tips}</dd>
            </div>
            <div>
              <dt>{t.creator.stats.received}</dt>
              <dd>{usdc(creator.total)} USDC</dd>
            </div>
          </dl>
        </header>

        {wallet && wallet.address === owner && (
          <ProfileEditor wallet={wallet} handle={creator.handle} profile={profile} onSaved={onProfileSaved} />
        )}

        <GoalSection handle={creator.handle} owner={owner} />

        <SupporterSection
          handle={creator.handle}
          owner={owner}
          rewards={load.rewards}
          refreshKey={tipSeq}
          onRewardsSaved={onRewardsSaved}
        />

        <div className="creator-grid">
          <TipPanel owner={owner} creator={creator} onSent={onTipSent} />
          <div className="wall">
            <h2 className="wall-title">{t.creator.wall}</h2>
            {tips === null && <p className="muted">{t.creator.wallLoading}</p>}
            {tips?.length === 0 && (
              <div className="wall-empty">
                <Cup size={28} />
                <p>{t.creator.wallEmpty}</p>
              </div>
            )}
            <div className="wall-list">
              {tips?.map((tip) => (
                <Ticket
                  key={tip.id}
                  t={{ from: tip.from, coffees: tip.coffees, amount: usdc(tip.amount), message: tip.message, at: tip.at, txHash: tip.txHash }}
                />
              ))}
            </div>
          </div>
        </div>
      </div>
    </section>
  )
}

/** The creator's photo, or their initial when there is none or it fails to load. */
function CreatorAvatar({ handle, name, url }: { handle: string; name: string; url: string | null }) {
  const { t } = useI18n()
  // Remembers which URL failed, so a new URL (after an edit) is tried again.
  const [failedUrl, setFailedUrl] = useState<string | null>(null)

  if (url && url !== failedUrl)
    return (
      <img
        className="avatar avatar-lg avatar-img"
        src={url}
        alt={t.creator.avatarAlt(name)}
        referrerPolicy="no-referrer"
        onError={() => {
          console.warn(`[creator] the photo of @${handle} failed to load; showing the initial instead`, url)
          setFailedUrl(url)
        }}
      />
    )
  return (
    <span className="avatar avatar-lg" aria-hidden="true">
      {handle[0]?.toUpperCase()}
    </span>
  )
}

function TipPanel({ owner, creator, onSent }: { owner: string; creator: Creator; onSent: () => Promise<void> }) {
  const { t } = useI18n()
  const { wallet } = useWallet()
  const address = wallet?.address ?? null
  const { account, refresh } = useAccount()
  const [coffees, setCoffees] = useState(1)
  const [message, setMessage] = useState('')
  const [phase, setPhase] = useState<Phase | null>(null)
  const [error, setError] = useState<ErrorKey | null>(null)
  const [done, setDone] = useState<{ hash?: string; support?: Support } | null>(null)

  const amount = creator.price * BigInt(coffees)
  const amountNum = Number(usdc(amount))
  const isOwner = address === owner
  const ready = !!address && !!account?.exists && account.hasUsdc && account.usdc >= amountNum

  async function tip() {
    if (!wallet) return
    setError(null)
    setDone(null)
    try {
      const { support, hash } = await tipCreator(wallet, creator, amount, message.trim(), setPhase)
      setDone({ hash, support })
      setMessage('')
    } catch (e) {
      console.error(`[creator] tipping @${creator.handle} failed`, e)
      setError(errorKey(e, wallet.kind))
      setPhase(null)
      return
    }
    // The tip is already on-chain: a failed refresh must not show as a failed tip.
    try {
      await Promise.all([
        onSent(),
        refresh().catch((err: unknown) => console.error('[creator] refreshing the wallet after a tip failed', err)),
      ])
    } finally {
      setPhase(null)
    }
  }

  const label =
    phase === 'signing'
      ? t.creator.signing
      : phase === 'sending'
        ? t.creator.sending
        : phase
          ? t.creator.preparing
          : t.creator.send(coffees, usdc(amount))

  return (
    <aside className="panel tip-panel">
      <h2 className="panel-title">{t.creator.tipTitle(creator.handle)}</h2>
      <p className="muted">{t.creator.price(usdc(creator.price))}</p>

      <AmountPicker
        name="coffees"
        value={coffees}
        onChange={setCoffees}
        priceLabel={(n) => `${usdc(creator.price * BigInt(n))} USDC`}
        legend={t.creator.amountLegend}
        disabled={!!phase}
      />

      <label className="field">
        <span>{t.creator.message}</span>
        <textarea value={message} maxLength={MESSAGE_MAX} rows={3} onChange={(e) => setMessage(e.target.value)} disabled={!!phase} />
        <small className="muted">
          {t.creator.messageHelp} {message.length}/{MESSAGE_MAX}
        </small>
      </label>

      {isOwner ? (
        <p className="setup muted">{t.creator.own}</p>
      ) : !ready ? (
        <AccountSetup account={account} refresh={refresh} needUsdc={amountNum} />
      ) : (
        <button className="btn btn-primary btn-block btn-lg" onClick={tip} disabled={!!phase}>
          {label}
        </button>
      )}

      {error && <p className="error">{t.errors[error]}</p>}
      {done && (
        <p className="success">
          {done.support ? t.creator.done(done.support.coffees, creator.handle) : t.creator.doneSent(creator.handle)}{' '}
          {done.hash && (
            <a href={txUrl(done.hash)} target="_blank" rel="noreferrer">
              {t.creator.viewTx}
            </a>
          )}
        </p>
      )}
      <p className="fine">{t.creator.fine(creator.handle)}</p>
    </aside>
  )
}
