import { ApiError, bool, getJson, int, nullableStr, postJson, putJson, record, seg, str } from './client'
import type { Json } from './client'
import { toRewardsSummary } from './creators'
import type { RewardsSummary } from './creators'
import type { MessageScheme } from '../wallet'

// Supporter credentials with ACTA and the exclusive content they unlock,
// served by backend/src/modules/rewards (the creator's settings, by
// backend/src/modules/creators). The platform issues the credential: the
// supporter signs nothing to receive it, only to read the content.

export type CredentialStatus = 'pending' | 'issued' | 'failed' | 'revoked'

const CREDENTIAL_STATUSES: readonly string[] = ['pending', 'issued', 'failed', 'revoked'] satisfies CredentialStatus[]

/** The ACTA credential of a supporter for a creator. Ids and hash are null until it is issued. */
export interface SupporterCredential {
  status: CredentialStatus
  vcId: string | null
  vault: string | null
  /** The issuing transaction, for the explorer link. */
  txHash: string | null
  issuedAt: Date | null
}

/** Where a wallet stands with a creator's Supporter credential. */
export interface SupporterStatus {
  /** Tips needed (the creator's current setting). */
  threshold: number
  /** Tips of at least one coffee (the creator's price) and at least 1 USDC this wallet gave the creator, as indexed by the backend. */
  tips: number
  eligible: boolean
  credential: SupporterCredential | null
}

/** What a supporter unlocks. Either may be empty; `url` is not checked here (services/supporter.ts does). */
export interface ExclusiveContent {
  text: string
  url: string | null
}

/** Body of `PUT /api/creators/{handle}/rewards`. */
export interface RewardsUpdate {
  threshold: number
  exclusiveText: string
  /** Empty, or an https:// URL. */
  exclusiveUrl: string
  /** Unix seconds when the owner signed. */
  ts: number
  /** How the message was signed; the backend verifies that scheme (SEP-53 when missing). */
  scheme: MessageScheme
  /** Base64 signature of the rewards message (services/supporter.ts) under `scheme`. */
  signature: string
}

/** Body of `POST /api/creators/{handle}/exclusive`. */
export interface ExclusiveRequest {
  wallet: string
  ts: number
  scheme: MessageScheme
  /** Base64 ed25519 signature of the access message (services/supporter.ts). */
  signature: string
}

function shapeError(field: string, expected: string): ApiError {
  return new ApiError(200, 'unexpected', `API response: "${field}" is not ${expected}`)
}

/** Unix seconds or an ISO 8601 string (the format is not pinned down yet), or null. */
function nullableTime(obj: Json, key: string): Date | null {
  const v = obj[key]
  if (v === null || v === undefined) return null
  const date = typeof v === 'number' && Number.isInteger(v) && v >= 0 ? new Date(v * 1000) : typeof v === 'string' ? new Date(v) : null
  if (!date || Number.isNaN(date.getTime())) throw shapeError(key, 'unix seconds or an ISO 8601 date')
  return date
}

function toCredential(value: unknown): SupporterCredential | null {
  if (value === null || value === undefined) return null
  const obj = record(value, 'credential')
  const status = str(obj, 'status')
  if (!CREDENTIAL_STATUSES.includes(status)) throw shapeError('status', `a credential status (${status})`)
  return {
    status: status as CredentialStatus,
    vcId: nullableStr(obj, 'vcId'),
    vault: nullableStr(obj, 'vault'),
    txHash: nullableStr(obj, 'txHash'),
    issuedAt: nullableTime(obj, 'issuedAt'),
  }
}

export function toSupporterStatus(body: unknown): SupporterStatus {
  const obj = record(body, 'supporter')
  const threshold = int(obj, 'threshold')
  if (threshold < 1) throw shapeError('threshold', 'at least 1')
  return {
    threshold,
    tips: int(obj, 'tips'),
    eligible: bool(obj, 'eligible'),
    credential: toCredential(obj.credential),
  }
}

export function toExclusiveContent(body: unknown): ExclusiveContent {
  const obj = record(body, 'exclusive')
  return { text: nullableStr(obj, 'text') ?? '', url: nullableStr(obj, 'url') }
}

/** `GET /api/creators/{handle}/supporter?wallet=G...` */
export async function fetchSupporterStatus(handle: string, wallet: string): Promise<SupporterStatus> {
  return toSupporterStatus(await getJson(`/api/creators/${seg(handle)}/supporter`, { wallet }))
}

/**
 * `POST /api/creators/{handle}/supporter`: asks the platform to issue the
 * credential (two transactions on-chain, it can take a while). Idempotent:
 * calling it again returns the credential already issued or retries a failed
 * one. Rejects with `ApiError` (`not_eligible`, `rewards_unavailable`,
 * `rate_limited`, `acta_error`, `chain_error`, ...).
 */
export async function claimSupporterCredential(handle: string, wallet: string): Promise<SupporterStatus> {
  return toSupporterStatus(await postJson(`/api/creators/${seg(handle)}/supporter`, { wallet }))
}

/**
 * `POST /api/creators/{handle}/exclusive`: the content, for a wallet with an
 * issued credential that signed the access message. Rejects with `ApiError`
 * (`no_credential`, `invalid_signature`, `stale_signature`, ...).
 */
export async function fetchExclusiveContent(handle: string, request: ExclusiveRequest): Promise<ExclusiveContent> {
  return toExclusiveContent(await postJson(`/api/creators/${seg(handle)}/exclusive`, request))
}

/**
 * `PUT /api/creators/{handle}/rewards`: saves the settings signed by the
 * owner. Rejects with `ApiError` (`invalid_rewards`, `invalid_signature`,
 * `stale_signature`, `creator_not_found`, `payload_too_large`).
 */
export async function putRewards(handle: string, update: RewardsUpdate): Promise<RewardsSummary> {
  return toSavedRewards(await putJson(`/api/creators/${seg(handle)}/rewards`, update))
}

/** The PUT's answer: unlike a creator read, both fields must be there (a backend without rewards has no such route). */
export function toSavedRewards(body: unknown): RewardsSummary {
  const obj = record(body, 'rewards')
  int(obj, 'supporterThreshold')
  bool(obj, 'hasExclusive')
  return toRewardsSummary(obj)
}
