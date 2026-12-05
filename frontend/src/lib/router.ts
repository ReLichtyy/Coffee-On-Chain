import { useEffect, useState } from 'react'

/** Minimal History API router: three routes don't justify a library. */
export type Route = { name: 'home' } | { name: 'create' } | { name: 'creator'; handle: string }

export function parse(path: string): Route {
  const clean = path.replace(/\/+$/, '') || '/'
  if (clean === '/') return { name: 'home' }
  if (clean === '/create') return { name: 'create' }
  const handle = decodeURIComponent(clean.slice(1)).replace(/^@/, '').toLowerCase()
  return { name: 'creator', handle }
}

export function navigate(to: string): void {
  if (to === window.location.pathname + window.location.search + window.location.hash) return
  window.history.pushState({}, '', to)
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
