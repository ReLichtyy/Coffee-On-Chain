import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ApiError } from '../api/client'
import { putProfile } from '../api/creators'
import { SignMessageError } from '../wallet'
import type { MessageScheme, Wallet } from '../wallet'
import { CAVOS_DEVICE_ERROR, CavosKeyRotatedError } from '../wallet/cavos'
import {
  normalizeProfile,
  ProfileNeedsMessageSigningError,
  profileErrorKey,
  profileFieldProblem,
  profileMessage,
  updateProfile,
} from './profile'

vi.mock('../api/creators', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../api/creators')>()),
  putProfile: vi.fn(),
}))

function walletWith(scheme: MessageScheme | null, sign = vi.fn(async (_message: string) => 'c2ln')): Wallet {
  return {
    kind: scheme === 'cavos' ? 'cavos' : 'extension',
    address: 'GOWNER',
    signTransaction: async (xdr) => xdr,
    ...(scheme ? { messageSigner: { scheme, sign } } : {}),
  }
}

describe('updateProfile', () => {
  const put = vi.mocked(putProfile)
  const draft = { displayName: ' Ana ', bio: '', avatarUrl: '' }

  beforeEach(() => {
    put.mockReset()
  })

  it.each<MessageScheme>(['sep53', 'cavos'])('signs the profile message with the %s signer and sends that scheme', async (scheme) => {
    put.mockResolvedValue({} as Awaited<ReturnType<typeof putProfile>>)
    const sign = vi.fn(async (_message: string) => 'c2ln')
    const phases: string[] = []
    await updateProfile(walletWith(scheme, sign), 'ana', draft, (p) => phases.push(p))
    expect(phases).toEqual(['signing', 'saving'])
    const [handle, body] = put.mock.calls[0]
    expect(handle).toBe('ana')
    expect(body).toEqual({ displayName: 'Ana', bio: null, avatarUrl: null, timestamp: body.timestamp, scheme, signature: 'c2ln' })
    expect(sign).toHaveBeenCalledWith(profileMessage('ana', { displayName: 'Ana', bio: null, avatarUrl: null }, body.timestamp))
  })

  it('refuses a wallet that cannot sign messages before asking for anything', async () => {
    await expect(updateProfile(walletWith(null), 'ana', draft, () => {})).rejects.toBeInstanceOf(ProfileNeedsMessageSigningError)
    expect(put).not.toHaveBeenCalled()
  })

  it('does not save when the wallet fails to sign', async () => {
    const sign = vi.fn(async (_message: string) => {
      throw new CavosKeyRotatedError('rotated')
    })
    await expect(updateProfile(walletWith('cavos', sign), 'ana', draft, () => {})).rejects.toBeInstanceOf(CavosKeyRotatedError)
    expect(put).not.toHaveBeenCalled()
  })
})

describe('profileErrorKey', () => {
  it('tells a Cavos account that cannot sign apart from the rest, instead of "generic"', () => {
    expect(profileErrorKey(new CavosKeyRotatedError('rotated'))).toBe('cavosKeyRotated')
    expect(profileErrorKey(new Error(CAVOS_DEVICE_ERROR))).toBe('cavosDevice')
  })

  it('maps wallet and backend failures', () => {
    expect(profileErrorKey(new ProfileNeedsMessageSigningError())).toBe('needsBrowserWallet')
    expect(profileErrorKey(new SignMessageError('rejected', 'no'))).toBe('rejected')
    expect(profileErrorKey(new SignMessageError('failed', 'no'))).toBe('generic')
    expect(profileErrorKey(new ApiError(401, 'invalid_signature', 'x'))).toBe('signature')
    expect(profileErrorKey(new ApiError(401, 'stale_signature', 'x'))).toBe('stale')
    expect(profileErrorKey(new Error('boom'))).toBe('generic')
  })
})

describe('profileMessage', () => {
  it('builds the exact text the backend verifies', () => {
    const profile = { displayName: 'Ana', bio: 'Hola\nmundo', avatarUrl: 'https://x.example/a.png' }
    expect(profileMessage('ana', profile, 1765000000)).toBe(
      'CoffeeOnChain profile update\nhandle:ana\nname:Ana\navatar:https://x.example/a.png\nts:1765000000\nbio:Hola\nmundo',
    )
  })

  it('leaves empty fields empty after the colon, with no trailing newline', () => {
    const profile = { displayName: null, bio: null, avatarUrl: null }
    expect(profileMessage('ana', profile, 7)).toBe('CoffeeOnChain profile update\nhandle:ana\nname:\navatar:\nts:7\nbio:')
  })
})

describe('normalizeProfile', () => {
  it('trims every field and turns blank into null', () => {
    expect(normalizeProfile({ displayName: '  Ana ', bio: ' \n ', avatarUrl: '' })).toEqual({
      displayName: 'Ana',
      bio: null,
      avatarUrl: null,
    })
  })
})

describe('profileFieldProblem', () => {
  const ok = { displayName: 'Ana', bio: 'Line one\nLine two', avatarUrl: null }

  it('passes a plain profile with line breaks in the bio', () => {
    expect(profileFieldProblem(ok)).toBeNull()
  })

  it('rejects a name that looks like a handle or hides characters', () => {
    expect(profileFieldProblem({ ...ok, displayName: '@ana' })).toBe('nameAt')
    expect(profileFieldProblem({ ...ok, displayName: 'A​na' })).toBe('nameHidden')
  })

  it('rejects control and formatting characters in the bio, other than line breaks', () => {
    expect(profileFieldProblem({ ...ok, bio: 'tab\there' })).toBe('bioHidden')
    expect(profileFieldProblem({ ...ok, bio: 'bidi‮override' })).toBe('bioHidden')
  })
})
