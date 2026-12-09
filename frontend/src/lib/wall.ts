import type { Tip, TipPage } from '../api/tips'

/** The part of the wall loaded so far, newest first, and where the next (older) page starts. */
export interface WallPage {
  tips: Tip[]
  /** The backend's `nextCursor`: `null` once the oldest tip is loaded. */
  cursor: string | null
}

/** The first page as the wall. */
export function firstWallPage(page: TipPage): WallPage {
  return { tips: page.tips, cursor: page.nextCursor }
}

/** Appends an older page ("Show more"). A tip already shown is not repeated. */
export function appendWallPage(wall: WallPage, page: TipPage): WallPage {
  const seen = new Set(wall.tips.map((tip) => tip.id))
  return { tips: [...wall.tips, ...page.tips.filter((tip) => !seen.has(tip.id))], cursor: page.nextCursor }
}

/**
 * Puts the newest page (read again after a tip) on top of the wall already
 * loaded. Older pages and their cursor stay, so "Show more" goes on from where
 * it was.
 */
export function mergeNewestPage(wall: WallPage | null, page: TipPage): WallPage {
  if (!wall) return firstWallPage(page)
  const seen = new Set(wall.tips.map((tip) => tip.id))
  return { tips: [...page.tips.filter((tip) => !seen.has(tip.id)), ...wall.tips], cursor: wall.cursor }
}

/**
 * The tips to show: the loaded ones, with the tips just sent (newest first) on
 * top, each until the backend has indexed it (same transaction hash).
 */
export function withPendingTip(tips: Tip[], pending: Tip[]): Tip[] {
  const indexed = new Set(tips.map((tip) => tip.txHash))
  const waiting = pending.filter((tip) => !indexed.has(tip.txHash))
  return waiting.length === 0 ? tips : [...waiting, ...tips]
}
