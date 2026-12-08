import { describe, expect, it, vi } from 'vitest'
import type { CavosStellar } from '@cavos/kit/stellar'
import { bytesToBase64, CAVOS_DEVICE_ERROR, cavosMessageSigner, CavosKeyRotatedError } from './cavos'
import { SignMessageError } from './types'

const ADDRESS = 'GCAVOSACCOUNT'

type Signature = Awaited<ReturnType<CavosStellar['signMessage']>>

/** A CavosStellar that answers `signMessage` with `result` (or rejects with `failure`). */
function fakeStellar(result: Partial<Signature>, failure?: unknown): Pick<CavosStellar, 'address' | 'signMessage'> {
  return {
    address: ADDRESS,
    signMessage: vi.fn(async () => {
      if (failure !== undefined) throw failure
      return { signature: new Uint8Array(64).fill(7), publicKey: ADDRESS, curve: 'ed25519', ...result } as Signature
    }),
  }
}

async function signError(stellar: Pick<CavosStellar, 'address' | 'signMessage'>): Promise<unknown> {
  return cavosMessageSigner(stellar, () => {})
    .sign('hello')
    .catch((err: unknown) => err)
}

describe('bytesToBase64', () => {
  it('encodes standard base64 with padding', () => {
    expect(bytesToBase64(new Uint8Array([]))).toBe('')
    expect(bytesToBase64(new Uint8Array([0xff]))).toBe('/w==')
    expect(bytesToBase64(new Uint8Array([0xfb, 0xff, 0xbf]))).toBe('+/+/')
    expect(bytesToBase64(new TextEncoder().encode('Cavos'))).toBe('Q2F2b3M=')
  })
})

describe('cavosMessageSigner', () => {
  it('signs with the cavos scheme and returns the 64-byte signature in base64', async () => {
    const bytes = Uint8Array.from({ length: 64 }, (_, i) => i)
    const stellar = fakeStellar({ signature: bytes })
    const signer = cavosMessageSigner(stellar, () => {})
    expect(signer.scheme).toBe('cavos')
    const signature = await signer.sign('hello')
    expect(signature).toBe('AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4vMDEyMzQ1Njc4OTo7PD0+Pw==')
    expect(stellar.signMessage).toHaveBeenCalledWith('hello')
  })

  it('refuses a signature made with a control key that is not the account (rotated key)', async () => {
    const err = await signError(fakeStellar({ publicKey: 'GOTHERKEY' }))
    expect(err).toBeInstanceOf(CavosKeyRotatedError)
    expect(err).toBeInstanceOf(SignMessageError)
    expect((err as SignMessageError).reason).toBe('unsupported')
  })

  it('refuses a curve that is not ed25519', async () => {
    const err = await signError(fakeStellar({ curve: 'stark' as Signature['curve'] }))
    expect(err).toBeInstanceOf(SignMessageError)
    expect(err).not.toBeInstanceOf(CavosKeyRotatedError)
    expect((err as SignMessageError).reason).toBe('failed')
  })

  it.each([0, 63, 65])('refuses a signature of %i bytes', async (length) => {
    const err = await signError(fakeStellar({ signature: new Uint8Array(length) }))
    expect(err).toBeInstanceOf(SignMessageError)
    expect((err as SignMessageError).reason).toBe('failed')
  })

  it('maps a declined prompt to rejected and keeps the cause', async () => {
    const cause = new Error('User rejected the request')
    const err = await signError(fakeStellar({}, cause))
    expect((err as SignMessageError).reason).toBe('rejected')
    expect((err as SignMessageError).cause).toBe(cause)
  })

  it('does not sign on a device without the key', async () => {
    const stellar = fakeStellar({})
    const signer = cavosMessageSigner(stellar, () => {
      throw new Error(CAVOS_DEVICE_ERROR)
    })
    await expect(signer.sign('hello')).rejects.toThrow(CAVOS_DEVICE_ERROR)
    expect(stellar.signMessage).not.toHaveBeenCalled()
  })
})
