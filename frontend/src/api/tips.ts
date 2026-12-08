import type { Support } from 'coffee'
import { date, getJson, int, list, nullableStr, record, seg, str, units } from './client'
import type { Json } from './client'

// Tip reads, served by backend/src/modules/tips (support) and
// backend/src/modules/creators (the wall, addressed by handle).

/** One tip on the wall. */
export interface Tip {
  id: string
  from: string
  amount: bigint
  coffees: number
  message: string
  at: Date
  txHash: string
}

export interface TipPage {
  tips: Tip[]
  /** Pass back as `cursor` for the next (older) page; `null` on the last page. */
  nextCursor: string | null
}

/** Largest page the backend serves (MAX_PAGE_SIZE in tips/service.rs). */
export const MAX_TIP_PAGE = 100

function toTip(value: unknown): Tip {
  const obj = record(value, 'tip')
  return {
    id: str(obj, 'id'),
    from: str(obj, 'from'),
    amount: units(obj, 'amount'),
    coffees: int(obj, 'coffees'),
    message: str(obj, 'message'),
    at: date(obj, 'at'),
    txHash: str(obj, 'txHash'),
  }
}

/**
 * `GET /api/creators/{handle}/tips`: a page of the wall, newest first.
 * Rejects with `creator_not_found` if the handle is unknown.
 */
export async function fetchTips(handle: string, cursor?: string | null, limit?: number): Promise<TipPage> {
  const body: Json = record(
    await getJson(`/api/creators/${seg(handle)}/tips`, { cursor: cursor ?? undefined, limit }),
    'tip page',
  )
  return { tips: list(body, 'tips').map(toTip), nextCursor: nullableStr(body, 'nextCursor') }
}

/** `GET /api/support/{creator}/{supporter}`: what a supporter has given a creator. */
export async function fetchSupport(creator: string, supporter: string): Promise<Support> {
  const obj = record(await getJson(`/api/support/${seg(creator)}/${seg(supporter)}`), 'support')
  return { tips: int(obj, 'tips'), coffees: int(obj, 'coffees'), total: units(obj, 'total') }
}
