import { useState } from 'react'
import { contractUrl } from '../config'
import { useI18n } from '../i18n'
import { linkProps, navigate } from '../lib/router'
import { TipDemo } from '../components/TipDemo'
import { Cup, Ticket } from '../components/Ticket'
import { ClosingDoodles, HeroDoodles } from '../components/Art'

export function Home() {
  const { t } = useI18n()
  return (
    <>
      <section className="hero">
        <HeroDoodles />
        <div className="wrap hero-grid">
          <div className="hero-copy">
            <h1>
              {t.hero.titleA}
              <br />
              <em>{t.hero.titleB}</em>
            </h1>
            <p className="lead">{t.hero.lead}</p>
            <div className="hero-ctas">
              <a className="btn btn-primary btn-lg" {...linkProps('/create')}>
                {t.hero.ctaPrimary}
              </a>
              <a className="btn btn-ghost btn-lg" href="#how-it-works">
                {t.hero.ctaSecondary}
              </a>
            </div>
            <ul className="hero-facts">
              {t.hero.facts.map((f) => (
                <li key={f}>{f}</li>
              ))}
            </ul>
          </div>
          <div className="tray">
            <TipDemo />
          </div>
        </div>
      </section>

      <section className="section" id="how-it-works">
        <div className="wrap">
          <h2 className="title">{t.steps.title}</h2>
          <ol className="steps">
            <li className="step">
              <span className="step-n">1</span>
              <h3>{t.steps.items[0].title}</h3>
              <p>{t.steps.items[0].body}</p>
              <div className="step-ui">
                <div className="mini-input">
                  <span className="muted">coffeeonchain/</span>
                  <span>ana_draws</span>
                </div>
                <div className="mini-row">
                  <span className="muted">{t.steps.price}</span>
                  <strong>3 USDC</strong>
                </div>
              </div>
            </li>
            <li className="step">
              <span className="step-n">2</span>
              <h3>{t.steps.items[1].title}</h3>
              <p>{t.steps.items[1].body}</p>
              <div className="step-ui">
                <div className="mini-link">coffeeonchain.app/ana_draws</div>
                <div className="mini-cups" aria-hidden="true">
                  {[1, 2, 3, 4, 5].map((n) => (
                    <span key={n} className={n > 3 ? 'is-empty' : ''}>
                      <Cup size={22} />
                    </span>
                  ))}
                </div>
              </div>
            </li>
            <li className="step">
              <span className="step-n">3</span>
              <h3>{t.steps.items[2].title}</h3>
              <p>{t.steps.items[2].body}</p>
              <div className="step-ui step-ticket">
                <Ticket
                  demo
                  t={{ from: 'GCEZWKCA5VLDNRLN3RPRJMRZOX3Z6G5CHCGSNFHEYVXM3XOJMDS674JZ', coffees: 3, amount: '9', message: t.steps.sampleMessage }}
                />
              </div>
            </li>
          </ol>
        </div>
      </section>

      <section className="section section-alt torn-top">
        <div className="wrap">
          <h2 className="title">{t.compare.title}</h2>
          <div className="compare" role="table">
            <div className="compare-row compare-head" role="row">
              <span role="columnheader" />
              <span role="columnheader">{t.compare.colOld}</span>
              <span role="columnheader">{t.compare.colNew}</span>
            </div>
            {t.compare.rows.map(([k, a, b]) => (
              <div className="compare-row" role="row" key={k}>
                <span role="rowheader">{k}</span>
                <span role="cell" className="muted" data-label={t.compare.colOld}>
                  {a}
                </span>
                <span role="cell" data-label={t.compare.colNew}>
                  {b}
                </span>
              </div>
            ))}
          </div>
        </div>
      </section>

      <section className="section section-field torn-top" id="whats-next">
        <div className="wrap">
          <h2 className="title">{t.next.title}</h2>
          <p className="lead lead-on-dark">{t.next.lead}</p>
          <div className="coming">
            {t.next.items.map((item) => (
              <article key={item.title}>
                <h3>{item.title}</h3>
                <p>{item.body}</p>
              </article>
            ))}
          </div>
        </div>
      </section>

      <section className="section torn-top" id="privacy">
        <div className="wrap">
          <h2 className="title">{t.privacy.title}</h2>
          <p className="lead narrow">{t.privacy.lead}</p>
          <div className="privacy">
            <div className="privacy-col">
              <h3>{t.privacy.publicTitle}</h3>
              <ul>
                {t.privacy.publicItems.map((x) => (
                  <li key={x}>{x}</li>
                ))}
              </ul>
            </div>
            <div className="privacy-col">
              <h3>{t.privacy.privateTitle}</h3>
              <ul>
                {t.privacy.privateItems.map((x) => (
                  <li key={x}>{x}</li>
                ))}
              </ul>
            </div>
          </div>
          <p className="fine narrow">
            {t.privacy.fine}{' '}
            <a href={contractUrl()} target="_blank" rel="noreferrer">
              {t.privacy.fineLink}
            </a>
            .
          </p>
        </div>
      </section>

      <ClaimCta />
    </>
  )
}

function ClaimCta() {
  const { t } = useI18n()
  const [handle, setHandle] = useState('')
  const clean = handle.toLowerCase().replace(/[^a-z0-9_]/g, '').slice(0, 24)
  return (
    <section className="section cta torn-top">
      <ClosingDoodles />
      <div className="wrap cta-grid">
        <h2 className="title">{t.claim.title}</h2>
        <form
          className="claim"
          onSubmit={(e) => {
            e.preventDefault()
            navigate(clean ? `/create?handle=${clean}` : '/create')
          }}
        >
          <label className="claim-field">
            <span className="muted">coffeeonchain/</span>
            <input value={clean} onChange={(e) => setHandle(e.target.value)} placeholder={t.claim.placeholder} aria-label={t.claim.label} />
          </label>
          <button className="btn btn-primary btn-lg" type="submit">
            {t.claim.cta}
          </button>
        </form>
      </div>
    </section>
  )
}
