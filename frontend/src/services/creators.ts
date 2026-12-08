import { fetchCreator, fetchCreatorByOwner, fetchHandleOwner } from '../api/creators'
import { fetchTips, MAX_TIP_PAGE } from '../api/tips'
import type { Tip } from '../api/tips'
import type { Profile, RewardsSummary } from '../api/creators'
import { registerCreator } from '../lib/contract'
import type { Creator, PhaseListener } from '../lib/contract'
import type { Wallet } from '../wallet'
import { waitForIndexer } from './indexer'

/** Pages read for the wall: up to WALL_MAX_PAGES * MAX_TIP_PAGE tips. */
const WALL_MAX_PAGES = 20

export interface CreatorPageData {
  creator: Creator
  profile: Profile
  rewards: RewardsSummary
  tips: Tip[]
}

/** Everything the creator page shows. `undefined` if the handle is not registered. */
export async function loadCreatorPage(handle: string): Promise<CreatorPageData | undefined> {
  const found = await fetchCreator(handle)
  if (!found) return undefined
  return { ...found, tips: await loadWall(handle) }
}

/** The creator's wall, newest first, following the backend's cursor. */
export async function loadWall(handle: string): Promise<Tip[]> {
  const tips: Tip[] = []
  let cursor: string | null = null
  for (let page = 0; page < WALL_MAX_PAGES; page++) {
    const res = await fetchTips(handle, cursor, MAX_TIP_PAGE)
    tips.push(...res.tips)
    cursor = res.nextCursor
    if (!cursor) break
  }
  return tips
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
