import { describe, expect, it } from 'vitest'
import { isWalletRejection, sep53Signer, walletErrorText } from './types'
import type { MessageSigner, Wallet } from './types'

describe('isWalletRejection', () => {
  it.each(['User rejected the request', 'User declined access', 'Request cancelled', 'Permission denied', 'REJECTED'])(
    'reads "%s" as the person saying no',
    (text) => {
      expect(isWalletRejection(new Error(text))).toBe(true)
    },
  )

  it('reads the plain { code, message } objects Stellar Wallets Kit rejects with', () => {
    expect(isWalletRejection({ code: -4, message: 'The user rejected this request.' })).toBe(true)
    expect(isWalletRejection({ code: -1, message: 'Wallet is not installed' })).toBe(false)
  })

  it('does not read other failures as a rejection', () => {
    expect(isWalletRejection(new Error('Network error'))).toBe(false)
    expect(isWalletRejection('timeout')).toBe(false)
    expect(isWalletRejection(undefined)).toBe(false)
  })
})

describe('walletErrorText', () => {
  it('takes the message of an Error, of a message object, or the value as text', () => {
    expect(walletErrorText(new Error('boom'))).toBe('boom')
    expect(walletErrorText({ code: 1, message: 'kit says no' })).toBe('kit says no')
    expect(walletErrorText(42)).toBe('42')
  })
})

describe('sep53Signer', () => {
  const base: Wallet = { kind: 'extension', address: 'GABC', signTransaction: async (xdr) => xdr }
  const signer = (scheme: MessageSigner['scheme']): MessageSigner => ({ scheme, sign: async () => 'sig' })

  it('returns the signer only when it signs SEP-53', () => {
    const sep53 = signer('sep53')
    expect(sep53Signer({ ...base, messageSigner: sep53 })).toBe(sep53)
    expect(sep53Signer({ ...base, messageSigner: signer('cavos') })).toBeNull()
    expect(sep53Signer(base)).toBeNull()
  })
})
