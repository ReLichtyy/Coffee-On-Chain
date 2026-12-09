import { useCallback, useEffect, useRef, useState } from 'react'
import { accountUrl, API_URL } from '../../../config'
import { isNotFound } from '../../../api/client'
import { fetchCreator } from '../../../api/creators'
import type { Tip, TipPage } from '../../../api/tips'
import type { CreatorWithProfile, Profile, RewardsSummary } from '../../../api/creators'
import type { Creator } from '../../../lib/contract'
import { money, shortAddress } from '../../../lib/format'
import { useClaimedHandle } from '../../../lib/ownHandle'
import { linkProps } from '../../../lib/router'
import { DEFAULT_LOOK, readmeEmbedSnippet } from '../../../lib/tipLook'
import { appendWallPage, firstWallPage, mergeNewestPage, withPendingTip } from '../../../lib/wall'
import { loadWallPage } from '../../../services/creators'
import { useWallet } from '../../../wallet/useWallet'
import { useI18n } from '../../../i18n'
import { PageNote } from '../../../components/PageNote'
import { Reveal } from '../../../components/Reveal'
import { WhereBar } from '../../../components/WhereBar'
import { ProfileEditor } from '../components/ProfileEditor'
import { GoalSection } from '../components/GoalSection'
import { SupporterSection } from '../components/SupporterSection'
import { CreatorAvatar } from '../components/CreatorAvatar'
import { Wall } from '../components/Wall'
import type { WallLoad, WallSync } from '../components/Wall'
import { BoxPreview } from '../components/BoxPreview'
import { TipPanel } from '../components/TipPanel'
import type { TipSent } from '../components/TipPanel'

type Load =
  | { state: 'loading' }
  | { state: 'missing' }
  | { state: 'error' }
  | { state: 'ok'; owner: string; creator: Creator; profile: Profile; rewards: RewardsSummary }

/** How often a page just claimed on /create is looked up again while the backend indexes it. */
const INDEXING_RETRY_MS = 4_000
/** Looks before giving up and offering Retry: 15 × 4 s, about a minute. */
const INDEXING_MAX_TRIES = 15

const okLoad = (found: CreatorWithProfile): Load => ({
  state: 'ok',
  owner: found.creator.owner,
  creator: found.creator,
  profile: found.profile,
  rewards: found.rewards,
})

