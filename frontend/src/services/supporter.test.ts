import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ApiError } from '../api/client'
import type { ApiErrorCode } from '../api/client'
import { fetchExclusiveContent, putRewards } from '../api/supporter'
import type { CredentialStatus, SupporterCredential, SupporterStatus } from '../api/supporter'
import { SignMessageError } from '../wallet'
import type { MessageScheme, Wallet } from '../wallet'
import { CAVOS_DEVICE_ERROR, CavosKeyRotatedError } from '../wallet/cavos'
import {
  afterTipRead,
  charCount,
  checkRewards,
  claimErrorAfterRead,
  exclusiveMessage,
  EXCLUSIVE_TEXT_MAX,
  EXCLUSIVE_URL_MAX,
  ExclusiveNeedsSignerError,
  isSupporterUnavailable,
  PENDING_POLL_ATTEMPTS,
  pendingPollDelay,
  readOwnExclusive,
  revealExclusive,
  RewardsFieldError,
  rewardsErrorKey,
  rewardsMessage,
  RewardsNeedsSignerError,
  safeHttpsUrl,
  supporterErrorKey,
  supporterProgress,
  TIP_REFRESH_ATTEMPTS,
  tipRefreshDelay,
  updateRewards,
  wouldDeleteExclusive,
} from './supporter'

vi.mock('../api/supporter', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../api/supporter')>()),
  fetchExclusiveContent: vi.fn(),
  putRewards: vi.fn(),
}))

const ADDRESS = 'GSUPPORTER'

function walletWith(scheme: MessageScheme | null, sign = vi.fn(async (_message: string) => 'c2ln')): Wallet {
  return {
    kind: scheme === 'cavos' ? 'cavos' : 'extension',
    address: ADDRESS,
    signTransaction: async (xdr) => xdr,
    ...(scheme ? { messageSigner: { scheme, sign } } : {}),
  }
}

describe('rewardsMessage', () => {
  it('builds the exact text the backend verifies, text last', () => {
    const settings = { threshold: 5, exclusiveText: 'Gracias!\nLink abajo', exclusiveUrl: 'https://x.example/vip' }
    expect(rewardsMessage('ana', settings, 1765000000)).toBe(
      'CoffeeOnChain rewards update\nhandle:ana\nthreshold:5\nurl:https://x.example/vip\nts:1765000000\ntext:Gracias!\nLink abajo',
    )
  })

  it('leaves empty fields empty after the colon', () => {
    expect(rewardsMessage('ana', { threshold: 3, exclusiveText: '', exclusiveUrl: '' }, 7)).toBe(
      'CoffeeOnChain rewards update\nhandle:ana\nthreshold:3\nurl:\nts:7\ntext:',
    )
  })
})

describe('exclusiveMessage', () => {
  it('builds the exact access text', () => {
    expect(exclusiveMessage('ana', 'GABC', 1765000000)).toBe('CoffeeOnChain exclusive access\nhandle:ana\nwallet:GABC\nts:1765000000')
  })
})

