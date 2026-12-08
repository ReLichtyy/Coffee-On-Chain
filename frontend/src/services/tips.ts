import { fetchSupport } from '../api/tips'
import { sendTip } from '../lib/contract'
import type { Creator, PhaseListener, Support } from '../lib/contract'
import type { Wallet } from '../wallet'
import { waitForIndexer } from './indexer'

export interface SentTip {
  /**
   * What `from` has given the creator, including this tip (from the contract).
   * Missing when a sponsored tip went through but its result could not be read.
   */
  support?: Support
  hash?: string
}

/**
 * Sends a tip of `amount` token units from `wallet` to `creator`, then waits for
 * the backend to index it so the wall and stats include it.
 *
 * The wait compares against the backend's own count from before the tip, not
 * the contract's: the index can miss old events (the RPC only keeps about a
 * week), so its count may never reach the contract's.
 */
export async function tipCreator(
  wallet: Wallet,
  creator: Creator,
  amount: bigint,
  message: string,
  onPhase: PhaseListener,
): Promise<SentTip> {
  onPhase('preparing')
  const from = wallet.address
  const before = await indexedTipCount(creator.owner, from)
  const { result, hash } = await sendTip(wallet, creator.owner, amount, message, onPhase)
  if (before === undefined) {
    console.warn('[tips] no backend baseline for this tip; not waiting for the indexer')
  } else {
    await waitForIndexer('tip', async () => (await fetchSupport(creator.owner, from)).tips > before)
  }
  return { support: result, hash }
}

/**
 * Tips from `supporter` to `creator` the backend has indexed so far, or
 * `undefined` if it can't be read. A failed read must not block the tip: it
 * only means there is nothing to wait for afterwards.
 */
async function indexedTipCount(creator: string, supporter: string): Promise<number | undefined> {
  try {
    return (await fetchSupport(creator, supporter)).tips
  } catch (err) {
    console.error(`[tips] reading indexed support of ${supporter} for ${creator} failed`, err)
    return undefined
  }
}
