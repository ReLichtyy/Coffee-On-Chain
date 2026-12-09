import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { linkProps, useRoute } from '../../lib/router'
import { useWallet } from '../../wallet/useWallet'
import { shortAddress } from '../../lib/format'
import { accountUrl } from '../../config'
import { fetchCreatorByOwner } from '../../api/creators'
import { forgetClaimedHandleUnless, resolveOwnHandle, useClaimedHandle } from '../../lib/ownHandle'
import type { OwnedHandle } from '../../lib/ownHandle'
import { ConnectButton } from '../ConnectDialog'
import { Dropdown } from '../Dropdown'
import { Flag } from '../Flag'
import { LANGS, useI18n } from '../../i18n'
import type { Messages } from '../../i18n/en'
import { Logo } from '../Logo'

/**
 * The single list of nav links. Desktop bar, phone menu and footer all read
 * this list: never two hand-written lists.
 */
export const NAV_LINKS: { key: keyof Messages['nav']; to: string }[] = [
  { key: 'howItWorks', to: '/#how-it-works' },
  { key: 'privacy', to: '/#privacy' },
  { key: 'whatsNext', to: '/#whats-next' },
]

/**
 * Switches to "Menu" whenever the full bar doesn't fit: it measures the
 * natural width of an invisible copy of the row instead of guessing a
 * breakpoint. Re-measures on resize, font load and language change.
 */
