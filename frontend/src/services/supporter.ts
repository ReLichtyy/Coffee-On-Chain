import { ApiError } from '../api/client'
import type { RewardsSummary } from '../api/creators'
import { fetchExclusiveContent, putRewards } from '../api/supporter'
import type { ExclusiveContent, SupporterStatus } from '../api/supporter'
import type { Messages } from '../i18n/en'
import { MULTILINE_HIDDEN } from './profile'
import { CAVOS_DEVICE_ERROR, CavosKeyRotatedError } from '../wallet/cavos'
import { SignMessageError } from '../wallet'
import type { MessageSigner, Wallet } from '../wallet'

// Supporter credential with ACTA. A wallet that gave the creator enough tips
// claims it and the platform issues it (the supporter signs nothing). The
// credential unlocks exclusive text and a link the creator keeps off-chain:
// to read them, the supporter signs a message that proves the wallet is theirs.
// The creator edits the settings by signing with their wallet (SEP-53 or Cavos), like
// the profile (services/profile.ts).

/** Limits enforced by the backend (backend/src/modules/creators/rewards.rs). */
export const THRESHOLD_MIN = 1
export const THRESHOLD_MAX = 1000
export const EXCLUSIVE_TEXT_MAX = 1000
export const EXCLUSIVE_URL_MAX = 300

/** What the rewards form holds: raw text. */
export interface RewardsDraft {
  threshold: string
  exclusiveText: string
  exclusiveUrl: string
}

/** Checked and trimmed settings: what is signed and what the backend stores. */
export interface RewardsSettings {
  threshold: number
  exclusiveText: string
  exclusiveUrl: string
}

/** Which field rule failed, checked before asking for a signature. */
export type RewardsProblem = 'threshold' | 'text' | 'textHidden' | 'url'

/** Thrown before asking for a signature when a field breaks a rule the backend enforces. */
export class RewardsFieldError extends Error {
  readonly problem: RewardsProblem

  constructor(problem: RewardsProblem) {
    super(`rewards: field rule failed (${problem})`)
    this.name = 'RewardsFieldError'
    this.problem = problem
  }
}

/** Thrown before asking for a signature when the wallet has no way to sign messages. */
export class RewardsNeedsSignerError extends Error {
  constructor() {
    super('rewards: this wallet cannot sign messages; connect the browser wallet that owns the page')
    this.name = 'RewardsNeedsSignerError'
  }
}

/** Thrown before asking for a signature when the wallet cannot sign messages at all. */
export class ExclusiveNeedsSignerError extends Error {
  constructor() {
    super('exclusive: this wallet cannot sign messages')
    this.name = 'ExclusiveNeedsSignerError'
  }
}

// Same rule as `check_https_url` in the backend: https://, a host, no spaces or control characters.
const HTTPS_URL = /^https:\/\/[^/\s\p{Cc}][^\s\p{Cc}]*$/u

/** `url` when it is an absolute https:// URL, else null: the only links shown to supporters. */
export function safeHttpsUrl(url: string | null): string | null {
  if (url === null || !HTTPS_URL.test(url)) return null
  try {
    return new URL(url).protocol === 'https:' ? url : null
  } catch {
    return null
  }
}

/** Characters as the backend counts them (Unicode code points, not UTF-16 units). */
export function charCount(text: string): number {
  let n = 0
  for (const _ of text) n++
  return n
}

/** The settings the draft holds, trimmed (as the backend stores them), or the first rule it breaks. */
export function checkRewards(draft: RewardsDraft): { ok: true; settings: RewardsSettings } | { ok: false; problem: RewardsProblem } {
  const thresholdText = draft.threshold.trim()
  const threshold = /^\d{1,4}$/.test(thresholdText) ? Number(thresholdText) : NaN
  if (!(threshold >= THRESHOLD_MIN && threshold <= THRESHOLD_MAX)) return { ok: false, problem: 'threshold' }
  const exclusiveText = draft.exclusiveText.trim()
  if (charCount(exclusiveText) > EXCLUSIVE_TEXT_MAX) return { ok: false, problem: 'text' }
  if (MULTILINE_HIDDEN.test(exclusiveText)) return { ok: false, problem: 'textHidden' }
  const exclusiveUrl = draft.exclusiveUrl.trim()
  if (charCount(exclusiveUrl) > EXCLUSIVE_URL_MAX || (exclusiveUrl.length > 0 && safeHttpsUrl(exclusiveUrl) === null))
    return { ok: false, problem: 'url' }
  return { ok: true, settings: { threshold, exclusiveText, exclusiveUrl } }
}

