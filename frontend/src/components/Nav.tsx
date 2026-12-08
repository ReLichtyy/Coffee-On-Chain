import { useEffect, useLayoutEffect, useRef, useState } from 'react'
import { linkProps } from '../lib/router'
import { useWallet } from '../wallet/useWallet'
import { shortAddress } from '../lib/format'
import { accountUrl } from '../config'
import { ConnectOptions } from './ConnectOptions'
import { Dropdown } from './Dropdown'
import { Flag } from './Flag'
import { LANGS, useI18n } from '../i18n'
import type { Messages } from '../i18n/en'
import { Logo } from './Logo'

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

function WalletButton() {
  const { t } = useI18n()
  const { address, connecting, connectExtension, disconnect, cavos } = useWallet()
  const [copied, setCopied] = useState(false)

  if (!address && cavos)
    return (
      <Dropdown buttonClass="btn btn-ghost" label={connecting ? t.nav.connecting : t.nav.connect}>
        {() => (
          <div className="wallet-panel connect-panel">
            <ConnectOptions />
          </div>
        )}
      </Dropdown>
    )

  if (!address)
    return (
      <button className="btn btn-ghost" onClick={connectExtension} disabled={connecting}>
        {connecting ? t.nav.connecting : t.nav.connect}
      </button>
    )

  return (
    <Dropdown
      buttonClass="btn btn-ghost nav-wallet"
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
              onClick={() => {
                navigator.clipboard?.writeText(address)
                setCopied(true)
                setTimeout(() => setCopied(false), 1600)
              }}
            >
              {copied ? t.nav.copied : t.nav.copyAddress}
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
      buttonClass="btn btn-ghost lang-button"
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

function Items({ onPick }: { onPick?: () => void }) {
  const { t } = useI18n()
  return (
    <>
      <ul className="nav-links">
        {NAV_LINKS.map((l) => (
          <li key={l.to}>
            <a {...linkProps(l.to)} onClickCapture={onPick}>
              {t.nav[l.key]}
            </a>
          </li>
        ))}
      </ul>
      <div className="nav-actions">
        <LangSelect />
        <WalletButton />
        <a className="btn btn-primary" {...linkProps('/create')} onClickCapture={onPick}>
          {t.nav.createPage}
        </a>
      </div>
    </>
  )
}

export function Nav() {
  const { t, lang } = useI18n()
  const { address } = useWallet()
  const { barRef, measureRef, collapsed } = useNavCollapse([lang, address])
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
        <a className="nav-logo" {...linkProps('/')} aria-label={t.nav.home}>
          <Logo />
        </a>

        {/* Invisible copy used to measure the bar's natural width */}
        <div className="nav-measure" ref={measureRef} aria-hidden="true">
          <Logo />
          <Items />
        </div>

        {collapsed ? (
          <button className="btn btn-ghost nav-toggle" aria-expanded={sheetOpen} aria-controls="nav-sheet" onClick={() => setOpen((o) => !o)}>
            {sheetOpen ? t.nav.close : t.nav.menu}
          </button>
        ) : (
          <nav className="nav-row" aria-label="Main">
            <Items />
          </nav>
        )}
      </div>

      {sheetOpen && (
        <nav id="nav-sheet" className="nav-sheet" aria-label="Main">
          <div className="wrap">
            <Items onPick={() => setOpen(false)} />
          </div>
        </nav>
      )}
    </header>
  )
}
