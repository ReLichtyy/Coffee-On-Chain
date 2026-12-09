import { useCallback, useEffect, useState } from 'react'
import { accountUrl, API_URL } from '../../../config'
import type { Tip } from '../../../api/tips'
import type { CreatorWithProfile, Profile, RewardsSummary } from '../../../api/creators'
import type { Creator } from '../../../lib/contract'
import { shortAddress, usdc } from '../../../lib/format'
import { linkProps } from '../../../lib/router'
import { DEFAULT_LOOK, readmeEmbedSnippet } from '../../../lib/tipLook'
import { loadCreatorPage } from '../../../services/creators'
import { useWallet } from '../../../wallet/useWallet'
import { useI18n } from '../../../i18n'
import { PageNote } from '../../../components/PageNote'
import { Reveal } from '../../../components/Reveal'
import { WhereBar } from '../../../components/WhereBar'
import { ProfileEditor } from '../components/ProfileEditor'
import { GoalSection } from '../components/GoalSection'
import { ReadmeEmbed } from '../components/ReadmeEmbed'
import { SupporterSection } from '../components/SupporterSection'
import { CreatorAvatar } from '../components/CreatorAvatar'
import { Wall } from '../components/Wall'
import { BoxPreview } from '../components/BoxPreview'
import { TipPanel } from '../components/TipPanel'

type Load =
  | { state: 'loading' }
  | { state: 'missing' }
  | { state: 'error' }
  | { state: 'ok'; owner: string; creator: Creator; profile: Profile; rewards: RewardsSummary }

export function CreatorPage({ handle }: { handle: string }) {
  const { t, lang } = useI18n()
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

  // Tips that went through on this page: the supporter progress reads again on
  // each, and the wall highlights the last one.
  const [tipSeq, setTipSeq] = useState(0)
  const [freshTx, setFreshTx] = useState<string | null>(null)
  const onTipSent = useCallback(
    async (hash?: string) => {
      setTipSeq((n) => n + 1)
      setFreshTx(hash ?? null)
      await refreshAfterTip()
    },
    [refreshAfterTip],
  )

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

  if (load.state === 'loading') return <PageNote busy title={t.creator.loading(handle)} />

  if (load.state === 'missing')
    return (
      <PageNote icon="cup" title={t.creator.missingTitle(handle)} lead={t.creator.missingLead}>
        <a className="btn btn-primary btn-lg" {...linkProps(`/create?handle=${handle}`)}>
          {t.creator.claim(handle)}
        </a>
      </PageNote>
    )

  if (load.state !== 'ok') return <PageNote icon="alert" title={t.creator.errorTitle} lead={t.creator.errorLead} />

  const { owner, creator, profile } = load
  const name = profile.displayName ?? `@${creator.handle}`
  const ownerWallet = wallet && wallet.address === owner ? wallet : null
  const priceLine = t.creator.price(usdc(creator.price))
  const avatar = <CreatorAvatar handle={creator.handle} name={name} url={profile.avatarUrl} />

  return (
    <div className="cpage">
      <div className={`banner cbanner is-${DEFAULT_LOOK.banner}`} aria-hidden="true" />
      <div className="wrap">
        <Reveal as="header" className="chead">
          <CreatorAvatar handle={creator.handle} name={name} url={profile.avatarUrl} />
          <div className="chead-who">
            {/* The @handle is what identifies the page (the name is free text), so it
                stays in the heading, right under the name. <bdi> keeps a
                right-to-left name from reordering it. */}
            <h1>
              {profile.displayName ? (
                <>
                  <bdi>{profile.displayName}</bdi>
                  <span className="chead-handle">@{creator.handle}</span>
                </>
              ) : (
                `@${creator.handle}`
              )}
            </h1>
            <p className="chead-meta">
              <a className="link" href={accountUrl(owner)} target="_blank" rel="noreferrer">
                {t.creator.explorer(shortAddress(owner))} ↗
              </a>
            </p>
          </div>
          <dl className="ctotals">
            <div className="kv">
              <dt>{t.creator.stats.coffees}</dt>
              <dd>{creator.coffees}</dd>
            </div>
            <div className="kv">
              <dt>{t.creator.stats.tips}</dt>
              <dd>{creator.tips}</dd>
            </div>
            <div className="kv is-big">
              <dt>{t.creator.stats.received}</dt>
              <dd>
                {usdc(creator.total)}
                <small>USDC</small>
              </dd>
            </div>
          </dl>
        </Reveal>
        {profile.bio && <p className="cbio">{profile.bio}</p>}
        {ownerWallet && (
          <Reveal className="own-bar">
            <p>{t.creator.own}</p>
            <WhereBar
              handle={creator.handle}
              embed={readmeEmbedSnippet(window.location.origin, API_URL, creator.handle, { ...DEFAULT_LOOK, showWall: true }, lang)}
            />
          </Reveal>
        )}
      </div>

      <div className="wrap cgrid">
        <div className="ccol">
          <Reveal>
            <GoalSection handle={creator.handle} owner={owner} />
          </Reveal>
          <Reveal>
            <Wall tips={tips} freshTx={freshTx} />
          </Reveal>
        </div>

        <div className="aside">
          {ownerWallet ? (
            <>
              <Reveal>
                <BoxPreview creator={creator} name={name} avatar={avatar} tips={tips} />
              </Reveal>
              <Reveal>
                <ProfileEditor wallet={ownerWallet} handle={creator.handle} profile={profile} onSaved={onProfileSaved} />
              </Reveal>
            </>
          ) : (
            <Reveal>
              <TipPanel owner={owner} creator={creator} name={name} subtitle={priceLine} avatar={avatar} onSent={onTipSent} />
            </Reveal>
          )}
          <Reveal>
            <SupporterSection
              handle={creator.handle}
              owner={owner}
              rewards={load.rewards}
              refreshKey={tipSeq}
              onRewardsSaved={onRewardsSaved}
            />
          </Reveal>
          {!ownerWallet && (
            <Reveal>
              <ReadmeEmbed handle={creator.handle} collapsible />
            </Reveal>
          )}
        </div>
      </div>
    </div>
  )
}
