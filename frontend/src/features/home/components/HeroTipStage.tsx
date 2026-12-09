import { useCallback, useEffect, useState } from 'react'
import { API_URL, HERO_HANDLE } from '../../../config'
import { isNotFound } from '../../../api/client'
import { fetchCreator } from '../../../api/creators'
import type { CreatorWithProfile } from '../../../api/creators'
import type { Tip } from '../../../api/tips'
import { useI18n } from '../../../i18n'
import { money, toUnits } from '../../../lib/format'
import { linkProps } from '../../../lib/router'
import { DEFAULT_LOOK, readmeEmbedSnippet } from '../../../lib/tipLook'
import type { TipLook } from '../../../lib/tipLook'
import { withPendingTip } from '../../../lib/wall'
import { loadWallPage } from '../../../services/creators'
import { useWallet } from '../../../wallet/useWallet'
import { Icon } from '../../../components/Icon'
import { TipBox } from '../../../components/TipBox'
import type { WallPeekRow } from '../../../components/TipBox'
import { TipToolbar } from '../../../components/TipToolbar'
import { WhereBar } from '../../../components/WhereBar'
import { CreatorAvatar } from '../../creator/components/CreatorAvatar'
import { TipPanel } from '../../creator/components/TipPanel'
import type { TipSent } from '../../creator/components/TipPanel'
import { DEMO } from '../demo'

type HeroLoad =
  | { state: 'loading' }
  | { state: 'ok'; found: CreatorWithProfile }
  | { state: 'missing' }
  | { state: 'error' }
  | { state: 'unavailable' }

/**
 * Interactive hero tip stage on the home page. Targets the configured testnet
 * creator (`HERO_HANDLE`, e.g. `@cafecito_demo`) so visitors can complete the
 * full Stellar testnet payment steps (wallet connect, Friendbot/Cavos setup,
 * USDC trustline, Circle faucet, and on-chain tip) right from the landing page,
 * while still customizing the box look with the toolbar.
 */
export function HeroTipStage() {
  const { t, lang } = useI18n()
  const { wallet, cavos } = useWallet()
  const [look, setLook] = useState<TipLook>(DEFAULT_LOOK)
  const [load, setLoad] = useState<HeroLoad>(() => (HERO_HANDLE ? { state: 'loading' } : { state: 'unavailable' }))
  const [wallTips, setWallTips] = useState<Tip[]>([])
  const [pendingTips, setPendingTips] = useState<Tip[]>([])
  const [attempt, setAttempt] = useState(0)
  const [wantSetup, setWantSetup] = useState(false)
  const [pendingCoffees, setPendingCoffees] = useState(3)

  useEffect(() => {
    if (!HERO_HANDLE) return
    let live = true
    fetchCreator(HERO_HANDLE).then(
      (found) => {
        if (!live) return
        setLoad(found ? { state: 'ok', found } : { state: 'missing' })
      },
      (err: unknown) => {
        console.error(`[home] loading testnet demo creator @${HERO_HANDLE} failed`, err)
        if (live) setLoad({ state: 'error' })
      },
    )
    loadWallPage(HERO_HANDLE).then(
      (page) => {
        if (live) setWallTips(page.tips)
      },
      (err: unknown) => {
        if (isNotFound(err)) return
        console.error(`[home] loading recent tips for @${HERO_HANDLE} failed`, err)
      },
    )
    return () => {
      live = false
    }
  }, [attempt])

  const onTipSent = useCallback((sent: TipSent) => {
    if (sent.tip) {
      const tip = sent.tip
      setPendingTips((prev) => [tip, ...prev])
    }
    void (async () => {
      await sent.untilIndexed()
      if (!HERO_HANDLE) return
      try {
        const page = await loadWallPage(HERO_HANDLE)
        setWallTips(page.tips)
      } catch (err: unknown) {
        console.error(`[home] refreshing @${HERO_HANDLE} wall after a tip failed`, err)
      }
    })()
  }, [])

  const retryLoad = () => {
    if (!HERO_HANDLE) return
    setWantSetup(true)
    setLoad({ state: 'loading' })
    setAttempt((n) => n + 1)
  }

  const isFallbackDemo = load.state === 'missing' || load.state === 'unavailable'
  const displayHandle =
    load.state === 'ok' ? load.found.creator.handle : isFallbackDemo ? DEMO.handle : (HERO_HANDLE ?? DEMO.handle)
  const embed = readmeEmbedSnippet(window.location.origin, API_URL, displayHandle, look, lang)

  if (load.state === 'ok') {
    const { creator, profile } = load.found
    const name = profile.displayName ?? `@${creator.handle}`
    const subtitle = t.creator.price(money(creator.price, lang))
    const avatar = <CreatorAvatar handle={creator.handle} name={name} url={profile.avatarUrl} />
    const wall: WallPeekRow[] = withPendingTip(wallTips, pendingTips)
      .slice(0, 2)
      .map((tip) => ({ message: tip.message, amount: money(tip.amount, lang) }))

    return (
      <div className="tip-stage">
        <WhereBar handle={creator.handle} embed={embed} />
        <TipPanel
          owner={creator.owner}
          creator={creator}
          name={name}
          subtitle={subtitle}
          avatar={avatar}
          look={look}
          wall={wall}
          initialCoffees={pendingCoffees}
          deferSetup
          startSetup={wantSetup}
          onSent={onTipSent}
          afterReceipt={
            <a className="btn btn-ghost" {...linkProps(`/${creator.handle}`)}>
              {t.hero.openDemoPage(creator.handle)}
            </a>
          }
        />
        <TipToolbar look={look} onChange={setLook} />
      </div>
    )
  }

  const fallbackPrice = toUnits(DEMO.price)
  const fallbackWall: WallPeekRow[] = [
    { message: t.demo.peek[0], amount: money(fallbackPrice, lang) },
    { message: t.demo.peek[1], amount: money(fallbackPrice * 5n, lang) },
  ]
  const fallbackName = isFallbackDemo ? DEMO.name : `@${displayHandle}`
  const fallbackSubtitle = isFallbackDemo ? t.demo.role : t.creator.price(money(fallbackPrice, lang))

  return (
    <div className="tip-stage">
      <WhereBar handle={displayHandle} embed={embed} />
      <TipBox
        demo={isFallbackDemo}
        name={fallbackName}
        handle={displayHandle}
        subtitle={fallbackSubtitle}
        look={look}
        wall={fallbackWall}
        coffees={pendingCoffees}
        onCoffeesChange={setPendingCoffees}
        showMethod={!wallet && !!cavos}
        amountLabel={(n) => money(fallbackPrice * BigInt(n), lang)}
        busy={load.state === 'loading' && wantSetup}
        payLabel={
          load.state === 'loading' && wantSetup ? (
            <span className="pay-busy">
              <span className="spin" aria-hidden="true" />
              {t.creator.preparing}
            </span>
          ) : load.state === 'error' && wantSetup ? (
            t.creator.retry
          ) : undefined
        }
        onPay={
          load.state === 'loading'
            ? () => setWantSetup(true)
            : load.state === 'error'
              ? retryLoad
              : undefined
        }
      >
        {load.state === 'error' && wantSetup && (
          <div className="notice is-err" role="alert">
            <Icon name="alert" />
            <span>{t.errors.unreachable}</span>
          </div>
        )}
      </TipBox>
      <TipToolbar look={look} onChange={setLook} />
    </div>
  )
}
