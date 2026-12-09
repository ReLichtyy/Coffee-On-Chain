import { rpc } from '@stellar/stellar-sdk'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { CONTRACT_ID } from '../config'
import type { Wallet } from '../wallet'
import { errorKey, registerCreator } from './contract'

const mocks = vi.hoisted(() => ({ register: vi.fn(), getTransaction: vi.fn() }))

// The contract bindings: `register` builds a transaction the wallet signs; the
// spec encodes and decodes what a sponsored call sends and gets back.
vi.mock('coffee', async (importOriginal) => ({
  ...(await importOriginal<typeof import('coffee')>()),
  Client: class {
    register = mocks.register
    spec = {
      funcArgsToScVals: (method: string, args: unknown) => [{ method, args }],
      funcResToNative: (_method: string, value: unknown) => ({ native: value }),
    }
  },
}))

vi.mock('@stellar/stellar-sdk', async (importOriginal) => {
  const actual = await importOriginal<typeof import('@stellar/stellar-sdk')>()
  return {
    ...actual,
    rpc: {
      ...actual.rpc,
      Server: class {
        getTransaction = mocks.getTransaction
      },
    },
  }
})

describe('errorKey', () => {
  it('reports an unreachable server, not a failed transaction', () => {
    expect(errorKey(new TypeError('Failed to fetch'))).toBe('unreachable')
    expect(errorKey(new TypeError('NetworkError when attempting to fetch resource.'))).toBe('unreachable')
    expect(errorKey(new TypeError('Load failed'), 'extension')).toBe('unreachable')
  })

  it('still maps contract errors by code', () => {
    expect(errorKey(new Error('HostError: Error(Contract, #2)'))).toBe('HandleTaken')
  })

  it('keeps other failures generic', () => {
    expect(errorKey(new TypeError('x is not a function'))).toBe('generic')
  })
})

describe('registerCreator', () => {
  beforeEach(() => {
    mocks.register.mockReset()
    mocks.getTransaction.mockReset()
  })

  const price = 30_000_000n
  const signTransaction = vi.fn(async (xdr: string) => xdr)
  const base = { address: 'GOWNER', signTransaction }

  function sponsoredWallet(invokeContract = vi.fn(async (_call: unknown) => 'txhash')): Wallet {
    return {
      ...base,
      kind: 'cavos',
      sponsored: { createAccount: vi.fn(), addTrustline: vi.fn(), invokeContract },
    }
  }

  it('has a sponsored wallet submit register through its relayer, with nothing to sign', async () => {
    mocks.getTransaction.mockResolvedValue({ status: rpc.Api.GetTransactionStatus.SUCCESS, returnValue: 'scval' })
    const invokeContract = vi.fn(async (_call: unknown) => 'txhash')
    const phases: string[] = []

    const { result, hash } = await registerCreator(sponsoredWallet(invokeContract), 'ana', price, (p) => phases.push(p))

    expect(invokeContract).toHaveBeenCalledTimes(1)
    expect(invokeContract).toHaveBeenCalledWith({
      contractId: CONTRACT_ID,
      method: 'register',
      args: [{ method: 'register', args: { owner: 'GOWNER', handle: 'ana', price } }],
    })
    expect(mocks.register).not.toHaveBeenCalled()
    expect(signTransaction).not.toHaveBeenCalled()
    expect(phases).toEqual(['preparing', 'sending'])
    expect(hash).toBe('txhash')
    expect(result).toEqual({ native: 'scval' })
  })

  it('counts a sponsored registration as done when its result cannot be read', async () => {
    mocks.getTransaction.mockRejectedValue(new Error('rpc down'))
    const error = vi.spyOn(console, 'error').mockImplementation(() => {})
    await expect(registerCreator(sponsoredWallet(), 'ana', price, () => {})).resolves.toEqual({ hash: 'txhash' })
    expect(error).toHaveBeenCalled()
    error.mockRestore()
  })

  it('fails a sponsored registration the network reports as failed', async () => {
    mocks.getTransaction.mockResolvedValue({ status: rpc.Api.GetTransactionStatus.FAILED })
    await expect(registerCreator(sponsoredWallet(), 'ana', price, () => {})).rejects.toThrow(/failed/)
  })

  it('signs and sends with the wallet when it has no relayer', async () => {
    const signAndSend = vi.fn(async () => ({ result: { handle: 'ana' }, sendTransactionResponse: { hash: 'h1' } }))
    mocks.register.mockResolvedValue({ signAndSend })
    const wallet: Wallet = { ...base, kind: 'extension' }

    const out = await registerCreator(wallet, 'ana', price, () => {})

    expect(mocks.register).toHaveBeenCalledWith({ owner: 'GOWNER', handle: 'ana', price })
    expect(signAndSend).toHaveBeenCalledTimes(1)
    expect(out).toEqual({ result: { handle: 'ana' }, hash: 'h1' })
  })
})
