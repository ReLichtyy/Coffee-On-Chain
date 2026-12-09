import { contractUrl, GITHUB_URL } from '../../config'
import { useI18n } from '../../i18n'
import { linkProps } from '../../lib/router'
import { Logo } from '../Logo'
import { NAV_LINKS } from './Nav'
import { TestnetNotice } from './TestnetNotice'

export function Footer() {
  const { t } = useI18n()
  return (
    <footer className="wrap foot">
      <div className="foot-brand">
        <a {...linkProps('/')} aria-label={t.nav.home}>
          <Logo />
        </a>
        <p>{t.footer.tagline}</p>
      </div>
      <div className="foot-nav">
        <ul className="foot-links">
          {NAV_LINKS.map((l) => (
            <li key={l.to}>
              <a {...linkProps(l.to)}>{t.nav[l.key]}</a>
            </li>
          ))}
          <li>
            <a {...linkProps('/create')}>{t.nav.createPage}</a>
          </li>
        </ul>
        <ul className="foot-links">
          <li>
            <a href={contractUrl()} target="_blank" rel="noreferrer">
              {t.footer.contract} ↗
            </a>
          </li>
          <li>
            <a href={GITHUB_URL} target="_blank" rel="noreferrer">
              {t.footer.code} ↗
            </a>
          </li>
          <li>
            <a href="https://stellar.org" target="_blank" rel="noreferrer">
              {t.footer.stellar} ↗
            </a>
          </li>
        </ul>
      </div>
      <TestnetNotice />
    </footer>
  )
}