/**
 * The exact text the owner signs to save the settings. Mirrors the backend's
 * rewards message: change both together, or every save fails with
 * `invalid_signature`.
 */
export function rewardsMessage(handle: string, settings: RewardsSettings, timestamp: number): string {
  return [
    'CoffeeOnChain rewards update',
    `handle:${handle}`,
    `threshold:${settings.threshold}`,
    `url:${settings.exclusiveUrl}`,
    `ts:${timestamp}`,
    // Last on purpose: the text is the only field that may have line breaks.
    `text:${settings.exclusiveText}`,
  ].join('\n')
}

/**
 * The exact text a supporter signs to read the exclusive content. Mirrors the
 * backend's access message.
 */
export function exclusiveMessage(handle: string, wallet: string, timestamp: number): string {
  return ['CoffeeOnChain exclusive access', `handle:${handle}`, `wallet:${wallet}`, `ts:${timestamp}`].join('\n')
}

/** The step a signed request is in: waiting for the wallet, then waiting for the backend. */
export type SignPhase = 'signing' | 'sending'

/**
 * Signs the settings with the owner's wallet (SEP-53 or Cavos) and saves them.
 * Resolves to what the backend stored. Rejects with `RewardsNeedsSignerError`,
 * `RewardsFieldError`, the wallet's `SignMessageError` or the backend's `ApiError`.
 */
export async function updateRewards(
  wallet: Wallet,
  handle: string,
  draft: RewardsDraft,
  onPhase: (phase: SignPhase) => void,
): Promise<RewardsSummary> {
  const signer = wallet.messageSigner
  if (!signer) throw new RewardsNeedsSignerError()
  const checked = checkRewards(draft)
  if (!checked.ok) throw new RewardsFieldError(checked.problem)
  const { settings } = checked
  const ts = Math.floor(Date.now() / 1000)
  onPhase('signing')
  const signature = await signer.sign(rewardsMessage(handle, settings, ts))
  onPhase('sending')
  return putRewards(handle, { ...settings, ts, scheme: signer.scheme, signature })
}

/** Signs the access message with `signer` and reads the exclusive content as the backend has it. */
async function signedExclusive(
  wallet: Wallet,
  signer: MessageSigner,
  handle: string,
  onPhase: (phase: SignPhase) => void,
): Promise<ExclusiveContent> {
  const ts = Math.floor(Date.now() / 1000)
  onPhase('signing')
  const signature = await signer.sign(exclusiveMessage(handle, wallet.address, ts))
  onPhase('sending')
  return fetchExclusiveContent(handle, { wallet: wallet.address, ts, scheme: signer.scheme, signature })
}

/**
 * Signs the access message with the supporter's wallet (any scheme) and reads
 * the exclusive content. The link comes back only when it is https://.
 * Rejects with `ExclusiveNeedsSignerError`, the wallet's `SignMessageError`
 * or the backend's `ApiError`.
 */
export async function revealExclusive(wallet: Wallet, handle: string, onPhase: (phase: SignPhase) => void): Promise<ExclusiveContent> {
  const signer = wallet.messageSigner
  if (!signer) throw new ExclusiveNeedsSignerError()
  const content = await signedExclusive(wallet, signer, handle, onPhase)
  const url = safeHttpsUrl(content.url && content.url.length > 0 ? content.url : null)
  // The link is private: say it was dropped, never what it was.
  if (content.url && !url) console.warn(`[supporter] the exclusive link of @${handle} is not https://; not showing it`)
  return { text: content.text, url }
}

