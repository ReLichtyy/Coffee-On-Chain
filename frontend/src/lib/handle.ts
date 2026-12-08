/** A creator username, as the contract accepts it: 3 to 24 of [a-z0-9_]. */
export const HANDLE_RE = /^[a-z0-9_]{3,24}$/

/**
 * Reads an optional handle from configuration (e.g. VITE_DEMO_HANDLE). Empty
 * or unset means "none". A set but malformed value throws, so a typo in the
 * deploy shows up at once instead of linking to a page that cannot exist.
 */
export function parseConfigHandle(name: string, raw: string | undefined): string | null {
  const value = raw?.trim() ?? ''
  if (value === '') return null
  const handle = value.replace(/^@/, '')
  if (!HANDLE_RE.test(handle)) {
    throw new Error(`${name} is not a valid username (3 to 24 of a-z, 0-9, _): ${JSON.stringify(raw)}`)
  }
  return handle
}
