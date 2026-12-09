import { createElement } from 'react'
import type { ReactNode } from 'react'
import '../hovercard/HoverCard.css'

type CardTag = 'div' | 'li' | 'section' | 'article' | 'p'

/**
 * Base surface of the app (`.card` in styles.css). `hover` adds the shared
 * hover effect from components/hovercard; without it the card stays still.
 */
export function Card({
  as = 'div',
  className,
  hover,
  glow = true,
  children,
  ...rest
}: {
  as?: CardTag
  className?: string
  hover?: 'lift' | 'grow'
  glow?: boolean
  children: ReactNode
  id?: string
  role?: string
  tabIndex?: number
  'aria-labelledby'?: string
}) {
  const classes = [
    'card',
    className,
    hover && `hover-card hover-card--${hover}`,
    hover && glow && 'hover-card--glow',
  ]
    .filter(Boolean)
    .join(' ')
  return createElement(as, { className: classes, ...rest }, children)
}