describe('checkRewards', () => {
  const draft = { threshold: '3', exclusiveText: '', exclusiveUrl: '' }

  it('trims the fields and reads the threshold', () => {
    expect(checkRewards({ threshold: ' 12 ', exclusiveText: '  Hola\nchau  ', exclusiveUrl: ' https://x.example/a ' })).toEqual({
      ok: true,
      settings: { threshold: 12, exclusiveText: 'Hola\nchau', exclusiveUrl: 'https://x.example/a' },
    })
  })

  it.each(['1', '1000'])('takes the threshold %s', (threshold) => {
    expect(checkRewards({ ...draft, threshold }).ok).toBe(true)
  })

  it.each(['0', '1001', '', '2.5', '-1', '1e2', 'abc', '10000'])('rejects the threshold "%s"', (threshold) => {
    expect(checkRewards({ ...draft, threshold })).toEqual({ ok: false, problem: 'threshold' })
  })

  it('counts characters as the backend does (code points)', () => {
    // 1000 emoji are 2000 UTF-16 units but 1000 characters.
    expect(checkRewards({ ...draft, exclusiveText: '😀'.repeat(EXCLUSIVE_TEXT_MAX) }).ok).toBe(true)
    expect(checkRewards({ ...draft, exclusiveText: 'a'.repeat(EXCLUSIVE_TEXT_MAX + 1) })).toEqual({ ok: false, problem: 'text' })
  })

  it('keeps line breaks in the text but rejects other control or invisible characters', () => {
    expect(checkRewards({ ...draft, exclusiveText: 'one\ntwo' }).ok).toBe(true)
    expect(checkRewards({ ...draft, exclusiveText: 'tab\there' })).toEqual({ ok: false, problem: 'textHidden' })
    expect(checkRewards({ ...draft, exclusiveText: 'zero​width' })).toEqual({ ok: false, problem: 'textHidden' })
  })

  it('takes an empty link or an https:// one within the limit', () => {
    expect(checkRewards({ ...draft, exclusiveUrl: '' }).ok).toBe(true)
    const longest = `https://x.example/${'a'.repeat(EXCLUSIVE_URL_MAX - 'https://x.example/'.length)}`
    expect(checkRewards({ ...draft, exclusiveUrl: longest }).ok).toBe(true)
    expect(checkRewards({ ...draft, exclusiveUrl: `${longest}a` })).toEqual({ ok: false, problem: 'url' })
  })

  it.each(['http://x.example', 'javascript:alert(1)', 'https://', 'https:///path', 'https://x.example/a b', 'x.example'])(
    'rejects the link "%s"',
    (exclusiveUrl) => {
      expect(checkRewards({ ...draft, exclusiveUrl })).toEqual({ ok: false, problem: 'url' })
    },
  )
})

describe('safeHttpsUrl', () => {
  it('keeps absolute https:// links', () => {
    expect(safeHttpsUrl('https://x.example/vip?a=1#b')).toBe('https://x.example/vip?a=1#b')
  })

  it.each([null, '', 'http://x.example', 'javascript:alert(1)', 'data:text/html,hi', 'HTTPS://x.example', '//x.example', 'https://x.example/\u0001'])(
    'drops %j',
    (url) => {
      expect(safeHttpsUrl(url)).toBeNull()
    },
  )
})

describe('supporterProgress', () => {
  it('counts tips up to the threshold', () => {
    expect(supporterProgress({ threshold: 3, tips: 0 })).toEqual({ counted: 0, pct: 0 })
    expect(supporterProgress({ threshold: 3, tips: 2 })).toEqual({ counted: 2, pct: 66 })
    expect(supporterProgress({ threshold: 3, tips: 7 })).toEqual({ counted: 3, pct: 100 })
  })
})