export function CreatorPage({ handle }: { handle: string }) {
  const { t, lang } = useI18n()
  const { wallet } = useWallet()
  const claimed = useClaimedHandle()
  const [load, setLoad] = useState<Load>({ state: 'loading' })
  const [wall, setWall] = useState<WallLoad>({ state: 'loading' })
  // Bumping it reads the page again (Retry, or the next check while indexing).
  const [attempt, setAttempt] = useState(0)

  // The header and the tip box only need the creator: they show as soon as it
  // arrives, and the wall fills in on its own.
  useEffect(() => {
    let live = true
    fetchCreator(handle).then(
      (found) => {
        if (live) setLoad(found ? okLoad(found) : { state: 'missing' })
      },
      (err: unknown) => {
        console.error(`[creator] loading @${handle} failed`, err)
        if (live) setLoad({ state: 'error' })
      },
    )
    loadWallPage(handle).then(
      (page) => {
        if (live) setWall({ state: 'ok', page: firstWallPage(page) })
      },
      (err: unknown) => {
        // An unknown handle (or one still being indexed): the creator read
        // above shows the missing page, and the wall has nothing to show.
        if (isNotFound(err)) {
          if (live) setWall({ state: 'ok', page: { tips: [], cursor: null } })
          return
        }
        console.error(`[creator] loading the wall of @${handle} failed`, err)
        if (live) setWall({ state: 'error' })
      },
    )
    return () => {
      live = false
    }
  }, [handle, attempt])

  const reload = useCallback(() => {
    setLoad({ state: 'loading' })
    setWall({ state: 'loading' })
    setAttempt((n) => n + 1)
  }, [])

  // The wallet just claimed this handle on /create, but the backend has not
  // indexed it yet: look again every few seconds instead of offering to claim it.
  const indexing = load.state === 'missing' && !!wallet && claimed?.handle === handle && claimed.address === wallet.address
  const [indexTries, setIndexTries] = useState(0)
  const indexingStalled = indexing && indexTries >= INDEXING_MAX_TRIES
  useEffect(() => {
    if (!indexing) return
    if (indexTries >= INDEXING_MAX_TRIES) {
      console.warn(`[creator] @${handle} is still not indexed after ${INDEXING_MAX_TRIES} looks; offering Retry`)
      return
    }
    const id = window.setTimeout(() => {
      setIndexTries((n) => n + 1)
      setAttempt((n) => n + 1)
    }, INDEXING_RETRY_MS)
    return () => window.clearTimeout(id)
  }, [indexing, indexTries, handle])

  const retryWall = useCallback(() => {
    setWall({ state: 'loading' })
    loadWallPage(handle).then(
      (page) => setWall({ state: 'ok', page: firstWallPage(page) }),
      (err: unknown) => {
        console.error(`[creator] loading the wall of @${handle} failed again`, err)
        setWall({ state: 'error' })
      },
    )
  }, [handle])

  /** Loads the next (older) page of the wall. Rejects if it fails: the wall shows that next to its button. */
  const loadMore = useCallback(async () => {
    if (wall.state !== 'ok' || !wall.page.cursor) return
    const page = await loadWallPage(handle, wall.page.cursor)
    setWall((prev) => (prev.state === 'ok' ? { state: 'ok', page: appendWallPage(prev.page, page) } : prev))
  }, [handle, wall])

  // After a tip the page is already showing data: a failed refresh keeps it
  // (and the tip receipt in TipPanel) instead of swapping in the error page.
  // Resolves the newest wall page it read, or null if the refresh failed.
  const refreshRun = useRef(0)
  const refreshAfterTip = useCallback(async (): Promise<TipPage | null> => {
    const run = ++refreshRun.current
    try {
      const [found, page] = await Promise.all([fetchCreator(handle), loadWallPage(handle)])
      if (!found) {
        console.error(`[creator] @${handle} not found when refreshing after a tip; keeping the current page`)
        return null
      }
      // Only the latest refresh shows: an older one answering late would put
      // older totals back.
      if (run === refreshRun.current) {
        setLoad(okLoad(found))
        setWall((prev) => ({ state: 'ok', page: mergeNewestPage(prev.state === 'ok' ? prev.page : null, page) }))
      }
      return page
    } catch (err) {
      console.error(`[creator] refreshing @${handle} after a tip failed; keeping the current page`, err)
      return null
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

  // Tips that went through on this page: the wall shows each right away (the
  // last one highlighted) until the index has it, and reads the index again
  // in the background; the supporter progress reads again once that is done.
  const [tipSeq, setTipSeq] = useState(0)
  const [freshTx, setFreshTx] = useState<string | null>(null)
  // Newest first. withPendingTip hides each one once the wall has its hash.
  const [pending, setPending] = useState<Tip[]>([])
  const [sync, setSync] = useState<WallSync>('idle')
  // Only the latest tip's background refresh may set `sync`.
  const syncRun = useRef(0)
  const onTipSent = useCallback(
    (sent: TipSent) => {
      const run = ++syncRun.current
      const { tip } = sent
      setFreshTx(tip?.txHash ?? null)
      if (tip) setPending((prev) => [tip, ...prev])
      setSync('syncing')
      void (async () => {
        const indexed = await sent.untilIndexed()
        const page = await refreshAfterTip()
        setTipSeq((n) => n + 1)
        if (run !== syncRun.current) return
        // The fresh read decides: the tip can be there even when the wait for
        // the index gave up. Tips sent before it were indexed before it.
        const shown = page !== null && (tip ? page.tips.some((row) => row.txHash === tip.txHash) : indexed)
        setSync(shown ? 'idle' : 'late')
      })()
    },
    [refreshAfterTip],
  )
  // The column sticks only while it fits in the window (see .aside.is-sticky).
  const [aside, setAside] = useState<HTMLDivElement | null>(null)
  const asideFits = useFitsInView(aside)

  if (load.state === 'loading') return <PageNote busy title={t.creator.loading(handle)} />

  if (indexingStalled)
    return (
      <PageNote icon="info" title={t.creator.indexingSlowTitle} lead={t.creator.indexingSlowLead}>
        <button
          type="button"
          className="btn btn-primary btn-lg"
          onClick={() => {
            setIndexTries(0)
            reload()
          }}
        >
          {t.creator.reload}
        </button>
      </PageNote>
    )

  if (indexing) return <PageNote busy title={t.creator.indexingTitle} />

  if (load.state === 'missing')
    return (
      <PageNote icon="cup" title={t.creator.missingTitle(handle)} lead={t.creator.missingLead}>
        <a className="btn btn-primary btn-lg" {...linkProps(`/create?handle=${handle}`)}>
          {t.creator.claim(handle)}
        </a>
      </PageNote>
    )

  if (load.state !== 'ok')
    return (
      <PageNote icon="alert" title={t.creator.errorTitle} lead={t.creator.errorLead}>
        <button type="button" className="btn btn-primary btn-lg" onClick={reload}>
          {t.creator.reload}
        </button>
      </PageNote>
    )

  const { owner, creator, profile } = load
  const name = profile.displayName ?? `@${creator.handle}`
  const ownerWallet = wallet && wallet.address === owner ? wallet : null
  const priceLine = t.creator.price(money(creator.price, lang))
  const avatar = <CreatorAvatar handle={creator.handle} name={name} url={profile.avatarUrl} />
  // null while the first page loads or failed (the wall says which).
  const tips = wall.state === 'ok' ? withPendingTip(wall.page.tips, pending) : null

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
                {money(creator.total, lang)}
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
            <Wall
              wall={wall}
              tips={tips}
              freshTx={freshTx}
              sync={sync}
              onMore={loadMore}
              onRetry={retryWall}
            />
          </Reveal>
        </div>

        <div className={asideFits ? 'aside is-sticky' : 'aside'} ref={setAside}>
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
        </div>
      </div>
    </div>
  )
}

/** Room kept under the sticky column so its last card does not touch the window edge. */
const STICKY_BOTTOM_GAP_PX = 16

/**
 * Whether `el` fits in the window below its sticky `top` (from the
 * stylesheet), checked again whenever it or the window changes size. A column
 * taller than that must scroll with the page, or its lower part could never be
 * reached. False while `el` is null or has no sticky `top` (one column).
 */
function useFitsInView(el: HTMLElement | null): boolean {
  const [fits, setFits] = useState(false)
  useEffect(() => {
    if (!el) return
    const check = () => {
      const top = parseFloat(getComputedStyle(el).top)
      setFits(Number.isFinite(top) && el.offsetHeight + top + STICKY_BOTTOM_GAP_PX <= window.innerHeight)
    }
    // A ResizeObserver reports the first size on its own, right after observe().
    const observer = new ResizeObserver(check)
    observer.observe(el)
    window.addEventListener('resize', check)
    return () => {
      observer.disconnect()
      window.removeEventListener('resize', check)
    }
  }, [el])
  return fits
}
