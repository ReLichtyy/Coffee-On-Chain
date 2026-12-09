import { contractUrl, DEMO_HANDLE } from '../../../config'
import { Backdrop } from '../../../components/Backdrop'
import { Icon, type IconName } from '../../../components/Icon'
import { LogoMark } from '../../../components/Logo'
import { Reveal } from '../../../components/Reveal'
import { TipStage } from '../../../components/TipStage'
import { useI18n } from '../../../i18n'
import { money, toUnits } from '../../../lib/format'
import { linkProps } from '../../../lib/router'
import { pageAddress } from '../../../lib/tipLook'
import { Accent } from '../components/Accent'
import { ClaimForm } from '../components/ClaimForm'
import { FooterParallax } from '../components/FooterParallax'
import { StepCard } from '../components/StepCard'
import { TrackCard } from '../components/TrackCard'
import { DEMO } from '../demo'

/** One icon per row of the comparison table, in the order of t.compare.rows. */
const CMP_ICONS: IconName[] = ['wallet', 'coins', 'users', 'receipt']

export function HomePage() {
  const { t, lang } = useI18n()
  const price = toUnits(DEMO.price)
  const host = window.location.host
  return (
    <div className="home">
      <Backdrop floaters />

      <section className="wrap hero-e">
        <Reveal className="hero-copy" stagger>
          <h1>
            {t.hero.titleA} <em>{t.hero.titleB}</em>
          </h1>
          <p className="hero-lead">{t.hero.lead}</p>
          <ClaimForm />
          {DEMO_HANDLE && (
            <p className="hero-alt">
              <span className="av" aria-hidden="true">
                {DEMO_HANDLE[0].toUpperCase()}
              </span>
              {t.hero.seeReal} <a {...linkProps(`/${DEMO_HANDLE}`)}>{pageAddress(host, DEMO_HANDLE)}</a>
            </p>
          )}
        </Reveal>
        <Reveal className="hero-vis" delay={2}>
          <TipStage
            readme
            name={DEMO.name}
            handle={DEMO.handle}
            subtitle={t.demo.role}
            price={DEMO.price}
            wall={[
              { message: t.demo.peek[0], amount: money(price, lang) },
              { message: t.demo.peek[1], amount: money(price * 5n, lang) },
            ]}
          />
        </Reveal>
      </section>

      <section className="wrap sec" id="how-it-works">
        <Reveal className="sec-head">
          <h2>
            <Accent parts={t.steps.title} />
          </h2>
          <p>{t.steps.lead}</p>
        </Reveal>
        <Reveal as="ol" className="steps3" stagger>
          <StepCard
            n={1}
            item={t.steps.items[0]}
            vizHidden={false}
            visual={
              <div className="step-viz-col">
                <div className="mini mini-claim" aria-hidden="true">
                  <span>…/</span>
                  <b>{DEMO.handle}</b>
                  <i>{t.steps.create}</i>
                </div>
                <span className="mini mini-price">{t.creator.price(money(price, lang))}</span>
              </div>
            }
          />
          <StepCard
            n={2}
            item={t.steps.items[1]}
            visual={
              <div className="share">
                <span className="mini share-link">
                  <span className="share-url">{pageAddress(host, DEMO.handle)}</span>
                  <i>{t.steps.copy}</i>
                </span>
                <div className="share-tags">
                  {t.steps.places.map((p) => (
                    <span key={p}>{p}</span>
                  ))}
                </div>
              </div>
            }
          />
          <StepCard
            n={3}
            item={t.steps.items[2]}
            visual={
              <div className="mini mini-tip">
                <span className="plus">+{money(price * 3n, lang)} USDC</span>
                <span className="when">
                  {t.ticket.justNow} · {t.creator.txShort}
                </span>
                <span className="m">“{t.steps.sampleMessage}”</span>
              </div>
            }
          />
        </Reveal>
      </section>

      <section className="wrap sec">
        <Reveal className="sec-head">
          <h2>
            <Accent parts={t.compare.title} />
          </h2>
          <p>{t.compare.lead}</p>
        </Reveal>
        <Reveal className="compare" role="table" aria-label={t.compare.colNew}>
          <div className="compare-row" role="row">
            <span className="cmp-h" role="columnheader" />
            <span className="cmp-h cmp-old" role="columnheader">
              {t.compare.colOld}
            </span>
            <span className="cmp-h cmp-new" role="columnheader">
              <LogoMark size={22} />
              {t.compare.colNew}
            </span>
          </div>
          {t.compare.rows.map(([k, a, b], i) => (
            <div className="compare-row" role="row" key={k} tabIndex={0}>
              <span className="cmp-k" role="rowheader">
                <Icon name={CMP_ICONS[i]} />
                <span>{k}</span>
              </span>
              <span className="cmp-old" role="cell">
                {a}
              </span>
              <span className="cmp-new" role="cell">
                <Icon name="tick" />
                <span>{b}</span>
              </span>
            </div>
          ))}
        </Reveal>
      </section>

      <section className="wrap sec" id="whats-next">
        <Reveal className="sec-head">
          <h2>
            <Accent parts={t.next.title} />
          </h2>
          <p>{t.next.lead}</p>
        </Reveal>
        <Reveal as="ul" className="tracks" stagger>
          <TrackCard
            item={t.next.items[0]}
            icon="bolt"
            visual={
              <div className="mini mini-login">
                <span className="mini-btn">
                  <Icon name="google" />
                  {t.connect.google}
                </span>
                <span className="mini-btn is-dark">
                  <Icon name="mail" />
                  {t.connect.email}
                </span>
              </div>
            }
          />
          <TrackCard
            item={t.next.items[1]}
            icon="lock"
            visual={
              <div className="mini mini-goal">
                <h4>{t.next.goalName}</h4>
                <div className="mini-bar">
                  <i style={{ width: '64%' }} />
                </div>
                <div className="mini-goal-meta">
                  <span>{t.goal.progress('96', '150')}</span>
                  <span>{t.goal.supporters(14)}</span>
                </div>
                <p className="esc">
                  <Icon name="shield" />
                  {t.next.escrow}
                </p>
              </div>
            }
          />
          <TrackCard
            item={t.next.items[2]}
            icon="badge"
            visual={
              <div className="mini mini-cred">
                <span className="medal">
                  <span>S</span>
                </span>
                <div>
                  <b>{t.next.supporterOf(DEMO.handle)}</b>
                  <small>{t.next.tipsOf(3, 5)}</small>
                  <div className="meter">
                    {[1, 2, 3, 4, 5].map((n) => (
                      <i key={n} className={n <= 3 ? 'is-on' : ''} />
                    ))}
                  </div>
                </div>
              </div>
            }
          />
        </Reveal>
      </section>

      <div className="home-tail">
        <FooterParallax />
        <section className="wrap sec" id="privacy">
          <Reveal className="priv">
            <div>
              <h2 className="h2">
                <Accent parts={t.privacy.title} />
              </h2>
              <p className="priv-lead">{t.privacy.lead}</p>
            </div>
            <div className="priv-cols">
              <div className="priv-col" tabIndex={0} aria-labelledby="priv-public">
                <h3 id="priv-public">
                  <Icon name="chain" />
                  {t.privacy.publicTitle}
                </h3>
                <ul>
                  {t.privacy.publicItems.map((x) => (
                    <li key={x}>{x}</li>
                  ))}
                </ul>
              </div>
              <div className="priv-col" tabIndex={0} aria-labelledby="priv-private">
                <h3 id="priv-private">
                  <Icon name="lock" />
                  {t.privacy.privateTitle}
                </h3>
                <ul>
                  {t.privacy.privateItems.map((x) => (
                    <li key={x}>{x}</li>
                  ))}
                </ul>
              </div>
            </div>
            <p className="priv-fine">
              {t.privacy.fine}{' '}
              <a href={contractUrl()} target="_blank" rel="noreferrer">
                {t.privacy.fineLink}
              </a>
              .
            </p>
          </Reveal>
        </section>

        <section className="wrap">
          <Reveal className="cta">
            <h2 className="h2">
              <Accent parts={t.claim.title} />
            </h2>
            <ClaimForm />
          </Reveal>
        </section>
      </div>
    </div>
  )
}
