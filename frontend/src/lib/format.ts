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

const MONEY_FORMATS: Partial<Record<Lang, Intl.NumberFormat>> = {}

/**
 * Token units as an amount on screen: always two decimals, in the reader's
 * locale ("1,234.50" in English, "3,00" in Spanish). Sub-cent dust is cut,
 * not rounded, like `usdc`. The one formatter for USDC shown to people;
 * `usdc` stays for machine text (inputs, URLs, numbers).
 */
export function money(units: bigint, lang: Lang): string {
  MONEY_FORMATS[lang] ??= new Intl.NumberFormat(lang, { minimumFractionDigits: 2, maximumFractionDigits: 2 })
  const cents = units / (USDC_UNIT / 100n)
  return MONEY_FORMATS[lang].format(Number(cents) / 100)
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

/**
 * A balance as Horizon writes it ("2.9960000", up to 7 decimals) to token
 * units, exactly (no float rounding). Throws on anything else: a balance that
 * cannot be read must not show as some other amount.
 */
export function balanceUnits(text: string): bigint {
  const match = /^(\d+)(?:\.(\d{1,7}))?$/.exec(text)
  if (!match) throw new Error(`not a 7-decimal balance: "${text}"`)
  return BigInt(match[1]) * USDC_UNIT + BigInt((match[2] ?? '').padEnd(7, '0'))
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