/**
 * The owner's current exclusive text and link, as the form holds them, so an
 * edit starts from what is saved instead of empty. The backend lets the page
 * owner read them with a signature of the access message (SEP-53 or Cavos).
 * The link is kept as stored (it fills a text field, it is not shown as a link).
 * Rejects with `RewardsNeedsSignerError`, the wallet's `SignMessageError` or
 * the backend's `ApiError`.
 */
export async function readOwnExclusive(
  wallet: Wallet,
  handle: string,
  onPhase: (phase: SignPhase) => void,
): Promise<Pick<RewardsDraft, 'exclusiveText' | 'exclusiveUrl'>> {
  const signer = wallet.messageSigner
  if (!signer) throw new RewardsNeedsSignerError()
  const content = await signedExclusive(wallet, signer, handle, onPhase)
  return { exclusiveText: content.text, exclusiveUrl: content.url ?? '' }
}

/**
 * Whether saving `draft` may delete exclusive content the creator has saved
 * (the backend stores empty as none). With the saved content loaded into the
 * form (`preloaded`), only when both fields are empty. Without it, when either
 * is: the form cannot tell an untouched field from one the creator cleared, and
 * a save replaces both. The form asks for an explicit confirmation before
 * signing such a save.
 */
export function wouldDeleteExclusive(hasExclusive: boolean, draft: RewardsDraft, preloaded: boolean): boolean {
  if (!hasExclusive) return false
  const textEmpty = draft.exclusiveText.trim().length === 0
  const urlEmpty = draft.exclusiveUrl.trim().length === 0
  return preloaded ? textEmpty && urlEmpty : textEmpty || urlEmpty
}

/** Re-reads of a credential the platform is still issuing: 5 s, doubling, at most a minute apart. */
const PENDING_POLL_FIRST_MS = 5_000
const PENDING_POLL_MAX_MS = 60_000
/** About seven minutes in all; ACTA settles in well under one. */
export const PENDING_POLL_ATTEMPTS = 10

/** How long to wait before re-read number `attempt` (0-based) of a pending credential, or null to stop. */
export function pendingPollDelay(attempt: number): number | null {
  if (attempt < 0 || attempt >= PENDING_POLL_ATTEMPTS) return null
  return Math.min(PENDING_POLL_FIRST_MS * 2 ** attempt, PENDING_POLL_MAX_MS)
}

/**
 * Whether a failed supporter read means the credentials are off: the backend
 * says so (`rewards_unavailable`), or it answers 404 or 503 without our error
 * shape (a backend without the route, or a proxy in front of it). Not an
 * error the visitor can fix: the section says so quietly instead.
 */
export function isSupporterUnavailable(err: unknown): boolean {
  if (!(err instanceof ApiError)) return false
  if (err.code === 'rewards_unavailable') return true
  return err.code === 'unexpected' && (err.status === 404 || err.status === 503)
}

/** Re-reads of the progress after a tip, until the backend's indexer counts it: 3 s apart, about 20 s in all. */
const TIP_REFRESH_MS = 3_000
export const TIP_REFRESH_ATTEMPTS = 7

/** How long to wait before re-read number `attempt` (0-based) after a tip, or null to stop. */
export function tipRefreshDelay(attempt: number): number | null {
  return attempt >= 0 && attempt < TIP_REFRESH_ATTEMPTS ? TIP_REFRESH_MS : null
}

/**
 * After a tip, what re-read number `attempt` (0-based) tells: the tips count
 * to compare the next read with, and how long until that read (null: stop).
 * It stops once the count differs from `baseline` (the indexer counted the
 * tip). With no count shown when the tip went through (`baseline` null: the
 * first read had not finished or had failed), the first successful read
 * becomes the baseline and the re-reads go on. A failed read (`read` null)
 * changes nothing.
 */
