import { useEffect, useId, useRef, useState } from 'react'
import type { ReactNode } from 'react'

/**
 * A button that opens a small panel below it. Closes on outside click,
 * Escape, or when the panel calls `close`. Inside the phone menu the panel
 * flows inline instead of floating (see `.nav-sheet .drop-panel`).
 */
export function Dropdown({
  label,
  buttonClass = 'btn btn-ghost',
  ariaLabel,
  align = 'end',
  children,
}: {
  label: ReactNode
  buttonClass?: string
  ariaLabel?: string
  align?: 'start' | 'end'
  children: (close: () => void) => ReactNode
}) {
  const [open, setOpen] = useState(false)
  const root = useRef<HTMLDivElement>(null)
  const button = useRef<HTMLButtonElement>(null)
  const id = useId()

  useEffect(() => {
    if (!open) return
    const onDown = (e: PointerEvent) => {
      if (!root.current?.contains(e.target as Node)) setOpen(false)
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        setOpen(false)
        button.current?.focus()
      }
    }
    document.addEventListener('pointerdown', onDown)
    document.addEventListener('keydown', onKey)
    return () => {
      document.removeEventListener('pointerdown', onDown)
      document.removeEventListener('keydown', onKey)
    }
  }, [open])

  return (
    <div className={`drop ${open ? 'is-open' : ''}`} ref={root}>
      <button
        ref={button}
        type="button"
        className={`${buttonClass} drop-button`}
        aria-expanded={open}
        aria-controls={id}
        aria-label={ariaLabel}
        onClick={() => setOpen((o) => !o)}
      >
        {label}
        <svg className="drop-chevron" width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
          <path d="M2.5 4.5 6 8l3.5-3.5" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
      {open && (
        <div id={id} className={`drop-panel drop-${align}`}>
          {children(() => setOpen(false))}
        </div>
      )}
    </div>
  )
}
