import { API_URL } from '../config'

/** Error codes the backend returns in `{ "error": "<code>", "message": "<text>" }`. */
export type ApiErrorCode =
  | 'creator_not_found'
  | 'invalid_address'
  | 'invalid_cursor'
  | 'invalid_query'
  | 'invalid_profile'
  | 'invalid_signature'
  | 'stale_signature'
  | 'payload_too_large'
  | 'goals_unavailable'
  | 'goal_not_found'
  | 'transaction_not_found'
  | 'invalid_goal'
  | 'invalid_transaction'
  | 'goal_conflict'
  | 'trustless_work_error'
  | 'transaction_failed'
  | 'chain_error'
  | 'invalid_rewards'
  | 'invalid_wallet'
  | 'rewards_unavailable'
  | 'rewards_paused'
  | 'not_eligible'
  | 'no_credential'
  | 'acta_error'
  | 'rate_limited'
  | 'internal'

const KNOWN_CODES: readonly string[] = [
  'creator_not_found',
  'invalid_address',
  'invalid_cursor',
  'invalid_query',
  'invalid_profile',
  'invalid_signature',
  'stale_signature',
  'payload_too_large',
  'goals_unavailable',
  'goal_not_found',
  'transaction_not_found',
  'invalid_goal',
  'invalid_transaction',
  'goal_conflict',
  'trustless_work_error',
  'transaction_failed',
  'chain_error',
  'invalid_rewards',
  'invalid_wallet',
  'rewards_unavailable',
  'rewards_paused',
  'not_eligible',
  'no_credential',
  'acta_error',
  'rate_limited',
  'internal',
] satisfies ApiErrorCode[]

/**
 * A failed API call. `code` is the backend's code, or `unexpected` when the
 * response is not the documented error shape (proxy page, unknown code, ...).
 * Network failures are not wrapped: `fetch` rejects with its own error.
 */
export class ApiError extends Error {
  readonly status: number
  readonly code: ApiErrorCode | 'unexpected'

  constructor(status: number, code: ApiErrorCode | 'unexpected', message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
    this.code = code
  }
}

export function isNotFound(err: unknown): boolean {
  return err instanceof ApiError && err.code === 'creator_not_found'
}

/** GET `path` from the backend and return the parsed JSON body. */
export async function getJson(path: string, query?: Record<string, string | number | undefined>): Promise<unknown> {
  const url = new URL(`${API_URL}${path}`)
  for (const [key, value] of Object.entries(query ?? {})) {
    if (value !== undefined) url.searchParams.set(key, String(value))
  }
  return parseResponse(url, await fetch(url, { headers: { Accept: 'application/json' } }))
}

/** PUT `body` as JSON to `path` and return the parsed JSON body. */
export function putJson(path: string, body: unknown): Promise<unknown> {
  return sendJson('PUT', path, body)
}

/** POST `body` as JSON to `path` and return the parsed JSON body. */
export function postJson(path: string, body: unknown): Promise<unknown> {
  return sendJson('POST', path, body)
}

async function sendJson(method: 'PUT' | 'POST', path: string, body: unknown): Promise<unknown> {
  const url = new URL(`${API_URL}${path}`)
  const res = await fetch(url, {
    method,
    headers: { Accept: 'application/json', 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  })
  return parseResponse(url, res)
}

/** The JSON body of a success, or the backend's error as an `ApiError`. */
async function parseResponse(url: URL, res: Response): Promise<unknown> {
  const text = await res.text()
  let body: unknown
  try {
    body = text.length > 0 ? JSON.parse(text) : null
  } catch {
    throw new ApiError(res.status, 'unexpected', `${res.status} from ${url.pathname}: response is not JSON`)
  }

  if (res.ok) return body
  if (isRecord(body) && typeof body.error === 'string' && KNOWN_CODES.includes(body.error)) {
    const message = typeof body.message === 'string' ? body.message : body.error
    throw new ApiError(res.status, body.error as ApiErrorCode, message)
  }
  throw new ApiError(res.status, 'unexpected', `${res.status} from ${url.pathname}`)
}

/** Path segment, escaped. */
export const seg = (value: string) => encodeURIComponent(value)

// ------------------------------------------------------------------ decoding
// The API is ours but runs separately: check the shape instead of casting, so
// a mismatch fails here with the field name instead of deep in a component.

export type Json = Record<string, unknown>

function isRecord(value: unknown): value is Json {
  return typeof value === 'object' && value !== null && !Array.isArray(value)
}

function shapeError(field: string, expected: string): ApiError {
  return new ApiError(200, 'unexpected', `API response: "${field}" is not ${expected}`)
}

export function record(value: unknown, field: string): Json {
  if (!isRecord(value)) throw shapeError(field, 'an object')
  return value
}

export function str(obj: Json, key: string): string {
  const v = obj[key]
  if (typeof v !== 'string') throw shapeError(key, 'a string')
  return v
}

export function nullableStr(obj: Json, key: string): string | null {
  const v = obj[key]
  if (v === null || v === undefined) return null
  if (typeof v !== 'string') throw shapeError(key, 'a string or null')
  return v
}

export function bool(obj: Json, key: string): boolean {
  const v = obj[key]
  if (typeof v !== 'boolean') throw shapeError(key, 'a boolean')
  return v
}

/** u32 counters (tips, coffees, creators). */
export function int(obj: Json, key: string): number {
  const v = obj[key]
  if (typeof v !== 'number' || !Number.isInteger(v) || v < 0) throw shapeError(key, 'a non-negative integer')
  return v
}

/** Unix seconds (goal deadlines and times). */
export function unixDate(obj: Json, key: string): Date {
  return new Date(int(obj, key) * 1000)
}

/** i128 token amounts, sent as decimal strings. */
export function units(obj: Json, key: string): bigint {
  const v = str(obj, key)
  if (!/^-?\d+$/.test(v)) throw shapeError(key, 'a decimal integer string')
  return BigInt(v)
}

/** ISO 8601 timestamps. */
export function date(obj: Json, key: string): Date {
  const d = new Date(str(obj, key))
  if (Number.isNaN(d.getTime())) throw shapeError(key, 'an ISO 8601 date')
  return d
}

export function list(obj: Json, key: string): unknown[] {
  const v = obj[key]
  if (!Array.isArray(v)) throw shapeError(key, 'an array')
  return v
}