function useNavCollapse(deps: unknown[]) {
  const barRef = useRef<HTMLDivElement>(null)
  const measureRef = useRef<HTMLDivElement>(null)
  const [collapsed, setCollapsed] = useState(false)

  useLayoutEffect(() => {
    const bar = barRef.current
    const measure = measureRef.current
    if (!bar || !measure) return
    const check = () => setCollapsed(measure.scrollWidth + 8 > bar.clientWidth)
    check()
    const ro = new ResizeObserver(check)
    ro.observe(bar)
    document.fonts?.ready.then(check)
    return () => ro.disconnect()
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, deps)

  return { barRef, measureRef, collapsed }
}

/**
 * The handle of the page the connected wallet owns, or null (no wallet, no
 * page, or the lookup failed: then the nav offers "Create my page", which
 * tells an owner they already have one). Looked up again on each route change
 * so a page created a moment ago shows up; until the lookup sees it, the
 * handle this wallet just claimed on /create is used (lib/ownHandle).
 */
function useOwnHandle(address: string | null, routeKey: string): string | null {
  const [own, setOwn] = useState<OwnedHandle | null>(null)
  const claimed = useClaimedHandle()
  useEffect(() => forgetClaimedHandleUnless(address), [address])
  useEffect(() => {
    if (!address) return
    let live = true
    fetchCreatorByOwner(address).then(
      (creator) => live && setOwn(creator ? { address, handle: creator.handle } : null),
      (err: unknown) => console.error(`[nav] looking up the page of ${address} failed; keeping the last known page`, err),
    )
    return () => {
      live = false
    }
  }, [address, routeKey])
  return resolveOwnHandle(address, own, claimed)
}

type CopyState = 'idle' | 'copied' | 'failed'

function WalletButton() {
  const { t } = useI18n()
  const { address, connecting, connectExtension, disconnect, cavos } = useWallet()
  const [copy, setCopy] = useState<CopyState>('idle')

  useEffect(() => {
    if (copy === 'idle') return
    const id = window.setTimeout(() => setCopy('idle'), 1600)
    return () => window.clearTimeout(id)
  }, [copy])

  /** Says "Copied" only once the clipboard took it, and says so when it did not. */
  function copyAddress(value: string) {
    if (!navigator.clipboard) {
      console.error('[nav] the clipboard API is not available; cannot copy the address')
      setCopy('failed')
      return
    }
    navigator.clipboard.writeText(value).then(
      () => setCopy('copied'),
      (err: unknown) => {
        console.error('[nav] copying the address failed', err)
        setCopy('failed')
      },
    )
  }

  if (!address && cavos) return <ConnectButton className="btn nav-pill" />

  if (!address)
    return (
      <button className="btn nav-pill" onClick={connectExtension} disabled={connecting}>
        {connecting ? t.nav.connecting : t.nav.connect}
      </button>
    )

  return (
    <Dropdown
      buttonClass="btn nav-pill nav-wallet"
      ariaLabel={t.nav.walletMenu}
      label={
        <>
          <span className="dot" aria-hidden="true" />
          {shortAddress(address)}
        </>
      }
    >
      {(close) => (
        <div className="wallet-panel">
          <p className="wallet-label">{t.nav.connectedAs}</p>
          <p className="wallet-addr">{address}</p>
          <div className="drop-items">
            <button
              type="button"
              className="drop-item"
              onClick={() => copyAddress(address)}
              aria-live="polite"
            >
              {copy === 'copied' ? t.nav.copied : copy === 'failed' ? t.nav.copyFailed : t.nav.copyAddress}
            </button>
            <a className="drop-item" href={accountUrl(address)} target="_blank" rel="noreferrer" onClick={close}>
              {t.nav.viewExplorer}
            </a>
            <button
              type="button"
              className="drop-item is-danger"
              onClick={() => {
                close()
                disconnect()
              }}
            >
              {t.nav.disconnect}
            </button>
          </div>
        </div>
      )}
    </Dropdown>
  )
}

function LangSelect() {
  const { lang, setLang, t } = useI18n()
  const current = LANGS.find((l) => l.code === lang) ?? LANGS[0]
  return (
    <Dropdown
      buttonClass="btn nav-pill lang-button"
      ariaLabel={`${t.nav.language}: ${current.name}`}
      label={
        <>
          <Flag lang={current.code} />
          <span>{current.label}</span>
        </>
      }
    >
      {(close) => (
        <ul className="drop-items" role="listbox" aria-label={t.nav.language}>
          {LANGS.map((l) => (
            <li key={l.code} role="option" aria-selected={l.code === lang}>
              <button
                type="button"
                lang={l.code}
                className={`drop-item lang-item ${l.code === lang ? 'is-on' : ''}`}
                onClick={() => {
                  setLang(l.code)
                  close()
                }}
              >
                <Flag lang={l.code} />
                {l.name}
              </button>
            </li>
          ))}
        </ul>
      )}
    </Dropdown>
  )
}

/** What the main button of the bar leads to, from the route and the connected wallet. */
interface NavCta {
  /** Section links of the home page; other pages leave them out. */
  links: boolean
  /** The owner's own page, a ghost "Create my page" on other pages, or nothing on the create page itself. */
  page: { to: string; label: 'myPage' | 'createPage'; primary: boolean } | null
}

function Items({ cta, onPick }: { cta: NavCta; onPick?: () => void }) {
  const { t } = useI18n()
  return (
    <>
      {cta.links && (
        <ul className="nav-links">
          {NAV_LINKS.map((l) => (
            <li key={l.to}>
              <a {...linkProps(l.to)} onClickCapture={onPick}>
                {t.nav[l.key]}
              </a>
            </li>
          ))}
        </ul>
      )}
      <div className="nav-actions">
        <LangSelect />
        <WalletButton />
        {cta.page && (
          <a className={`btn ${cta.page.primary ? 'btn-primary' : 'btn-ghost'}`} {...linkProps(cta.page.to)} onClickCapture={onPick}>
            {t.nav[cta.page.label]}
          </a>
        )}
      </div>
    </>
  )
}

export function Nav() {
  const { t, lang } = useI18n()
  const { address } = useWallet()
  const route = useRoute()
  const routeKey = route.name === 'creator' ? `creator:${route.handle}` : route.name
  const ownHandle = useOwnHandle(address, routeKey)
  const onOwnPage = route.name === 'creator' && route.handle === ownHandle
  const cta: NavCta = {
    links: route.name === 'home',
    page: ownHandle
      ? onOwnPage
        ? null
        : { to: `/${ownHandle}`, label: 'myPage', primary: true }
      : route.name === 'create'
        ? null
        : { to: '/create', label: 'createPage', primary: route.name === 'home' },
  }
  const { barRef, measureRef, collapsed } = useNavCollapse([lang, address, routeKey, ownHandle])
  const [open, setOpen] = useState(false)
  const [scrolled, setScrolled] = useState(false)

  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 8)
    onScroll()
    window.addEventListener('scroll', onScroll, { passive: true })
    return () => window.removeEventListener('scroll', onScroll)
  }, [])

  const sheetOpen = collapsed && open

  return (
    <header className={`nav ${scrolled || sheetOpen ? 'is-solid' : ''}`}>
      <div className="wrap nav-bar" ref={barRef}>
        <div className="nav-brand">
          <a className="nav-logo" {...linkProps('/')} aria-label={t.nav.home}>
            <Logo />
          </a>
          <span className="chip nav-net">{t.nav.testnet}</span>
        </div>

        {/* Invisible copy used to measure the bar's natural width */}
        <div className="nav-measure" ref={measureRef} aria-hidden="true">
          <span className="nav-brand">
            <Logo />
            <span className="chip nav-net">{t.nav.testnet}</span>
          </span>
          <Items cta={cta} />
        </div>

        {collapsed ? (
          <button className="btn btn-ghost nav-toggle" aria-expanded={sheetOpen} aria-controls="nav-sheet" onClick={() => setOpen((o) => !o)}>
            {sheetOpen ? t.nav.close : t.nav.menu}
          </button>
        ) : (
          <nav className="nav-row" aria-label={t.nav.main}>
            <Items cta={cta} />
          </nav>
        )}
      </div>

      {sheetOpen && (
        <nav id="nav-sheet" className="nav-sheet" aria-label={t.nav.main}>
          <div className="wrap">
            <Items cta={cta} onPick={() => setOpen(false)} />
          </div>
        </nav>
      )}
    </header>
  )
}
