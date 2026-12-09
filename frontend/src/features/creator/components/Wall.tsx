import { useId, useState } from 'react'
import { txUrl } from '../../../config'
import type { Tip } from '../../../api/tips'
import { ago, dateTime, money, shortAddress } from '../../../lib/format'
import type { WallPage } from '../../../lib/wall'
import { useI18n } from '../../../i18n'
import { Icon } from '../../../components/Icon'

export type WallLoad = { state: 'loading' } | { state: 'error' } | { state: 'ok'; page: WallPage }

/** Where the wall is after a tip: reading the index again, done, or the index was late. */
export type WallSync = 'idle' | 'syncing' | 'late'

/** Placeholder rows while the first page of the wall loads. */
const WALL_SKELETON_ROWS = 3

/**
 * Recent tips read from the network, newest first, one page at a time. The
 * one just sent is highlighted.
 */
export function Wall({
  wall,
  tips,
  freshTx,
  sync,
  onMore,
  onRetry,
}: {
  wall: WallLoad
  tips: Tip[] | null
  freshTx: string | null
  sync: WallSync
  onMore: () => Promise<void>
  onRetry: () => void
}) {
  const { t, lang } = useI18n()
  const headingId = useId()
  const [more, setMore] = useState<'idle' | 'loading' | 'error'>('idle')
  // A failed "Show more" belongs to the wall it failed on: once the wall is
  // read again (Retry, the refresh after a tip), its message goes.
  const [moreWall, setMoreWall] = useState(wall)
  if (moreWall !== wall) {
    setMoreWall(wall)
    if (more === 'error') setMore('idle')
  }
  const hasMore = wall.state === 'ok' && wall.page.cursor !== null

  async function showMore() {
    setMore('loading')
    try {
      await onMore()
      setMore('idle')
    } catch (err) {
      console.error('[creator] loading more of the wall failed', err)
      setMore('error')
    }
  }

  return (
    <section className="card wallc" aria-labelledby={headingId}>
      <div className="card-head">
        <h2 className="card-title" id={headingId}>
          {t.creator.wall}
        </h2>
        <span className="fine">{t.creator.wallNote}</span>
      </div>
      <div role="status">
        {sync === 'syncing' && (
          <p className="wall-sync">
            <span className="spin" aria-hidden="true" />
            {t.creator.wallSyncing}
          </p>
        )}
        {sync === 'late' && (
          <div className="notice is-info wall-late">
            <Icon name="info" />
            <span>{t.creator.wallLate}</span>
          </div>
        )}
        {wall.state === 'loading' && <span className="sr-only">{t.creator.wallLoading}</span>}
      </div>
      {wall.state === 'loading' && (
        <ul className="wall-rows wall-skel" aria-hidden="true">
          {Array.from({ length: WALL_SKELETON_ROWS }, (_, i) => (
            <li key={i} className="wall-row">
              <span className="wcup" />
              <div className="wall-main">
                <span className="skel-line" />
                <span className="skel-line is-short" />
              </div>
            </li>
          ))}
        </ul>
      )}
      {wall.state === 'error' && (
        <div className="wall-error">
          <p className="muted">{t.creator.wallError}</p>
          <button type="button" className="btn btn-ghost" onClick={onRetry}>
            {t.creator.reload}
          </button>
        </div>
      )}
      {tips?.length === 0 && (
        <div className="wall-empty">
          <Icon name="cup" />
          <p>{t.creator.wallEmpty}</p>
        </div>
      )}
      {tips && tips.length > 0 && (
        <ul className="wall-rows">
          {tips.map((tip) => (
            <li key={tip.id} className={`wall-row ${tip.txHash === freshTx ? 'is-new' : ''}`}>
              <span className="wcup">
                <Icon name="cup" />
                <b aria-hidden="true">{tip.coffees}</b>
                <span className="sr-only">{t.demo.coffees(tip.coffees)}</span>
              </span>
              <div className="wall-main">
                {tip.message ? <p className="wall-msg">{tip.message}</p> : <p className="wall-msg is-none">{t.ticket.noMessage}</p>}
                <p className="wall-meta">
                  {shortAddress(tip.from)} · {ago(tip.at, lang) ?? t.ticket.justNow}
                </p>
              </div>
              <p className="wall-amt">
                {money(tip.amount, lang)}
                <span className="sr-only"> USDC</span>
                <a
                  href={txUrl(tip.txHash)}
                  target="_blank"
                  rel="noreferrer"
                  aria-label={t.creator.viewTipTx(money(tip.amount, lang), shortAddress(tip.from), dateTime(tip.at, lang))}
                >
                  {t.creator.txShort}
                </a>
              </p>
            </li>
          ))}
        </ul>
      )}
      {hasMore && (
        <div className="wall-more">
          {more === 'error' && <p className="muted">{t.creator.wallError}</p>}
          <button type="button" className="btn btn-ghost" onClick={() => void showMore()} disabled={more === 'loading'}>
            {more === 'loading' ? t.creator.wallMoreLoading : t.creator.wallMore}
          </button>
        </div>
      )}
    </section>
  )
}
