import { USDC_UNIT } from '../config'
import type { Lang } from '../i18n'

/** Token units (7 decimals) to "3" or "2.5". */
export function usdc(units: bigint): string {
  const whole = units / USDC_UNIT
  const frac = units % USDC_UNIT
  if (frac === 0n) return whole.toString()
  const decimals = frac.toString().padStart(7, '0').replace(/0+$/, '').slice(0, 2)
  return `${whole}.${decimals}`
}

/** "3" or "2.5" to token units. */
export function toUnits(amount: number): bigint {
  return BigInt(Math.round(amount * 100)) * (USDC_UNIT / 100n)
}

/**
 * What a person typed ("3", "2.5", "2,50") to token units, exactly (no float
 * rounding). `null` when it is not a number with at most two decimals: USDC
 * amounts in the app are whole cents.
 */
export function parseUsdc(text: string): bigint | null {
  const match = /^(\d{1,12})(?:[.,](\d{1,2}))?$/.exec(text.trim())
  if (!match) return null
  const cents = BigInt(match[1]) * 100n + BigInt((match[2] ?? '').padEnd(2, '0'))
  return cents * (USDC_UNIT / 100n)
}

export function shortAddress(address: string): string {
  return `${address.slice(0, 4)}…${address.slice(-4)}`
}

/** Relative time ("5 minutes ago"); returns null under a minute so the caller shows "just now". */
export function ago(date: Date, lang: Lang): string | null {
  const rtf = new Intl.RelativeTimeFormat(lang, { numeric: 'auto' })
  const s = Math.round((date.getTime() - Date.now()) / 1000)
  const abs = Math.abs(s)
  if (abs < 60) return null
  if (abs < 3600) return rtf.format(Math.round(s / 60), 'minute')
  if (abs < 86400) return rtf.format(Math.round(s / 3600), 'hour')
  return rtf.format(Math.round(s / 86400), 'day')
}

/** Date and time in the reader's language and time zone ("Dec 8, 2026, 11:59 PM"). */
export function dateTime(date: Date, lang: Lang): string {
  return new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(date)
}

/** Time of day ("14:30") when `date` is today, otherwise its date and time. */
export function clockTime(date: Date, lang: Lang): string {
  if (date.toDateString() !== new Date().toDateString()) return dateTime(date, lang)
  return new Intl.DateTimeFormat(lang, { timeStyle: 'short' }).format(date)
}
