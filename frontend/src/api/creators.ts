import type { Creator } from 'coffee'
import { ApiError, bool, getJson, int, isNotFound, nullableStr, putJson, record, seg, str, units } from './client'
import type { Json } from './client'
import type { MessageScheme } from '../wallet'

// Creator reads and the signed profile edit, served by
// backend/src/modules/creators. A missing creator or handle (404
// `creator_not_found`) resolves to `undefined` on reads; any other failure
// rejects.

/** Off-chain profile (docs/decisiones/0010). `null` fields were left empty. */
export interface Profile {
  displayName: string | null
  bio: string | null
  avatarUrl: string | null
}

/**
 * Supporter rewards settings (ACTA credential). Public: the exclusive text and
 * link themselves only reach supporters with a credential (api/supporter.ts).
 */
export interface RewardsSummary {
  /** Tips a wallet needs to give the creator to claim the Supporter credential. */
  supporterThreshold: number
  /** Whether the creator saved exclusive content for supporters. */
  hasExclusive: boolean
}

/** What the backend applies while a creator never set rewards (and what a backend without rewards implies). */
export const DEFAULT_SUPPORTER_THRESHOLD = 3

/** A creator as `GET /api/creators/{handle}` returns it: on-chain data, the profile and the rewards settings. */
export interface CreatorWithProfile {
  creator: Creator
  profile: Profile
  rewards: RewardsSummary
}

/** Body of `PUT /api/creators/{handle}/profile`. */
export interface ProfileUpdate extends Profile {
  /** Unix seconds when the owner signed. */
  timestamp: number
  /** How the message was signed; the backend verifies that scheme (SEP-53 when missing). */
  scheme: MessageScheme
  /** Base64 signature of the profile message (services/profile.ts) under `scheme`. */
  signature: string
}

function toCreator(obj: Json): Creator {
  return {
    owner: str(obj, 'owner'),
    handle: str(obj, 'handle'),
    price: units(obj, 'price'),
    tips: int(obj, 'tips'),
    coffees: int(obj, 'coffees'),
    total: units(obj, 'total'),
  }
}

function toProfile(obj: Json): Profile {
  return {
    displayName: nullableStr(obj, 'displayName'),
    bio: nullableStr(obj, 'bio'),
    avatarUrl: nullableStr(obj, 'avatarUrl'),
  }
}

/**
 * `supporterThreshold` and `hasExclusive`, from a creator or from the rewards
 * PUT. A backend from before rewards sends neither: that reads as the
 * defaults. A field that is there must be valid.
 */
export function toRewardsSummary(obj: Json): RewardsSummary {
  const supporterThreshold = obj.supporterThreshold === undefined ? DEFAULT_SUPPORTER_THRESHOLD : int(obj, 'supporterThreshold')
  if (supporterThreshold < 1) throw new ApiError(200, 'unexpected', 'API response: "supporterThreshold" is not at least 1')
  const hasExclusive = obj.hasExclusive === undefined ? false : bool(obj, 'hasExclusive')
  return { supporterThreshold, hasExclusive }
}

function toCreatorWithProfile(body: unknown): CreatorWithProfile {
  const obj = record(body, 'creator')
  return { creator: toCreator(obj), profile: toProfile(obj), rewards: toRewardsSummary(obj) }
}

async function orUndefined<T>(read: Promise<T>): Promise<T | undefined> {
  try {
    return await read
  } catch (err) {
    if (isNotFound(err)) return undefined
    throw err
  }
}

/** `GET /api/creators/{handle}`: creator, aggregated support and off-chain profile. */
export function fetchCreator(handle: string): Promise<CreatorWithProfile | undefined> {
  return orUndefined(getJson(`/api/creators/${seg(handle)}`).then(toCreatorWithProfile))
}

/**
 * `PUT /api/creators/{handle}/profile`: saves the profile signed by the owner
 * and returns the creator with it. Rejects with `ApiError` (`invalid_profile`,
 * `invalid_signature`, `stale_signature`, `creator_not_found`, ...).
 */
export async function putProfile(handle: string, update: ProfileUpdate): Promise<CreatorWithProfile> {
  return toCreatorWithProfile(await putJson(`/api/creators/${seg(handle)}/profile`, update))
}

/** `GET /api/owners/{owner}`: the creator registered by a wallet. */
export function fetchCreatorByOwner(owner: string): Promise<Creator | undefined> {
  return orUndefined(getJson(`/api/owners/${seg(owner)}`).then((b) => toCreator(record(b, 'creator'))))
}

/** `GET /api/handles/{handle}`: owner address of a handle. */
export function fetchHandleOwner(handle: string): Promise<string | undefined> {
  return orUndefined(getJson(`/api/handles/${seg(handle)}`).then((b) => str(record(b, 'handle'), 'owner')))
}