export function afterTipRead(
  attempt: number,
  baseline: number | null,
  read: Pick<SupporterStatus, 'tips'> | null,
): { baseline: number | null; delay: number | null } {
  if (read !== null && baseline !== null && read.tips !== baseline) return { baseline, delay: null }
  return { baseline: baseline ?? read?.tips ?? null, delay: tipRefreshDelay(attempt) }
}

/**
 * The message to show after a failed claim, once the progress was read again
 * (`reread`, null if that read failed). A `chain_error` means the issue was
 * sent and not confirmed yet: while the credential reads `pending` the panel
 * says so and keeps following it, so no error is shown.
 */
export function claimErrorAfterRead(key: SupporterErrorKey, reread: SupporterStatus | null): SupporterErrorKey | null {
  if (key === 'chain' && reread?.credential?.status === 'pending') return null
  return key
}

/** Tips counted toward the credential (capped at the threshold) and how far along, 0 to 100. */
export function supporterProgress(status: Pick<SupporterStatus, 'threshold' | 'tips'>): { counted: number; pct: number } {
  const counted = Math.min(status.tips, status.threshold)
  return { counted, pct: status.threshold > 0 ? Math.floor((counted * 100) / status.threshold) : 0 }
}

// ------------------------------------------------------------------ messages

export type SupporterErrorKey = keyof Messages['supporterErrors']
export type RewardsErrorKey = keyof Messages['rewardsErrors']

function signErrorKey(err: SignMessageError): 'unsupported' | 'rejected' | 'wrongAccount' | 'generic' {
  return err.reason === 'failed' ? 'generic' : err.reason
}

/** Maps a failed supporter action (load, claim, reveal) to a translatable message. */
export function supporterErrorKey(err: unknown): SupporterErrorKey {
  if (err instanceof ExclusiveNeedsSignerError) return 'unsupported'
  if (err instanceof CavosKeyRotatedError) return 'cavosKeyRotated'
  if (err instanceof SignMessageError) return signErrorKey(err)
  if (err instanceof Error && err.message === CAVOS_DEVICE_ERROR) return 'cavosDevice'
  if (isSupporterUnavailable(err)) return 'unavailable'
  if (err instanceof ApiError) {
    switch (err.code) {
      case 'not_eligible':
        return 'notEligible'
      case 'no_credential':
        return 'noCredential'
      case 'rate_limited':
        return 'rateLimited'
      // A daily cap or the issuer's balance: it passes on its own, unlike `rewards_unavailable`.
      case 'rewards_paused':
        return 'paused'
      case 'acta_error':
        return 'acta'
      case 'chain_error':
        return 'chain'
      case 'invalid_signature':
        return 'signature'
      case 'stale_signature':
        return 'stale'
      case 'creator_not_found':
        return 'missing'
      case 'invalid_wallet':
        return 'invalidWallet'
      default:
        return 'generic'
    }
  }
  return 'generic'
}

/** Maps a failed `updateRewards` (or the read of the current content before it) to a translatable message. */
export function rewardsErrorKey(err: unknown): RewardsErrorKey {
  if (err instanceof RewardsNeedsSignerError) return 'needsBrowserWallet'
  if (err instanceof RewardsFieldError) return err.problem
  if (err instanceof CavosKeyRotatedError) return 'cavosKeyRotated'
  if (err instanceof Error && err.message === CAVOS_DEVICE_ERROR) return 'cavosDevice'
  if (err instanceof SignMessageError) return signErrorKey(err)
  if (err instanceof ApiError) {
    switch (err.code) {
      case 'invalid_signature':
        return 'signature'
      case 'stale_signature':
        return 'stale'
      // The form keeps every field within its limit; reaching these means one got past the checks above.
      case 'invalid_rewards':
      case 'payload_too_large':
        return 'invalid'
      case 'rewards_unavailable':
        return 'unavailable'
      case 'creator_not_found':
        return 'missing'
      case 'rate_limited':
        return 'rateLimited'
      default:
        return 'generic'
    }
  }
  return 'generic'
}
