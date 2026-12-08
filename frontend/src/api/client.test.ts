import { afterEach, describe, expect, it, vi } from 'vitest'
import { ApiError, getJson, postJson } from './client'

describe('backend error codes', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  function answer(status: number, body: unknown) {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(JSON.stringify(body), { status })))
  }

  it('reads rewards_paused (503) as a known code, with the backend message', async () => {
    answer(503, { error: 'rewards_paused', message: 'credentials are paused; try again later' })
    const err = await postJson('/api/creators/ana/supporter', { wallet: 'GX' }).catch((e: unknown) => e)
    expect(err).toBeInstanceOf(ApiError)
    expect((err as ApiError).code).toBe('rewards_paused')
    expect((err as ApiError).status).toBe(503)
    expect((err as ApiError).message).toBe('credentials are paused; try again later')
  })

  it('reads a code the backend does not document as unexpected, with the status kept', async () => {
    answer(503, { error: 'something_new', message: 'nope' })
    const err = await getJson('/api/creators/ana').catch((e: unknown) => e)
    expect((err as ApiError).code).toBe('unexpected')
    expect((err as ApiError).status).toBe(503)
  })
})