describe('updateRewards', () => {
  const put = vi.mocked(putRewards)

  beforeEach(() => {
    put.mockReset()
  })

  it('signs the canonical message with SEP-53 and sends what was signed', async () => {
    put.mockResolvedValue({ supporterThreshold: 4, hasExclusive: true })
    const sign = vi.fn(async (_message: string) => 'c2ln')
    const phases: string[] = []
    const saved = await updateRewards(
      walletWith('sep53', sign),
      'ana',
      { threshold: '4', exclusiveText: ' Hola ', exclusiveUrl: '' },
      (p) => phases.push(p),
    )
    expect(saved).toEqual({ supporterThreshold: 4, hasExclusive: true })
    expect(phases).toEqual(['signing', 'sending'])
    const body = put.mock.calls[0][1]
    expect(body).toMatchObject({ threshold: 4, exclusiveText: 'Hola', exclusiveUrl: '', scheme: 'sep53', signature: 'c2ln' })
    expect(sign).toHaveBeenCalledWith(rewardsMessage('ana', { threshold: 4, exclusiveText: 'Hola', exclusiveUrl: '' }, body.ts))
  })

  it('lets a Cavos wallet save and sends its scheme so the backend verifies the right one', async () => {
    put.mockResolvedValue({ supporterThreshold: 4, hasExclusive: false })
    const sign = vi.fn(async (_message: string) => 'Y2F2b3M=')
    await updateRewards(walletWith('cavos', sign), 'ana', { threshold: '4', exclusiveText: '', exclusiveUrl: '' }, () => {})
    const body = put.mock.calls[0][1]
    expect(body).toMatchObject({ threshold: 4, scheme: 'cavos', signature: 'Y2F2b3M=' })
    expect(sign).toHaveBeenCalledWith(rewardsMessage('ana', { threshold: 4, exclusiveText: '', exclusiveUrl: '' }, body.ts))
  })

  it('refuses a wallet that cannot sign messages before asking for anything', async () => {
    await expect(updateRewards(walletWith(null), 'ana', { threshold: '3', exclusiveText: '', exclusiveUrl: '' }, () => {})).rejects.toBeInstanceOf(
      RewardsNeedsSignerError,
    )
    expect(put).not.toHaveBeenCalled()
  })

  it('refuses a broken field before asking for a signature', async () => {
    const sign = vi.fn(async (_message: string) => 'c2ln')
    const err = await updateRewards(walletWith('sep53', sign), 'ana', { threshold: '0', exclusiveText: '', exclusiveUrl: '' }, () => {}).catch(
      (e: unknown) => e,
    )
    expect(err).toBeInstanceOf(RewardsFieldError)
    expect((err as RewardsFieldError).problem).toBe('threshold')
    expect(sign).not.toHaveBeenCalled()
  })
})

describe('revealExclusive', () => {
  const fetchContent = vi.mocked(fetchExclusiveContent)

  beforeEach(() => {
    fetchContent.mockReset()
  })

  it.each<MessageScheme>(['sep53', 'cavos'])('signs the access message with the %s scheme and sends it', async (scheme) => {
    fetchContent.mockResolvedValue({ text: 'Hola', url: 'https://x.example/vip' })
    const sign = vi.fn(async (_message: string) => 'c2ln')
    const content = await revealExclusive(walletWith(scheme, sign), 'ana', () => {})
    expect(content).toEqual({ text: 'Hola', url: 'https://x.example/vip' })
    const [handle, request] = fetchContent.mock.calls[0]
    expect(handle).toBe('ana')
    expect(request).toEqual({ wallet: ADDRESS, ts: request.ts, scheme, signature: 'c2ln' })
    expect(sign).toHaveBeenCalledWith(exclusiveMessage('ana', ADDRESS, request.ts))
  })

  it('drops a link that is not https:// and keeps the text, without logging the private link', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => {})
    fetchContent.mockResolvedValue({ text: 'Hola', url: 'javascript:alert(1)' })
    await expect(revealExclusive(walletWith('sep53'), 'ana', () => {})).resolves.toEqual({ text: 'Hola', url: null })
    expect(warn).toHaveBeenCalled()
    expect(JSON.stringify(warn.mock.calls)).not.toContain('javascript:alert(1)')
    warn.mockRestore()
  })

  it('treats an empty link as none', async () => {
    fetchContent.mockResolvedValue({ text: '', url: '' })
    await expect(revealExclusive(walletWith('sep53'), 'ana', () => {})).resolves.toEqual({ text: '', url: null })
  })

  it('refuses a wallet that cannot sign messages', async () => {
    await expect(revealExclusive(walletWith(null), 'ana', () => {})).rejects.toBeInstanceOf(ExclusiveNeedsSignerError)
    expect(fetchContent).not.toHaveBeenCalled()
  })
})

