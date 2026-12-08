import { useSyncExternalStore } from 'react'

/** A page handle and the wallet address that owns it. */
export interface OwnedHandle {
  address: string
  handle: string
}

/**
 * The page the connected wallet just claimed on /create. The owner lookup
 * (`GET /api/owners/{owner}`) can lag behind the claim, so until it returns
 * the handle the claim result is the source the nav reads. One entry: only
 * the connected wallet matters, and a claim for another address is dropped.
 */
let claimed: OwnedHandle | null = null
const listeners = new Set<() => void>()

function emit(): void {
  for (const listener of listeners) listener()
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function getClaimedHandle(): OwnedHandle | null {
  return claimed
}

/** Records the handle `address` just registered (called once the claim succeeds). */
export function rememberClaimedHandle(address: string, handle: string): void {
  claimed = { address, handle }
  emit()
}

/** Drops the remembered claim unless it belongs to `address` (wallet changed or disconnected). */
export function forgetClaimedHandleUnless(address: string | null): void {
  if (!claimed || claimed.address === address) return
  claimed = null
  emit()
}

export function useClaimedHandle(): OwnedHandle | null {
  return useSyncExternalStore(subscribe, getClaimedHandle)
}

/**
 * The handle of the page `address` owns: the owner lookup when it found one
 * for this address, else a claim this address just made, else null. An empty
 * or late lookup never hides a claim the same wallet just made.
 */
export function resolveOwnHandle(
  address: string | null,
  lookedUp: OwnedHandle | null,
  justClaimed: OwnedHandle | null,
): string | null {
  if (!address) return null
  if (lookedUp?.address === address) return lookedUp.handle
  if (justClaimed?.address === address) return justClaimed.handle
  return null
}
