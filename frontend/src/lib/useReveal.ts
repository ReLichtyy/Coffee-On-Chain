import { useLayoutEffect, useRef } from 'react'
import type { RefObject } from 'react'

/**
 * Scroll reveal: the element fades in and rises a little the first time it
 * enters the viewport, once. Styles live in styles.css ([data-reveal]).
 *
 * Content is never hidden by default: the element is only marked hidden
 * after it mounts, and only when IntersectionObserver exists and the person
 * has not asked for reduced motion. If anything fails, it stays visible.
 *
 * States: `hidden` -> `shown` (the reveal transition runs) -> attribute
 * removed once that transition ends, so the element and its children get
 * their own transitions (hover colors) back without the reveal's delays.
 */
export function useReveal<T extends HTMLElement>(): RefObject<T | null> {
  const ref = useRef<T>(null)
  const shown = useRef(false)

  // Layout effect: hide before the first paint, so nothing flashes in and out.
  useLayoutEffect(() => {
    const el = ref.current
    if (!el || shown.current) return
    if (typeof IntersectionObserver === 'undefined') return
    if (window.matchMedia?.('(prefers-reduced-motion: reduce)').matches) return

    // Measured before hiding: the hidden state is shifted down, which could
    // push an element at the very bottom of a short page out of the viewport
    // for good. Anything on screen at mount is revealed without waiting.
    const rect = el.getBoundingClientRect()
    const onScreen = rect.bottom > 0 && rect.top < window.innerHeight

    el.dataset.reveal = 'hidden'
    let frame = 0
    const show = () => {
      if (shown.current) return
      shown.current = true
      io.disconnect()
      el.dataset.reveal = 'shown'
      settle(el)
    }
    // Threshold 0 with no margin: any visible pixel reveals it, including
    // elements taller than the viewport.
    const io = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) show()
    })
    if (onScreen) {
      // Two frames: the hidden state paints first, so the entrance animates.
      frame = requestAnimationFrame(() => {
        frame = requestAnimationFrame(show)
      })
    } else {
      io.observe(el)
    }
    return () => {
      cancelAnimationFrame(frame)
      io.disconnect()
      // Unmounted (or re-run in StrictMode) before it was seen: show it.
      if (!shown.current) delete el.dataset.reveal
    }
  }, [])

  return ref
}

/**
 * Drops the reveal state once its transitions (opacity and transform on the
 * element or its direct children) are over. Without the Web Animations API
 * the element simply stays `shown`: visible, only with the reveal timing.
 */
function settle(el: HTMLElement) {
  if (typeof el.getAnimations !== 'function' || typeof CSSTransition === 'undefined') return
  const reveal = el.getAnimations({ subtree: true }).filter(
    (a) =>
      a instanceof CSSTransition &&
      (a.transitionProperty === 'opacity' || a.transitionProperty === 'transform') &&
      a.effect instanceof KeyframeEffect &&
      (a.effect.target === el || a.effect.target?.parentElement === el),
  )
  // A canceled transition (e.g. the element left the page) still ends the reveal.
  void Promise.allSettled(reveal.map((a) => a.finished)).then(() => {
    if (el.dataset.reveal === 'shown') delete el.dataset.reveal
  })
}
