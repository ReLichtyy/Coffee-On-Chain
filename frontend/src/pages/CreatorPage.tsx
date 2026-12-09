import { useCallback, useEffect, useId, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { accountUrl, API_URL, USDC_FAUCET, txUrl } from '../config'
import { isNotFound } from '../api/client'
import { fetchCreator } from '../api/creators'
import type { Tip, TipPage } from '../api/tips'
import type { CreatorWithProfile, Profile, RewardsSummary } from '../api/creators'
import { errorKey } from '../lib/contract'
import type { Creator, ErrorKey, Phase, Support } from '../lib/contract'
import { ago, dateTime, money, shortAddress, usdc } from '../lib/format'
import { useClaimedHandle } from '../lib/ownHandle'
import { linkProps } from '../lib/router'
import { DEFAULT_LOOK, parseInitialCoffees, readmeEmbedSnippet } from '../lib/tipLook'
import type { TipLook } from '../lib/tipLook'
import { appendWallPage, firstWallPage, mergeNewestPage, withPendingTip } from '../lib/wall'
import type { WallPage } from '../lib/wall'
import { loadWallPage } from '../services/creators'
import { tipCreator } from '../services/tips'
import type { SentTip } from '../services/tips'
import { useWallet } from '../wallet/useWallet'
import { useI18n } from '../i18n'
import { AccountSetup, useAccount } from '../components/AccountSetup'
import { Icon } from '../components/Icon'
import { ProfileEditor } from '../components/ProfileEditor'
import { GoalSection } from '../components/GoalSection'
import { PageNote } from '../components/PageNote'
import { ReadmeEmbed } from '../components/ReadmeEmbed'
import { Reveal } from '../components/Reveal'
import { SupporterSection } from '../components/SupporterSection'
import { TipBox } from '../components/TipBox'
import type { PayMethod, WallPeekRow } from '../components/TipBox'
import { TipPass } from '../components/TipPass'
import type { PassData } from '../components/TipPass'
import { TipStage } from '../components/TipStage'
import { WhereBar } from '../components/WhereBar'

type Load =
  | { state: 'loading' }
  | { state: 'missing' }
  | { state: 'error' }
  | { state: 'ok'; owner: string; creator: Creator; profile: Profile; rewards: RewardsSummary }

type WallLoad = { state: 'loading' } | { state: 'error' } | { state: 'ok'; page: WallPage }

/** Where the wall is after a tip: reading the index again, done, or the index was late. */
type WallSync = 'idle' | 'syncing' | 'late'

/** A tip that just went through on this page, as TipPanel reports it. */
interface TipSent {
  /** The tip as it will show on the wall; null when its transaction hash is unknown. */
  tip: Tip | null
  untilIndexed: SentTip['untilIndexed']
}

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

/** The creator's photo, or their initial when there is none or it fails to load. */
function CreatorAvatar({ handle, name, url }: { handle: string; name: string; url: string | null }) {
  const { t } = useI18n()
  // Remembers which URL failed, so a new URL (after an edit) is tried again.
  const [failedUrl, setFailedUrl] = useState<string | null>(null)

  if (url && url !== failedUrl)
    return (
      <img
        className="av av-img"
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
    <span className="av" aria-hidden="true">
      {handle[0]?.toUpperCase()}
    </span>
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

/** Placeholder rows while the first page of the wall loads. */
const WALL_SKELETON_ROWS = 3

/**
 * Recent tips read from the network, newest first, one page at a time. The
 * one just sent is highlighted.
 */
function Wall({
  wall,
  tips,
  freshTx,
  sync,
  onMore,
  onRetry,
}: {
  wall: WallLoad
  tips: Tip[] | null
  freshTx: string | null
  sync: WallSync
  onMore: () => Promise<void>
  onRetry: () => void
}) {
  const { t, lang } = useI18n()
  const headingId = useId()
  const [more, setMore] = useState<'idle' | 'loading' | 'error'>('idle')
  // A failed "Show more" belongs to the wall it failed on: once the wall is
  // read again (Retry, the refresh after a tip), its message goes.
  const [moreWall, setMoreWall] = useState(wall)
  if (moreWall !== wall) {
    setMoreWall(wall)
    if (more === 'error') setMore('idle')
  }
  const hasMore = wall.state === 'ok' && wall.page.cursor !== null

  async function showMore() {
    setMore('loading')
    try {
      await onMore()
      setMore('idle')
    } catch (err) {
      console.error('[creator] loading more of the wall failed', err)
      setMore('error')
    }
  }

  return (
    <section className="card wallc" aria-labelledby={headingId}>
      <div className="card-head">
        <h2 className="card-title" id={headingId}>
          {t.creator.wall}
        </h2>
        <span className="fine">{t.creator.wallNote}</span>
      </div>
      <div role="status">
        {sync === 'syncing' && (
          <p className="wall-sync">
            <span className="spin" aria-hidden="true" />
            {t.creator.wallSyncing}
          </p>
        )}
        {sync === 'late' && (
          <div className="notice is-info wall-late">
            <Icon name="info" />
            <span>{t.creator.wallLate}</span>
          </div>
        )}
        {wall.state === 'loading' && <span className="sr-only">{t.creator.wallLoading}</span>}
      </div>
      {wall.state === 'loading' && (
        <ul className="wall-rows wall-skel" aria-hidden="true">
          {Array.from({ length: WALL_SKELETON_ROWS }, (_, i) => (
            <li key={i} className="wall-row">
              <span className="wcup" />
              <div className="wall-main">
                <span className="skel-line" />
                <span className="skel-line is-short" />
              </div>
            </li>
          ))}
        </ul>
      )}
      {wall.state === 'error' && (
        <div className="wall-error">
          <p className="muted">{t.creator.wallError}</p>
          <button type="button" className="btn btn-ghost" onClick={onRetry}>
            {t.creator.reload}
          </button>
        </div>
      )}
      {tips?.length === 0 && (
        <div className="wall-empty">
          <Icon name="cup" />
          <p>{t.creator.wallEmpty}</p>
        </div>
      )}
      {tips && tips.length > 0 && (
        <ul className="wall-rows">
          {tips.map((tip) => (
            <li key={tip.id} className={`wall-row ${tip.txHash === freshTx ? 'is-new' : ''}`}>
              <span className="wcup">
                <Icon name="cup" />
                <b aria-hidden="true">{tip.coffees}</b>
                <span className="sr-only">{t.demo.coffees(tip.coffees)}</span>
              </span>
              <div className="wall-main">
                {tip.message ? <p className="wall-msg">{tip.message}</p> : <p className="wall-msg is-none">{t.ticket.noMessage}</p>}
                <p className="wall-meta">
                  {shortAddress(tip.from)} · {ago(tip.at, lang) ?? t.ticket.justNow}
                </p>
              </div>
              <p className="wall-amt">
                {money(tip.amount, lang)}
                <span className="sr-only"> USDC</span>
                <a
                  href={txUrl(tip.txHash)}
                  target="_blank"
                  rel="noreferrer"
                  aria-label={t.creator.viewTipTx(money(tip.amount, lang), shortAddress(tip.from), dateTime(tip.at, lang))}
                >
                  {t.creator.txShort}
                </a>
              </p>
            </li>
          ))}
        </ul>
      )}
      {hasMore && (
        <div className="wall-more">
          {more === 'error' && <p className="muted">{t.creator.wallError}</p>}
          <button type="button" className="btn btn-ghost" onClick={() => void showMore()} disabled={more === 'loading'}>
            {more === 'loading' ? t.creator.wallMoreLoading : t.creator.wallMore}
          </button>
        </div>
      )}
    </section>
  )
}

/**
 * The owner's own tip box with the customisation bar and live README embed.
 * Changing color, banner or wall updates the Markdown card preview below.
 */
function BoxPreview({ creator, name, avatar, tips }: { creator: Creator; name: string; avatar: ReactNode; tips: Tip[] | null }) {
  const { t, lang } = useI18n()
  const headingId = useId()
  const [look, setLook] = useState<TipLook>({ ...DEFAULT_LOOK, showWall: true })
  const wall: WallPeekRow[] = (tips ?? []).slice(0, 2).map((tip) => ({ message: tip.message, amount: money(tip.amount, lang) }))
  return (
    <section className="card form" aria-labelledby={headingId}>
      <div className="form-h">
        <h2 id={headingId}>{t.creator.boxTitle}</h2>
      </div>
      <p className="form-lead">{t.creator.boxLead}</p>
      <TipStage
        flat
        where={false}
        name={name}
        handle={creator.handle}
        subtitle={t.creator.price(money(creator.price, lang))}
        avatar={avatar}
        price={Number(usdc(creator.price))}
        wall={wall}
        look={look}
        onLookChange={setLook}
      />
      <ReadmeEmbed handle={creator.handle} look={look} />
    </section>
  )
}

/** The steps a tip goes through, as shown in the progress row. */
type TipStep = Phase | 'done'

function TipPanel({
  owner,
  creator,
  name,
  subtitle,
  avatar,
  onSent,
}: {
  owner: string
  creator: Creator
  name: string
  subtitle: string
  avatar: ReactNode
  onSent: (sent: TipSent) => void
}) {
  const { t, lang } = useI18n()
  const { wallet, cavos } = useWallet()
  const address = wallet?.address ?? null
  const { account, loadFailed, refresh } = useAccount()
  const [coffees, setCoffees] = useState(() => parseInitialCoffees(window.location.search))
  useEffect(() => {
    const onPop = () => setCoffees(parseInitialCoffees(window.location.search))
    window.addEventListener('popstate', onPop)
    return () => window.removeEventListener('popstate', onPop)
  }, [])
  const [message, setMessage] = useState('')
  const [method, setMethod] = useState<PayMethod>('social')
  const [phase, setPhase] = useState<Phase | null>(null)
  const [error, setError] = useState<ErrorKey | null>(null)
  const [done, setDone] = useState<{ support?: Support; pass: PassData } | null>(null)
  const passRef = useRef<HTMLDivElement>(null)

  // The receipt can land below the fold: bring it into view and move focus
  // to it, so keyboard and screen reader users land on it too.
  useEffect(() => {
    const el = passRef.current
    if (!done || !el) return
    const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches
    el.scrollIntoView({ block: 'nearest', behavior: reduceMotion ? 'auto' : 'smooth' })
    el.focus({ preventScroll: true })
  }, [done])

  const amount = creator.price * BigInt(coffees)
  const ready = !!address && !!account?.exists && account.hasUsdc && account.usdc >= amount
  // Email or Google is only offered when Cavos is configured; the switch only
  // matters before connecting (after that the connected wallet pays).
  const payMethod: PayMethod = cavos ? method : 'wallet'

  async function tip() {
    if (!wallet) return
    setError(null)
    setDone(null)
    const sent = { coffees, amount, message: message.trim() }
    let result: SentTip
    try {
      result = await tipCreator(wallet, creator, amount, sent.message, setPhase)
    } catch (e) {
      console.error(`[creator] tipping @${creator.handle} failed`, e)
      setError(errorKey(e, wallet.kind))
      setPhase(null)
      return
    }
    // Confirmed on-chain: the receipt shows now. The wall, the totals and the
    // wallet balance update in the background, and a failure there must not
    // show as a failed tip.
    const at = new Date()
    const { hash } = result
    setDone({
      support: result.support,
      pass: { ...sent, handle: creator.handle, from: wallet.address, to: owner, at, hash, sponsored: !!wallet.sponsored },
    })
    setMessage('')
    setPhase(null)
    onSent({
      tip: hash
        ? { id: `pending:${hash}`, from: wallet.address, amount, coffees: sent.coffees, message: sent.message, at, txHash: hash }
        : null,
      untilIndexed: result.untilIndexed,
    })
    refresh().catch((err: unknown) => console.error('[creator] refreshing the wallet after a tip failed', err))
  }

  const payLabel = phase ? (
    <span className="pay-busy">
      <span className="spin" aria-hidden="true" />
      {phase === 'signing' ? t.creator.signing : phase === 'sending' ? t.creator.sending : t.creator.preparing}
    </span>
  ) : error ? (
    t.creator.retry
  ) : undefined

  // A sponsored wallet (Cavos) never asks for a signature: no "Sign" step.
  const steps: TipStep[] = wallet?.sponsored ? ['preparing', 'sending', 'done'] : ['preparing', 'signing', 'sending', 'done']
  const current = phase ? steps.indexOf(phase) : -1

  return (
    <div className="tip-aside">
      <TipBox
        name={name}
        handle={creator.handle}
        subtitle={subtitle}
        avatar={avatar}
        look={DEFAULT_LOOK}
        amountLabel={(n) => money(creator.price * BigInt(n), lang)}
        coffees={coffees}
        onCoffeesChange={setCoffees}
        message={message}
        onMessageChange={setMessage}
        messageHelp={t.creator.messageHelp}
        showMethod={!wallet && !!cavos}
        method={payMethod}
        onMethodChange={setMethod}
        onPay={() => void tip()}
        payLabel={payLabel}
        busy={!!phase}
        action={
          ready ? undefined : (
            <div className="tipw-setup">
              <AccountSetup account={account} refresh={refresh} loadFailed={loadFailed} needUsdc={amount} extensionOnly={payMethod === 'wallet'} />
            </div>
          )
        }
      >
        {phase && !done && (
          <ol className="pay-steps" aria-label={t.creator.stepsLabel}>
            {steps.map((s, i) => (
              <li key={s} className={i < current ? 'is-done' : i === current ? 'is-now' : undefined} aria-current={i === current ? 'step' : undefined}>
                {t.creator.steps[s]}
              </li>
            ))}
          </ol>
        )}
        {phase === 'signing' && (
          <p className="wallet-pop">
            <Icon name="wallet" />
            <span>{t.creator.walletPopup}</span>
          </p>
        )}
        {error === 'rejected' ? (
          // Cancelling is a choice, not a failure: say so plainly.
          <div className="notice is-info" role="status">
            <Icon name="info" />
            <span>{t.creator.cancelled}</span>
          </div>
        ) : (
          error && (
            <div className="notice is-err" role="alert">
              <Icon name="alert" />
              <span>{t.errors[error]}</span>
            </div>
          )
        )}
        {error === 'balance' && (
          <div className="notice is-info">
            <Icon name="info" />
            <span>
              {t.creator.noFunds[0]}
              <a href={USDC_FAUCET} target="_blank" rel="noreferrer">
                {t.creator.noFunds[1]}
              </a>
              {t.creator.noFunds[2]}
            </span>
          </div>
        )}
        <p className="tipw-fine">{t.creator.fine(creator.handle)}</p>
      </TipBox>

      <div className="done-wrap" aria-live="polite">
        {done && (
          <>
            <div className="notice is-ok">
              <Icon name="check" />
              <span>
                {done.support ? t.creator.done(done.support.coffees, creator.handle) : t.creator.doneSent(creator.handle)}
              </span>
            </div>
            {/* Keyed by the tip, so the entrance plays once per receipt. */}
            <div key={done.pass.hash ?? done.pass.at.getTime()} ref={passRef} className="pass-in" tabIndex={-1}>
              <TipPass pass={done.pass} />
            </div>
          </>
        )}
      </div>
    </div>
  )
}
