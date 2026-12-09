/**
 * Remembers across a full-page redirect (Cavos Google OAuth) that the visitor
 * started the testnet payment steps from a deferred tip box (e.g. the home hero),
 * so returning from `/auth/callback` reopens the setup right where they left off.
 *
 * Plain SPA navigation clears the flag so revisiting the home page later starts
 * with the compact hero box again.
 */

const STORAGE_KEY = 'coc.heroTipSetup'

interface StorageLike {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
  removeItem(key: string): void
}

function defaultStorage(): StorageLike | null {
  try {
    return typeof window !== 'undefined' ? window.sessionStorage : null
  } catch {
    return null
  }
}

/**
 * Reads and clears the stored handle once per page load so React StrictMode
 * remounts still see the same pending handle.
 */
export function takePendingHeroSetup(storage: StorageLike | null = defaultStorage()): string | null {
  if (!storage) return null
  try {
    const value = storage.getItem(STORAGE_KEY)
    if (value) storage.removeItem(STORAGE_KEY)
    return value || null
  } catch {
    return null
  }
}

export function savePendingHeroSetup(handle: string, storage: StorageLike | null = defaultStorage()): void {
  if (!storage) return
  try {
    storage.setItem(STORAGE_KEY, handle)
  } catch {
    // Private browsing or blocked storage: the visitor can still click Pay again.
  }
}

export function clearPendingHeroSetup(storage: StorageLike | null = defaultStorage()): void {
  if (!storage) return
  try {
    storage.removeItem(STORAGE_KEY)
  } catch {
    // Ignore storage errors on cleanup.
  }
}

/**
 * Module-level handle captured once at load time (before StrictMode double-effects).
 * Cleared explicitly when the deferred box consumes it or resets on SPA leave.
 */
let pendingAtLoad: string | null = takePendingHeroSetup()

export function peekPendingHeroSetup(handle: string): boolean {
  return pendingAtLoad === handle
}

export function clearLoadedHeroSetup(): void {
  pendingAtLoad = null
}
