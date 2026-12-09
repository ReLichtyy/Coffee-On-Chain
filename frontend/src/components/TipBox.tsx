import { useId, useState } from 'react'
import type { CSSProperties, ReactNode } from 'react'
import { MESSAGE_MAX } from '../config'
import { useI18n } from '../i18n'
import { accentOf, DEFAULT_LOOK } from '../lib/tipLook'
import type { TipLook } from '../lib/tipLook'
import { Icon } from './Icon'

/** How many coffees the cup row offers. */
const MAX_COFFEES = 5

/** How the supporter pays: email or Google (Cavos), or a browser wallet. */
export type PayMethod = 'social' | 'wallet'

/** A recent tip shown under the box when the wall is on. */
export interface WallPeekRow {
  message: string
  /** Already formatted, e.g. "3.00". */
  amount: string
}

export interface TipBoxProps {
  /** Display name, or the @handle when the creator has no profile yet. */
  name: string
  handle: string
  /** Shown after the handle, e.g. "Ilustradora". */
  subtitle?: string
  /** Replaces the initial in the avatar circle (e.g. the creator's photo). */
  avatar?: ReactNode
  look?: TipLook
  /** Formats the total for n coffees, without the currency (e.g. "9.00"). */
  amountLabel: (coffees: number) => string
  /**
   * Demo mode: nothing is paid. The pay button only shows `demoNote` (or the
   * default demo message). Every input keeps local state unless the parent
   * controls it.
   */
  demo?: boolean
  /** Custom note shown when clicking pay in demo mode (e.g. create/owner preview). */
  demoNote?: string

  /* Controlled state. When a value is left out the box keeps its own. */
  coffees?: number
  onCoffeesChange?: (n: number) => void
  message?: string
  onMessageChange?: (text: string) => void
  /** Hides the payment method switch when false. */
  showMethod?: boolean
  method?: PayMethod
  onMethodChange?: (m: PayMethod) => void

  /** Shown under the message field (e.g. the "it stays on-chain" warning on real pages). */
  messageHelp?: ReactNode

  /** Recent tips, shown when look.showWall is on. */
  wall?: WallPeekRow[]
  onPay?: () => void
  /** Replaces the default "Invitar n cafecitos · X USDC" text (e.g. while signing). */
  payLabel?: ReactNode
  /** Disables the inputs and the pay button (a transaction is in flight). */
  busy?: boolean
  /** Replaces the pay button (e.g. account setup, or a note for the page owner). */
  action?: ReactNode
  /** Status under the pay button: errors, success, links. */
  children?: ReactNode
}

/** Controlled when `value` is given, local state otherwise. */
function useMaybeControlled<T>(value: T | undefined, onChange: ((v: T) => void) | undefined, initial: T): [T, (v: T) => void] {
  const [local, setLocal] = useState(initial)
  const current = value ?? local
  const set = (v: T) => {
    if (value === undefined) setLocal(v)
    onChange?.(v)
  }
  return [current, set]
}

/**
 * The tip box: banner, who you are tipping, how you pay, how many coffees,
 * an optional public message and the pay button. One component for the home
 * demo, the create preview and the real creator page; the look (accent,
 * banner, optional parts) comes from `look`.
 */
export function TipBox({
  name,
  handle,
  subtitle,
  avatar,
  look = DEFAULT_LOOK,
  amountLabel,
  demo = false,
  demoNote,
  coffees: coffeesProp,
  onCoffeesChange,
  message: messageProp,
  onMessageChange,
  showMethod = true,
  method: methodProp,
  onMethodChange,
  messageHelp,
  wall,
  onPay,
  payLabel,
  busy = false,
  action,
  children,
}: TipBoxProps) {
  const { t } = useI18n()
  const [coffees, setCoffees] = useMaybeControlled(coffeesProp, onCoffeesChange, 3)
  const [message, setMessage] = useMaybeControlled(messageProp, onMessageChange, '')
  const [method, setMethod] = useMaybeControlled<PayMethod>(methodProp, onMethodChange, 'social')
  const [demoTried, setDemoTried] = useState(false)
  const helpId = useId()

  const accent = accentOf(look.accent)
  const style = { '--wa': accent.color, '--wa-ink': accent.ink } as CSSProperties
  const amount = amountLabel(coffees)
  const who = subtitle ? `@${handle} · ${subtitle}` : `@${handle}`

  function pay() {
    if (demo) {
      setDemoTried(true)
      return
    }
    onPay?.()
  }

  return (
    <section className="tipw" style={style} aria-label={t.tipbox.label(name)}>
      <div className={`banner is-${look.banner}`} aria-hidden="true" />
      <div className="tipw-body">
        <div className="tipw-id">
          {avatar ?? (
            <span className="av" aria-hidden="true">
              {(name.replace(/^@/, '')[0] ?? handle[0] ?? '?').toUpperCase()}
            </span>
          )}
          <div>
            <b className="tipw-name">{name}</b>
            <span className="tipw-sub">{who}</span>
          </div>
        </div>

        {showMethod && (
          <div className="seg" role="group" aria-label={t.tipbox.methodLabel}>
            {(['social', 'wallet'] as const).map((m) => (
              <button key={m} type="button" aria-pressed={method === m} onClick={() => setMethod(m)} disabled={busy}>
                {t.tipbox.method[m]}
              </button>
            ))}
          </div>
        )}

        <div className="cups" role="group" aria-label={t.creator.amountLegend}>
          {Array.from({ length: MAX_COFFEES }, (_, i) => i + 1).map((n) => (
            <button
              key={n}
              type="button"
              className={`cup ${n <= coffees ? 'is-on' : ''}`}
              aria-label={`${t.demo.coffees(n)}, ${amountLabel(n)} USDC`}
              aria-pressed={coffees === n}
              onClick={() => setCoffees(n)}
              disabled={busy}
            >
              <Icon name="cup" />
            </button>
          ))}
        </div>

        <div className="total" aria-live="polite">
          <span>{t.demo.coffees(coffees)}</span>
          <b>
            {amount} <span>USDC</span>
          </b>
        </div>

        {look.showMessage && (
          <input
            className="msg-in"
            value={message}
            maxLength={MESSAGE_MAX}
            onChange={(e) => setMessage(e.target.value)}
            placeholder={t.demo.messagePlaceholder}
            aria-label={t.creator.message}
            aria-describedby={messageHelp ? helpId : undefined}
            disabled={busy}
          />
        )}
        {look.showMessage && messageHelp && (
          <p className="tipw-help" id={helpId}>
            <span>{messageHelp}</span>
            <span className="mono">
              {message.length}/{MESSAGE_MAX}
            </span>
          </p>
        )}

        {action ?? (
          <button type="button" className="pay" onClick={pay} disabled={busy}>
            {payLabel ?? t.creator.send(coffees, amount)}
          </button>
        )}

        {demo && (
          <p className="tipw-note" aria-live="polite">
            {demoTried ? (demoNote ?? t.tipbox.demoTried) : ''}
          </p>
        )}
        {children}

        {look.showWall && wall && wall.length > 0 && (
          <ul className="wall-peek" aria-label={t.creator.wall}>
            {wall.map((row, i) => (
              <li key={i}>
                <span>{row.message ? `“${row.message}”` : t.ticket.noMessage}</span>
                <b>{row.amount}</b>
              </li>
            ))}
          </ul>
        )}

        <div className="tipw-foot">
          <span>
            <Icon name="shield" />
            {t.tipbox.direct}
          </span>
          <span>{t.tipbox.receipt}</span>
        </div>
        <p className="tipw-net">{t.tipbox.testnet}</p>
      </div>
    </section>
  )
}
