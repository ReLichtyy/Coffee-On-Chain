import { useEffect } from 'react'
import { Footer } from './components/Footer'
import { Nav } from './components/Nav'
import { I18nProvider, useI18n } from './i18n'
import { useRoute } from './lib/router'
import { WalletProvider } from './wallet/useWallet'
import { Create } from './pages/Create'
import { CreatorPage } from './pages/CreatorPage'
import { Home } from './pages/Home'

function Shell() {
  const { t } = useI18n()
  const route = useRoute()

  useEffect(() => {
    document.title =
      route.name === 'creator' ? `@${route.handle} | CoffeeOnChain` : route.name === 'create' ? t.meta.createTitle : t.meta.homeTitle
  }, [route, t])

  return (
    <>
      <a className="skip" href="#main">
        {t.nav.skip}
      </a>
      <Nav />
      <main id="main">
        {route.name === 'home' && <Home />}
        {route.name === 'create' && <Create />}
        {/* Shown only until WalletProvider sends the page back to where the Google sign-in started. */}
        {route.name === 'authCallback' && (
          <section className="section page-top">
            <p className="wrap muted" role="status">
              {t.connect.signingIn}
            </p>
          </section>
        )}
        {route.name === 'creator' && <CreatorPage key={route.handle} handle={route.handle} />}
      </main>
      <Footer />
    </>
  )
}

export default function App() {
  return (
    <I18nProvider>
      <WalletProvider>
        <Shell />
      </WalletProvider>
    </I18nProvider>
  )
}
