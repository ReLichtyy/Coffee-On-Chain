import { createElement } from 'react'
import type { CSSProperties, ReactNode } from 'react'
import { useReveal } from '../lib/useReveal'

type RevealTag = 'div' | 'section' | 'article' | 'header' | 'ul' | 'ol' | 'li' | 'p' | 'h2' | 'h3'

/**
 * Wrapper that reveals on scroll. `stagger` reveals its direct children one
 * after another instead (card groups); `delay` adds steps of 90 ms before it
 * starts.
 */
export function Reveal({
  as = 'div',
  className,
  stagger = false,
  delay = 0,
  id,
  children,
  ...rest
}: {
  as?: RevealTag
  className?: string
  stagger?: boolean
  delay?: number
  id?: string
  children: ReactNode
  'aria-label'?: string
  'aria-labelledby'?: string
  role?: string
}) {
  const ref = useReveal<HTMLElement>()
  const style = delay ? ({ '--reveal-delay': delay } as CSSProperties) : undefined
  return createElement(
    as,
    { ref, id, className, style, 'data-reveal-stagger': stagger ? '' : undefined, ...rest },
    children,
  )
}