describe('readOwnExclusive', () => {
  const fetchContent = vi.mocked(fetchExclusiveContent)

  beforeEach(() => {
    fetchContent.mockReset()
  })

  it('signs the access message with SEP-53 as the owner and returns the stored fields as the form holds them', async () => {
    fetchContent.mockResolvedValue({ text: 'Gracias!\nCódigo: X', url: 'https://x.example/vip' })
    const sign = vi.fn(async (_message: string) => 'c2ln')
    const phases: string[] = []
    const current = await readOwnExclusive(walletWith('sep53', sign), 'ana', (p) => phases.push(p))
    expect(current).toEqual({ exclusiveText: 'Gracias!\nCódigo: X', exclusiveUrl: 'https://x.example/vip' })
    expect(phases).toEqual(['signing', 'sending'])
    const [handle, request] = fetchContent.mock.calls[0]
    expect(handle).toBe('ana')
    expect(request).toEqual({ wallet: ADDRESS, ts: request.ts, scheme: 'sep53', signature: 'c2ln' })
    expect(sign).toHaveBeenCalledWith(exclusiveMessage('ana', ADDRESS, request.ts))
  })

  it('reads a missing link as an empty field', async () => {
    fetchContent.mockResolvedValue({ text: 'Hola', url: null })
    await expect(readOwnExclusive(walletWith('sep53'), 'ana', () => {})).resolves.toEqual({ exclusiveText: 'Hola', exclusiveUrl: '' })
  })

  it('reads as a Cavos owner too, telling the backend which scheme signed', async () => {
    fetchContent.mockResolvedValue({ text: 'Hola', url: null })
    const sign = vi.fn(async (_message: string) => 'Y2F2b3M=')
    await expect(readOwnExclusive(walletWith('cavos', sign), 'ana', () => {})).resolves.toEqual({ exclusiveText: 'Hola', exclusiveUrl: '' })
    const [, request] = fetchContent.mock.calls[0]
    expect(request).toEqual({ wallet: ADDRESS, ts: request.ts, scheme: 'cavos', signature: 'Y2F2b3M=' })
  })

  it('refuses a wallet that cannot sign messages before asking for anything', async () => {
    await expect(readOwnExclusive(walletWith(null), 'ana', () => {})).rejects.toBeInstanceOf(RewardsNeedsSignerError)
    expect(fetchContent).not.toHaveBeenCalled()
  })

  it('passes the backend failure on', async () => {
    fetchContent.mockRejectedValue(new ApiError(403, 'no_credential', 'x'))
    await expect(readOwnExclusive(walletWith('sep53'), 'ana', () => {})).rejects.toBeInstanceOf(ApiError)
  })
})

describe('wouldDeleteExclusive', () => {
  const draft = { threshold: '3', exclusiveText: '', exclusiveUrl: '' }

  it('with the saved content loaded, is true only when both fields are empty (blank counts as empty)', () => {
    expect(wouldDeleteExclusive(true, draft, true)).toBe(true)
    expect(wouldDeleteExclusive(true, { ...draft, exclusiveText: '  \n ', exclusiveUrl: ' ' }, true)).toBe(true)
    expect(wouldDeleteExclusive(true, { ...draft, exclusiveText: 'Hola' }, true)).toBe(false)
    expect(wouldDeleteExclusive(true, { ...draft, exclusiveUrl: 'https://x.example' }, true)).toBe(false)
    expect(wouldDeleteExclusive(false, draft, true)).toBe(false)
  })

  it('without it (the read failed), is true when either field is empty: a save replaces both', () => {
    expect(wouldDeleteExclusive(true, { ...draft, exclusiveText: 'Hola' }, false)).toBe(true)
    expect(wouldDeleteExclusive(true, { ...draft, exclusiveUrl: 'https://x.example' }, false)).toBe(true)
    expect(wouldDeleteExclusive(true, draft, false)).toBe(true)
    expect(wouldDeleteExclusive(true, { ...draft, exclusiveText: 'Hola', exclusiveUrl: 'https://x.example' }, false)).toBe(false)
    expect(wouldDeleteExclusive(false, { ...draft, exclusiveText: 'Hola' }, false)).toBe(false)
  })
})

