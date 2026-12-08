// Reads come from the backend's index of contract events, which trails the
// chain by a few seconds (its POLL_INTERVAL_SECS). After a write, wait until
// the index shows it so the next screen doesn't show stale data.

const INTERVAL_MS = 1_500
const TIMEOUT_MS = 30_000

/**
 * Polls `indexed` until it returns true. Resolves false after the timeout so
 * the flow can go on (the write already succeeded on-chain); failed checks are
 * logged and retried.
 */
export async function waitForIndexer(what: string, indexed: () => Promise<boolean>): Promise<boolean> {
  const deadline = Date.now() + TIMEOUT_MS
  for (;;) {
    try {
      if (await indexed()) return true
    } catch (err) {
      console.warn(`[indexer] checking ${what} failed, retrying`, err)
    }
    if (Date.now() + INTERVAL_MS > deadline) {
      console.warn(`[indexer] ${what} not indexed after ${TIMEOUT_MS / 1000}s; showing what the backend has`)
      return false
    }
    await new Promise((resolve) => setTimeout(resolve, INTERVAL_MS))
  }
}
