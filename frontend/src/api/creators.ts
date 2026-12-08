import type { Creator } from 'coffee'
import { getJson, int, isNotFound, record, seg, str, units } from './client'
import type { Json } from './client'

// Creator reads, served by backend/src/modules/creators. A missing creator or
// handle (404 `creator_not_found`) resolves to `undefined`; any other failure
// rejects.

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

async function orUndefined<T>(read: Promise<T>): Promise<T | undefined> {
  try {
    return await read
  } catch (err) {
    if (isNotFound(err)) return undefined
    throw err
  }
}

/** `GET /api/creators/{handle}`: profile plus aggregated support. */
export function fetchCreator(handle: string): Promise<Creator | undefined> {
  return orUndefined(getJson(`/api/creators/${seg(handle)}`).then((b) => toCreator(record(b, 'creator'))))
}

/** `GET /api/owners/{owner}`: the creator registered by a wallet. */
export function fetchCreatorByOwner(owner: string): Promise<Creator | undefined> {
  return orUndefined(getJson(`/api/owners/${seg(owner)}`).then((b) => toCreator(record(b, 'creator'))))
}

/** `GET /api/handles/{handle}`: owner address of a handle. */
export function fetchHandleOwner(handle: string): Promise<string | undefined> {
  return orUndefined(getJson(`/api/handles/${seg(handle)}`).then((b) => str(record(b, 'handle'), 'owner')))
}