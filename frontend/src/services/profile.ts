import { ApiError } from '../api/client'
import { putProfile } from '../api/creators'
import type { CreatorWithProfile, Profile } from '../api/creators'
import type { Messages } from '../i18n/en'
import { SignMessageError } from '../wallet'
import type { Wallet } from '../wallet'
import { CAVOS_DEVICE_ERROR, CavosKeyRotatedError } from '../wallet/cavos'

// Editing the off-chain profile (docs/decisiones/0010). The owner proves the
// page is theirs by signing a text with their wallet (SEP-53, or Cavos' own
// scheme, which goes along as `scheme`); the backend rebuilds the same text
// from the fields it receives and checks the signature against the page's
// owner address. Nothing goes on-chain.

/** Limits enforced by the backend (backend/src/modules/creators/profile.rs). */
export const DISPLAY_NAME_MAX = 50
export const BIO_MAX = 280
export const AVATAR_URL_MAX = 500

/** What the form holds: raw text, possibly with spaces around it. */
export interface ProfileDraft {
  displayName: string
  bio: string
  avatarUrl: string
}

/** Thrown before asking for a signature when the wallet has no way to sign messages. */
export class ProfileNeedsMessageSigningError extends Error {
  constructor() {
    super('profile: this wallet cannot sign messages; connect a browser wallet like Freighter')
    this.name = 'ProfileNeedsMessageSigningError'
  }
}

/** Thrown before asking for a signature when the photo URL is not https. */
export class ProfileAvatarUrlError extends Error {
  constructor(url: string) {
    super(`profile: the photo URL must start with https:// (got ${JSON.stringify(url)})`)
    this.name = 'ProfileAvatarUrlError'
  }
}

/** Which field rule failed, checked before asking for a signature. */
export type ProfileFieldProblem = 'nameAt' | 'nameHidden' | 'bioHidden'

/**
 * Thrown before asking for a signature when a field breaks a rule the backend
 * enforces (`ProfileUpdate::profile` in backend/src/modules/creators/profile.rs).
 */
export class ProfileFieldError extends Error {
  readonly problem: ProfileFieldProblem

  constructor(problem: ProfileFieldProblem) {
    super(`profile: field rule failed (${problem})`)
    this.name = 'ProfileFieldError'
    this.problem = problem
  }
}

// Same rules as the backend. Cc: control characters; Cf: invisible formatting
// characters (zero-width spaces and joiners, bidi overrides such as U+202E).
const NAME_HIDDEN = /[\p{Cc}\p{Cf}]/u
/** Hidden characters in a text that may have line breaks (`check_multiline_text` in the backend): the bio and the exclusive text. */
export const MULTILINE_HIDDEN = /(?!\n)\p{Cc}|\p{Cf}/u
// The name replaces the @handle in the page title: it cannot look like one.
const NAME_HANDLE_LIKE = /^[@\uFF20\uFE6B]/

/** The first field rule `profile` breaks, or `null` if it passes them all. */
export function profileFieldProblem(profile: Profile): ProfileFieldProblem | null {
  if (profile.displayName !== null) {
    if (NAME_HIDDEN.test(profile.displayName)) return 'nameHidden'
    if (NAME_HANDLE_LIKE.test(profile.displayName)) return 'nameAt'
  }
  if (profile.bio !== null && MULTILINE_HIDDEN.test(profile.bio)) return 'bioHidden'
  return null
}

/** Trimmed fields, blank as `null`: what is signed and what the backend stores. */
export function normalizeProfile(draft: ProfileDraft): Profile {
  const clean = (value: string) => {
    const trimmed = value.trim()
    return trimmed.length > 0 ? trimmed : null
  }
  return { displayName: clean(draft.displayName), bio: clean(draft.bio), avatarUrl: clean(draft.avatarUrl) }
}

/**
 * The exact text the owner signs. Mirrors `signed_message` in
 * backend/src/modules/creators/profile.rs: change both together, or every
 * signature fails with `invalid_signature`.
 */
export function profileMessage(handle: string, profile: Profile, timestamp: number): string {
  return [
    'CoffeeOnChain profile update',
    `handle:${handle}`,
    `name:${profile.displayName ?? ''}`,
    `avatar:${profile.avatarUrl ?? ''}`,
    `ts:${timestamp}`,
    // Last on purpose: the bio is the only field that may have line breaks.
    `bio:${profile.bio ?? ''}`,
  ].join('\n')
}

/**
 * Signs the profile with `wallet` and saves it. Resolves to the creator with
 * the saved profile. Rejects with `ProfileNeedsMessageSigningError`,
 * `ProfileFieldError`, `ProfileAvatarUrlError`, the wallet's
 * `SignMessageError` or the backend's `ApiError`.
 */
export async function updateProfile(
  wallet: Wallet,
  handle: string,
  draft: ProfileDraft,
  onPhase: (phase: ProfilePhase) => void,
): Promise<CreatorWithProfile> {
  const signer = wallet.messageSigner
  if (!signer) throw new ProfileNeedsMessageSigningError()
  const profile = normalizeProfile(draft)
  const problem = profileFieldProblem(profile)
  if (problem) throw new ProfileFieldError(problem)
  if (profile.avatarUrl && !/^https:\/\/[^/\s]/.test(profile.avatarUrl)) throw new ProfileAvatarUrlError(profile.avatarUrl)

  const timestamp = Math.floor(Date.now() / 1000)
  onPhase('signing')
  const signature = await signer.sign(profileMessage(handle, profile, timestamp))
  onPhase('saving')
  return putProfile(handle, { ...profile, timestamp, scheme: signer.scheme, signature })
}

export type ProfilePhase = 'signing' | 'saving'

export type ProfileErrorKey = keyof Messages['profileErrors']

/** Maps a failed `updateProfile` to a translatable message. */
export function profileErrorKey(err: unknown): ProfileErrorKey {
  if (err instanceof ProfileNeedsMessageSigningError) return 'needsBrowserWallet'
  if (err instanceof ProfileFieldError) return err.problem
  if (err instanceof ProfileAvatarUrlError) return 'avatarUrl'
  if (err instanceof CavosKeyRotatedError) return 'cavosKeyRotated'
  if (err instanceof Error && err.message === CAVOS_DEVICE_ERROR) return 'cavosDevice'
  if (err instanceof SignMessageError) return err.reason === 'failed' ? 'generic' : err.reason
  if (err instanceof ApiError) {
    if (err.code === 'invalid_signature') return 'signature'
    if (err.code === 'stale_signature') return 'stale'
    // The form keeps the body far below the limit; reaching it means a field
    // got past the checks above.
    if (err.code === 'invalid_profile' || err.code === 'payload_too_large') return 'invalid'
  }
  return 'generic'
}
