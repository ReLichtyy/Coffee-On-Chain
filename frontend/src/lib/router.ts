import { useEffect, useState } from 'react'

/** Minimal History API router: three routes don't justify a library. */
export type Route = { name: 'home' } | { name: 'create' } | { name: 'authCallback' } | { name: 'creator'; handle: string }

/**
 * Where Google sends the person back after a Cavos sign-in. The Cavos
 * dashboard must list `<origin>/auth/callback` exactly. Two segments, so it
 * can never be a handle (`/:handle` is one segment of [a-z0-9_]).
 */
export const AUTH_CALLBACK_PATH = '/auth/callback'

export function parse(path: string): Route {
  const clean = path.replace(/\/+$/, '') || '/'
  if (clean === '/') return { name: 'home' }
  if (clean === '/create') return { name: 'create' }
  if (clean === AUTH_CALLBACK_PATH) return { name: 'authCallback' }
  const handle = decodeURIComponent(clean.slice(1)).replace(/^@/, '').toLowerCase()
  return { name: 'creator', handle }
}

/** `replace` swaps the current history entry instead of adding one (for redirects). */
export function navigate(to: string, { replace = false }: { replace?: boolean } = {}): void {
  if (to === window.location.pathname + window.location.search + window.location.hash) return
  if (replace) window.history.replaceState({}, '', to)
  else window.history.pushState({}, '', to)
  window.dispatchEvent(new PopStateEvent('popstate'))
  if (!to.includes('#')) window.scrollTo(0, 0)
}

export function useRoute(): Route {
  const [route, setRoute] = useState(() => parse(window.location.pathname))
  useEffect(() => {
    const onPop = () => setRoute(parse(window.location.pathname))
    window.addEventListener('popstate', onPop)
    return () => window.removeEventListener('popstate', onPop)
  }, [])
  return route
}

/** Props for <a>: navigates without reloading, keeps ctrl/cmd+click working. */
export function linkProps(to: string) {
  return {
    href: to,
    onClick: (e: React.MouseEvent<HTMLAnchorElement>) => {
      if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return
      const [path, hash] = to.split('#')
      if (path === window.location.pathname && hash) return // anchor on the same page
      e.preventDefault()
      navigate(to)
      if (hash) requestAnimationFrame(() => document.getElementById(hash)?.scrollIntoView())
    },
  }
}
