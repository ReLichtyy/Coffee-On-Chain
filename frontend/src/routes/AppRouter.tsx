import { useEffect } from 'react'
import type { ReactNode } from 'react'
import { AppLayout } from '../components/layout/AppLayout'
import { PageNote } from '../components/PageNote'
import { HomePage } from '../features/home/pages/HomePage'
import { useI18n } from '../i18n'
import type { Messages } from '../i18n/en'
import { useRoute } from '../lib/router'
import type { Route } from '../lib/router'
import { CreatePage } from '../features/create/pages/CreatePage'
import { CreatorPage } from '../features/creator/pages/CreatorPage'

type RouteName = Route['name']
type RouteOf<N extends RouteName> = Extract<Route, { name: N }>

/** What each route renders and the browser tab title it sets. */
type RouteConfig<N extends RouteName> = {
  title: (t: Messages, route: RouteOf<N>) => string
  render: (route: RouteOf<N>, t: Messages) => ReactNode
}

// Central route table, one entry per route of lib/router.ts:
//   /                home         features/home
//   /create          create       features/create
//   /auth/callback   authCallback Cavos sign-in return (WalletProvider redirects away)
//   /:handle         creator      features/creator
// To add a page: add its path to `parse` in lib/router.ts and an entry here.
const ROUTES: { [N in RouteName]: RouteConfig<N> } = {
  home: {
    title: (t) => t.meta.homeTitle,
    render: () => <HomePage />,
  },
  create: {
    title: (t) => t.meta.createTitle,
    render: () => <CreatePage />,
  },
  authCallback: {
    title: (t) => t.meta.homeTitle,
    // Shown only until WalletProvider sends the page back to where the Google sign-in started.
    render: (_route, t) => <PageNote busy title={t.connect.signingIn} />,
  },
  creator: {
    title: (_t, route) => `@${route.handle} | CoffeeOnChain`,
    render: (route) => <CreatorPage key={route.handle} handle={route.handle} />,
  },
}

function configFor<N extends RouteName>(route: RouteOf<N>): RouteConfig<N> {
  return ROUTES[route.name as N]
}

export function AppRouter() {
  const { t } = useI18n()
  const route = useRoute()
  const config = configFor(route)

  useEffect(() => {
    document.title = config.title(t, route)
  }, [config, route, t])

  return <AppLayout>{config.render(route, t)}</AppLayout>
}