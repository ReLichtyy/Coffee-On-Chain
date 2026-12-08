import { afterEach, describe, expect, it, vi } from 'vitest'
import { ApiError } from './client'
import { DEFAULT_SUPPORTER_THRESHOLD, toRewardsSummary } from './creators'
import { fetchSupporterStatus, toExclusiveContent, toSavedRewards, toSupporterStatus } from './supporter'

describe('toRewardsSummary (creator read)', () => {
  it('reads both fields', () => {
    expect(toRewardsSummary({ supporterThreshold: 5, hasExclusive: true })).toEqual({ supporterThreshold: 5, hasExclusive: true })
  })

  it('reads a backend without rewards as the defaults', () => {
    expect(toRewardsSummary({})).toEqual({ supporterThreshold: DEFAULT_SUPPORTER_THRESHOLD, hasExclusive: false })
    expect(DEFAULT_SUPPORTER_THRESHOLD).toBe(3)
  })

  it('rejects fields that are there but wrong', () => {
    expect(() => toRewardsSummary({ supporterThreshold: 0 })).toThrow(ApiError)
    expect(() => toRewardsSummary({ supporterThreshold: '3' })).toThrow(ApiError)
    expect(() => toRewardsSummary({ hasExclusive: 'yes' })).toThrow(ApiError)
  })
})

describe('toSavedRewards (rewards PUT)', () => {
  it('needs both fields', () => {
    expect(toSavedRewards({ supporterThreshold: 2, hasExclusive: false })).toEqual({ supporterThreshold: 2, hasExclusive: false })
    expect(() => toSavedRewards({ hasExclusive: false })).toThrow(ApiError)
    expect(() => toSavedRewards({ supporterThreshold: 2 })).toThrow(ApiError)
  })
})

describe('toSupporterStatus', () => {
  it('reads a wallet without a credential', () => {
    expect(toSupporterStatus({ threshold: 3, tips: 1, eligible: false, credential: null })).toEqual({
      threshold: 3,
      tips: 1,
      eligible: false,
      credential: null,
    })
  })

  it('reads an issued credential, with the date as unix seconds or ISO 8601', () => {
    const issued = { status: 'issued', vcId: 'vc-1', vault: 'vault-1', txHash: 'ab'.repeat(32) }
    const fromUnix = toSupporterStatus({ threshold: 3, tips: 4, eligible: true, credential: { ...issued, issuedAt: 1765000000 } })
    expect(fromUnix.credential).toEqual({ ...issued, issuedAt: new Date(1765000000 * 1000) })
    const fromIso = toSupporterStatus({
      threshold: 3,
      tips: 4,
      eligible: true,
      credential: { ...issued, issuedAt: '2025-12-06T05:46:40Z' },
    })
    expect(fromIso.credential?.issuedAt?.getTime()).toBe(1765000000 * 1000)
  })

  it('reads a pending credential with no ids yet', () => {
    const status = toSupporterStatus({
      threshold: 3,
      tips: 3,
      eligible: true,
      credential: { status: 'pending', vcId: null, vault: null, txHash: null, issuedAt: null },
    })
    expect(status.credential).toEqual({ status: 'pending', vcId: null, vault: null, txHash: null, issuedAt: null })
  })

  it('rejects an unknown status or a malformed body', () => {
    expect(() => toSupporterStatus({ threshold: 3, tips: 0, eligible: false, credential: { status: 'lost' } })).toThrow(ApiError)
    expect(() => toSupporterStatus({ threshold: 0, tips: 0, eligible: false, credential: null })).toThrow(ApiError)
    expect(() => toSupporterStatus({ threshold: 3, tips: 0, eligible: 'no', credential: null })).toThrow(ApiError)
    expect(() =>
      toSupporterStatus({ threshold: 3, tips: 0, eligible: true, credential: { status: 'issued', issuedAt: 'not a date' } }),
    ).toThrow(ApiError)
    expect(() => toSupporterStatus(null)).toThrow(ApiError)
  })
})

describe('toExclusiveContent', () => {
  it('reads text and link, missing as empty', () => {
    expect(toExclusiveContent({ text: 'Hola', url: 'https://x.example' })).toEqual({ text: 'Hola', url: 'https://x.example' })
    expect(toExclusiveContent({ text: null, url: null })).toEqual({ text: '', url: null })
    expect(toExclusiveContent({})).toEqual({ text: '', url: null })
  })

  it('rejects fields of the wrong type', () => {
    expect(() => toExclusiveContent({ text: 1 })).toThrow(ApiError)
  })
})

describe('fetchSupporterStatus errors', () => {
  afterEach(() => {
    vi.unstubAllGlobals()
  })

  function answer(status: number, body: string) {
    vi.stubGlobal('fetch', vi.fn(async () => new Response(body, { status })))
  }

  it('reads invalid_wallet as a known code', async () => {
    answer(400, JSON.stringify({ error: 'invalid_wallet', message: 'wallet: not a Stellar account' }))
    const err = await fetchSupporterStatus('ana', 'GX').catch((e: unknown) => e)
    expect(err).toBeInstanceOf(ApiError)
    expect((err as ApiError).code).toBe('invalid_wallet')
  })

  it('reads a 404 without a body (no such route) as unexpected with the status kept', async () => {
    answer(404, '')
    const err = await fetchSupporterStatus('ana', 'GX').catch((e: unknown) => e)
    expect((err as ApiError).code).toBe('unexpected')
    expect((err as ApiError).status).toBe(404)
  })
})
