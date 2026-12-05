import { useState } from 'react'
import { MESSAGE_MAX } from '../config'
import { useI18n } from '../i18n'
import { AmountPicker } from './AmountPicker'
import { Ticket } from './Ticket'
import type { TicketData } from './Ticket'

const PRICE = 3
const DEMO_FROM = [
  'GDQP2KPQGKIHYJGXNUIYOMHARUARCA7DJT5FO2FFOOKY3B2WSQHG4W37',
  'GCEZWKCA5VLDNRLN3RPRJMRZOX3Z6G5CHCGSNFHEYVXM3XOJMDS674JZ',
  'GBRPYHIL2CI3FNQ4BNLHZQ3HVWCBMGDXA5YDZZAFLYO5S3YQSEN2KHIJ',
]
const MINUTE = 60_000

type Step = 'idle' | 'signing' | 'sending'
type DemoTicket = Omit<TicketData, 'message'> & { message: string | number }

/**
 * Hero demo: the visitor builds a tip and watches it land on the wall as a
 * receipt. It's a local simulation, no wallet and no money; it says so.
 */
export function TipDemo() {
  const { t } = useI18n()
  const [coffees, setCoffees] = useState(1)
  const [message, setMessage] = useState('')
  const [step, setStep] = useState<Step>('idle')
  const [fresh, setFresh] = useState(false)
  // Seed messages are indexes into the current language's copy.
  const [tickets, setTickets] = useState<DemoTicket[]>(() => [
    { from: DEMO_FROM[1], coffees: 1, amount: '3', message: 0, at: new Date(Date.now() - 42 * MINUTE) },
    { from: DEMO_FROM[2], coffees: 2, amount: '6', message: 1, at: new Date(Date.now() - 300 * MINUTE) },
    { from: DEMO_FROM[0], coffees: 3, amount: '9', message: 2, at: new Date(Date.now() - 1560 * MINUTE) },
  ])

  const total = tickets.reduce((n, x) => n + x.coffees, 0)

  function send() {
    if (step !== 'idle') return
    const wait = window.matchMedia('(prefers-reduced-motion: reduce)').matches ? 150 : 650
    setStep('signing')
    setFresh(false)
    window.setTimeout(() => setStep('sending'), wait)
    window.setTimeout(() => {
      setTickets((list) => [
        { from: DEMO_FROM[0], coffees, amount: String(coffees * PRICE), message: message.trim(), at: new Date() },
        ...list.slice(0, 2),
      ])
      setFresh(true)
      setStep('idle')
      setMessage('')
    }, wait * 2)
  }

  return (
    <div className="demo" aria-label={t.demo.label}>
      <div className="demo-card">
        <div className="demo-head">
          <span className="avatar" aria-hidden="true">A</span>
          <div>
            <strong>@ana_draws</strong>
            <span className="muted">
              {t.demo.role} · {t.demo.coffees(total)}
            </span>
          </div>
          <span className="demo-badge">{t.demo.badge}</span>
        </div>

        <AmountPicker
          name="demo-coffees"
          value={coffees}
          onChange={setCoffees}
          priceLabel={(n) => `${n * PRICE} USDC`}
          legend={t.creator.amountLegend}
          disabled={step !== 'idle'}
        />

        <label className="field">
          <span className="sr-only">{t.creator.message}</span>
          <input
            value={message}
            maxLength={MESSAGE_MAX}
            onChange={(e) => setMessage(e.target.value)}
            placeholder={t.demo.messagePlaceholder}
            disabled={step !== 'idle'}
          />
        </label>

        <button className="btn btn-primary btn-block" onClick={send} disabled={step !== 'idle'}>
          {step === 'idle' && t.demo.send(coffees)}
          {step === 'signing' && t.demo.signing}
          {step === 'sending' && t.demo.sending}
        </button>
        <p className="demo-note">{t.demo.note}</p>
      </div>

      <div className="demo-wall" aria-live="polite">
        {tickets.map((x, i) => (
          <Ticket
            key={`${x.at?.getTime()}-${i}`}
            t={{ ...x, message: typeof x.message === 'number' ? t.demo.seed[x.message] : x.message }}
            demo
            fresh={fresh && i === 0}
          />
        ))}
      </div>
    </div>
  )
}
