import { fetchCreator, fetchCreatorByOwner, fetchHandleOwner } from '../api/creators'
import { fetchTips } from '../api/tips'
import type { TipPage } from '../api/tips'
import { registerCreator } from '../lib/contract'
import type { PhaseListener } from '../lib/contract'
import type { Wallet } from '../wallet'
import { waitForIndexer } from './indexer'

/** Tips per wall page: the backend's default page size (DEFAULT_PAGE_SIZE in tips/service.rs). */
export const WALL_PAGE_SIZE = 20

/**
 * One page of the creator's wall, newest first. Pass the previous page's
 * `nextCursor` for the next (older) one.
 */
export function loadWallPage(handle: string, cursor: string | null = null): Promise<TipPage> {
  return fetchTips(handle, cursor, WALL_PAGE_SIZE)
}

export type ClaimResult = { ok: true } | { ok: false; reason: 'alreadyHas' | 'taken' }

/**
 * Registers `handle` for the wallet's address: checks the wallet has no page and the handle
 * is free, signs the `register` call, then waits for the backend to index it
 * so the new page loads right away.
 */
export async function claimHandle(wallet: Wallet, handle: string, price: bigint, onPhase: PhaseListener): Promise<ClaimResult> {
  onPhase('preparing')
  const owner = wallet.address
  const [existing, handleOwner] = await Promise.all([fetchCreatorByOwner(owner), fetchHandleOwner(handle)])
  if (existing) return { ok: false, reason: 'alreadyHas' }
  if (handleOwner) return { ok: false, reason: 'taken' }
  await registerCreator(wallet, handle, price, onPhase)
  await waitForIndexer(`creator ${handle}`, async () => (await fetchCreator(handle)) !== undefined)
  return { ok: true }
}
