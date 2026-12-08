import { useCallback, useEffect, useId, useState } from 'react'
import type { ReactNode } from 'react'
import { accountUrl, API_URL, USDC_FAUCET, txUrl } from '../config'
import type { Tip } from '../api/tips'
import type { CreatorWithProfile, Profile, RewardsSummary } from '../api/creators'
import { errorKey } from '../lib/contract'
import type { Creator, ErrorKey, Phase, Support } from '../lib/contract'
import { ago, dateTime, shortAddress, usdc } from '../lib/format'
import { linkProps } from '../lib/router'
import { DEFAULT_LOOK, parseInitialCoffees, readmeEmbedSnippet } from '../lib/tipLook'
import type { TipLook } from '../lib/tipLook'
import { loadCreatorPage } from '../services/creators'
import { tipCreator } from '../services/tips'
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

/** Recent tips read from the network, newest first. The one just sent is highlighted. */
function Wall({ tips, freshTx }: { tips: Tip[] | null; freshTx: string | null }) {
  const { t, lang } = useI18n()
  const headingId = useId()
  return (
    <section className="card wallc" aria-labelledby={headingId}>
      <div className="card-head">
        <h2 className="card-title" id={headingId}>
          {t.creator.wall}
        </h2>
        <span className="fine">{t.creator.wallNote}</span>
      </div>
      {tips === null && <p className="muted">{t.creator.wallLoading}</p>}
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
                {usdc(tip.amount)}
                <span className="sr-only"> USDC</span>
                <a
                  href={txUrl(tip.txHash)}
                  target="_blank"
                  rel="noreferrer"
                  aria-label={t.creator.viewTipTx(usdc(tip.amount), shortAddress(tip.from), dateTime(tip.at, lang))}
                >
                  {t.creator.txShort}
                </a>
              </p>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

/**
 * The owner's own tip box with the customisation bar and live README embed.
 * Changing color, banner or wall updates the Markdown card preview below.
 */
function BoxPreview({ creator, name, avatar, tips }: { creator: Creator; name: string; avatar: ReactNode; tips: Tip[] | null }) {
  const { t } = useI18n()
  const headingId = useId()
  const [look, setLook] = useState<TipLook>({ ...DEFAULT_LOOK, showWall: true })
  const wall: WallPeekRow[] = (tips ?? []).slice(0, 2).map((tip) => ({ message: tip.message, amount: usdc(tip.amount) }))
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
        subtitle={t.creator.price(usdc(creator.price))}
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
  onSent: (hash?: string) => Promise<void>
}) {
  const { t } = useI18n()
  const { wallet, cavos } = useWallet()
  const address = wallet?.address ?? null
  const { account, refresh } = useAccount()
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

  const amount = creator.price * BigInt(coffees)
  const amountNum = Number(usdc(amount))
  const ready = !!address && !!account?.exists && account.hasUsdc && account.usdc >= amountNum
  // Email or Google is only offered when Cavos is configured; the switch only
  // matters before connecting (after that the connected wallet pays).
  const payMethod: PayMethod = cavos ? method : 'wallet'

  async function tip() {
    if (!wallet) return
    setError(null)
    setDone(null)
    const sent = { coffees, amount: usdc(amount), message: message.trim() }
    let hash: string | undefined
    try {
      const result = await tipCreator(wallet, creator, amount, sent.message, setPhase)
      hash = result.hash
      setDone({
        support: result.support,
        pass: { ...sent, handle: creator.handle, from: wallet.address, to: owner, at: new Date(), hash, sponsored: !!wallet.sponsored },
      })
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
        onSent(hash),
        refresh().catch((err: unknown) => console.error('[creator] refreshing the wallet after a tip failed', err)),
      ])
    } finally {
      setPhase(null)
    }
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
        amountLabel={(n) => usdc(creator.price * BigInt(n))}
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
              <AccountSetup account={account} refresh={refresh} needUsdc={amountNum} extensionOnly={payMethod === 'wallet'} />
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
        {error && (
          <div className="notice is-err" role="alert">
            <Icon name="alert" />
            <span>{t.errors[error]}</span>
          </div>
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
            <TipPass pass={done.pass} />
          </>
        )}
      </div>
    </div>
  )
}