describe('claimErrorAfterRead', () => {
  const credential = (status: CredentialStatus): SupporterCredential => ({ status, vcId: null, vault: null, txHash: null, issuedAt: null })
  const status = (c: SupporterCredential | null): SupporterStatus => ({ threshold: 3, tips: 3, eligible: true, credential: c })

  it('drops a chain error while the credential reads pending (sent, not confirmed yet)', () => {
    expect(claimErrorAfterRead('chain', status(credential('pending')))).toBeNull()
  })

  it('keeps it otherwise, and keeps every other error', () => {
    expect(claimErrorAfterRead('chain', status(credential('failed')))).toBe('chain')
    expect(claimErrorAfterRead('chain', status(null))).toBe('chain')
    expect(claimErrorAfterRead('chain', null)).toBe('chain')
    expect(claimErrorAfterRead('acta', status(credential('pending')))).toBe('acta')
  })
})

describe('tipRefreshDelay', () => {
  it('re-reads a few seconds apart, a bounded number of times', () => {
    expect(tipRefreshDelay(0)).toBe(3_000)
    expect(tipRefreshDelay(TIP_REFRESH_ATTEMPTS - 1)).toBe(3_000)
    expect(tipRefreshDelay(TIP_REFRESH_ATTEMPTS)).toBeNull()
    expect(tipRefreshDelay(-1)).toBeNull()
  })
})

describe('afterTipRead', () => {
  it('stops once the count differs from the one shown when the tip went through', () => {
    expect(afterTipRead(0, 2, { tips: 3 })).toEqual({ baseline: 2, delay: null })
    expect(afterTipRead(0, 2, { tips: 2 })).toEqual({ baseline: 2, delay: 3_000 })
    expect(afterTipRead(0, 2, null)).toEqual({ baseline: 2, delay: 3_000 })
  })

  it('still re-reads when no count was shown yet, taking the first read as the baseline', () => {
    const first = afterTipRead(0, null, { tips: 2 })
    expect(first).toEqual({ baseline: 2, delay: 3_000 })
    expect(afterTipRead(1, first.baseline, { tips: 3 })).toEqual({ baseline: 2, delay: null })
    expect(afterTipRead(0, null, null)).toEqual({ baseline: null, delay: 3_000 })
  })

  it('stops when the tries run out', () => {
    expect(afterTipRead(TIP_REFRESH_ATTEMPTS, 2, { tips: 2 })).toEqual({ baseline: 2, delay: null })
    expect(afterTipRead(TIP_REFRESH_ATTEMPTS, null, null)).toEqual({ baseline: null, delay: null })
  })
})

describe('charCount', () => {
  it('counts code points like the backend, not UTF-16 units', () => {
    expect(charCount('')).toBe(0)
    expect(charCount('hola')).toBe(4)
    expect(charCount('😀😀')).toBe(2)
    expect('😀😀'.length).toBe(4)
  })
})

describe('pendingPollDelay', () => {
  it('backs off from 5 s, doubling, capped at a minute', () => {
    expect([0, 1, 2, 3, 4, 5].map(pendingPollDelay)).toEqual([5_000, 10_000, 20_000, 40_000, 60_000, 60_000])
  })

  it('stops after the last attempt', () => {
    expect(pendingPollDelay(PENDING_POLL_ATTEMPTS - 1)).toBe(60_000)
    expect(pendingPollDelay(PENDING_POLL_ATTEMPTS)).toBeNull()
    expect(pendingPollDelay(-1)).toBeNull()
  })
})

describe('isSupporterUnavailable', () => {
  it('is true when credentials are off or the route is missing or unavailable behind a proxy', () => {
    expect(isSupporterUnavailable(new ApiError(503, 'rewards_unavailable', 'x'))).toBe(true)
    expect(isSupporterUnavailable(new ApiError(404, 'unexpected', '404 from /api/creators/ana/supporter: response is not JSON'))).toBe(true)
    expect(isSupporterUnavailable(new ApiError(503, 'unexpected', '503 from /api/creators/ana/supporter'))).toBe(true)
  })

  it('is false for real errors', () => {
    expect(isSupporterUnavailable(new ApiError(404, 'creator_not_found', 'x'))).toBe(false)
    expect(isSupporterUnavailable(new ApiError(500, 'unexpected', 'x'))).toBe(false)
    expect(isSupporterUnavailable(new ApiError(502, 'acta_error', 'x'))).toBe(false)
    // Paused (a daily cap or the issuer's balance) passes on its own: the progress stays visible.
    expect(isSupporterUnavailable(new ApiError(503, 'rewards_paused', 'x'))).toBe(false)
    expect(isSupporterUnavailable(new TypeError('Failed to fetch'))).toBe(false)
  })
})

