import type { ReactNode } from 'react'
import { useI18n } from '../../i18n'
import { Footer } from './Footer'
import { Nav } from './Nav'

/** Page chrome: skip link, top nav, the page in <main> and the footer. */
export function AppLayout({ children }: { children: ReactNode }) {
  const { t } = useI18n()
  return (
    <>
      <a className="skip" href="#main">
        {t.nav.skip}
      </a>
      <Nav />
      <main id="main">{children}</main>
      <Footer />
    </>
  )
}