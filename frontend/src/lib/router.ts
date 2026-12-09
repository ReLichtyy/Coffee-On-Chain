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

/**
 * Scrolls to the element with id `hash` with an ease-in-out curve, stopping
 * short of the fixed nav (html's scroll-padding-top). Jumps straight there
 * when the person prefers reduced motion.
 */
export function scrollToSection(hash: string): void {
  const el = document.getElementById(hash)
  if (!el) return
  const html = document.documentElement
  const offset = parseFloat(getComputedStyle(html).scrollPaddingTop) || 0
  const target = Math.max(0, el.getBoundingClientRect().top + window.scrollY - offset)
  const start = window.scrollY
  const distance = target - start
  if (window.matchMedia('(prefers-reduced-motion: reduce)').matches || Math.abs(distance) < 2) {
    window.scrollTo(0, target)
    return
  }
  const duration = Math.min(900, Math.max(400, Math.abs(distance) * 0.5))
  const ease = (t: number) => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2)
  // The CSS smooth behavior would fight the per-frame scrollTo calls.
  const prev = html.style.scrollBehavior
  html.style.scrollBehavior = 'auto'
  const t0 = performance.now()
  const step = (now: number) => {
    const t = Math.min(1, (now - t0) / duration)
    window.scrollTo(0, start + distance * ease(t))
    if (t < 1) requestAnimationFrame(step)
    else html.style.scrollBehavior = prev
  }
  requestAnimationFrame(step)
}

/** Props for <a>: navigates without reloading, keeps ctrl/cmd+click working. */
export function linkProps(to: string) {
  return {
    href: to,
    onClick: (e: React.MouseEvent<HTMLAnchorElement>) => {
      if (e.metaKey || e.ctrlKey || e.shiftKey || e.button !== 0) return
      const [path, hash] = to.split('#')
      e.preventDefault()
      if (path === window.location.pathname && hash) {
        // Anchor on the same page: keep the hash in the URL, animate the scroll.
        if (window.location.hash !== `#${hash}`) window.history.pushState({}, '', to)
        scrollToSection(hash)
        return
      }
      navigate(to)
      if (hash) requestAnimationFrame(() => scrollToSection(hash))
    },
  }
}