describe('supporterErrorKey', () => {
  const api = (code: ApiErrorCode, status = 400) => new ApiError(status, code, code)

  it.each<[ApiErrorCode, string]>([
    ['rewards_unavailable', 'unavailable'],
    ['rewards_paused', 'paused'],
    ['not_eligible', 'notEligible'],
    ['no_credential', 'noCredential'],
    ['rate_limited', 'rateLimited'],
    ['acta_error', 'acta'],
    ['chain_error', 'chain'],
    ['invalid_signature', 'signature'],
    ['stale_signature', 'stale'],
    ['creator_not_found', 'missing'],
    ['invalid_wallet', 'invalidWallet'],
    ['internal', 'generic'],
  ])('maps %s to %s', (code, key) => {
    expect(supporterErrorKey(api(code))).toBe(key)
  })

  it('maps a missing supporter route (404 or 503 without our error shape) to unavailable', () => {
    expect(supporterErrorKey(new ApiError(404, 'unexpected', 'x'))).toBe('unavailable')
    expect(supporterErrorKey(new ApiError(503, 'unexpected', 'x'))).toBe('unavailable')
    expect(supporterErrorKey(new ApiError(500, 'unexpected', 'x'))).toBe('generic')
  })

  it('maps wallet failures', () => {
    expect(supporterErrorKey(new SignMessageError('rejected', 'no'))).toBe('rejected')
    expect(supporterErrorKey(new SignMessageError('unsupported', 'no'))).toBe('unsupported')
    expect(supporterErrorKey(new SignMessageError('failed', 'no'))).toBe('generic')
    expect(supporterErrorKey(new ExclusiveNeedsSignerError())).toBe('unsupported')
    expect(supporterErrorKey(new CavosKeyRotatedError('rotated'))).toBe('cavosKeyRotated')
    expect(supporterErrorKey(new Error(CAVOS_DEVICE_ERROR))).toBe('cavosDevice')
    expect(supporterErrorKey(new TypeError('Failed to fetch'))).toBe('generic')
  })
})

describe('rewardsErrorKey', () => {
  it('maps field, wallet and backend failures', () => {
    expect(rewardsErrorKey(new RewardsNeedsSignerError())).toBe('needsBrowserWallet')
    expect(rewardsErrorKey(new RewardsFieldError('url'))).toBe('url')
    expect(rewardsErrorKey(new RewardsFieldError('textHidden'))).toBe('textHidden')
    expect(rewardsErrorKey(new SignMessageError('wrongAccount', 'no'))).toBe('wrongAccount')
    expect(rewardsErrorKey(new CavosKeyRotatedError('rotated'))).toBe('cavosKeyRotated')
    expect(rewardsErrorKey(new Error(CAVOS_DEVICE_ERROR))).toBe('cavosDevice')
    expect(rewardsErrorKey(new ApiError(400, 'invalid_rewards', 'x'))).toBe('invalid')
    expect(rewardsErrorKey(new ApiError(413, 'payload_too_large', 'x'))).toBe('invalid')
    expect(rewardsErrorKey(new ApiError(401, 'invalid_signature', 'x'))).toBe('signature')
    expect(rewardsErrorKey(new ApiError(400, 'stale_signature', 'x'))).toBe('stale')
    expect(rewardsErrorKey(new ApiError(404, 'creator_not_found', 'x'))).toBe('missing')
    expect(rewardsErrorKey(new Error('boom'))).toBe('generic')
  })
})
