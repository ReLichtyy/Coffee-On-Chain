import { useState } from 'react'
import { useI18n } from '../i18n'

/** How many cups the picker offers. */
export const MAX_COFFEES = 5

/**
 * Coffee picker shared by the demo and the real tip panel: a row of cups,
 * picking the third fills three. The total sits beside it.
 */
export function AmountPicker({
  name,
  value,
  onChange,
  priceLabel,
  legend,
  disabled,
}: {
  name: string
  value: number
  onChange: (n: number) => void
  priceLabel: (n: number) => string
  legend: string
  disabled?: boolean
}) {
  const { t } = useI18n()
  // Preview while hovering, so it's clear how many cups a click will fill.
  const [hover, setHover] = useState<number | null>(null)
  const shown = hover ?? value
  return (
    <fieldset className="cups-picker" disabled={disabled} onPointerLeave={() => setHover(null)}>
      <legend className="sr-only">{legend}</legend>
      <div className="cups-row">
        {Array.from({ length: MAX_COFFEES }, (_, i) => i + 1).map((n) => (
          <label key={n} className={`cup-opt ${n <= shown ? 'is-full' : ''}`} onPointerEnter={() => !disabled && setHover(n)}>
            <input type="radio" name={name} checked={value === n} onChange={() => onChange(n)} />
            <span className="sr-only">
              {t.demo.coffees(n)}, {priceLabel(n)}
            </span>
            <PickerCup />
          </label>
        ))}
      </div>
      <div className="cups-total" aria-live="polite">
        <strong>{priceLabel(shown)}</strong>
        <span>{t.demo.coffees(shown)}</span>
      </div>
    </fieldset>
  )
}

function PickerCup() {
  return (
    <svg width="34" height="34" viewBox="0 0 34 34" aria-hidden="true">
      <path className="cup-steam" d="M12 8c-1.6-1.6 1.6-2.8 0-4.6M17.5 8c-1.6-1.6 1.6-2.8 0-4.6" fill="none" strokeWidth="1.8" strokeLinecap="round" />
      <path className="cup-handle" d="M24.5 15.5h1.8a3.6 3.6 0 0 1 0 7.2h-1.8" fill="none" strokeWidth="2.2" />
      <path className="cup-body" d="M5.5 12.5h19v7.5a8 8 0 0 1-8 8h-3a8 8 0 0 1-8-8Z" strokeWidth="2.2" strokeLinejoin="round" />
    </svg>
  )
}
