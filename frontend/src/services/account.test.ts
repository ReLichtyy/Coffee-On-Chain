import { Horizon, Keypair, NetworkError, NotFoundError } from '@stellar/stellar-sdk'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { USDC_CODE, USDC_ISSUER } from '../config'
import { loadAccount } from './account'

const address = Keypair.random().publicKey()

afterEach(() => {
  vi.restoreAllMocks()
})

describe('loadAccount', () => {
  it('reads a 404 from Horizon as an account that does not exist yet', async () => {
    vi.spyOn(Horizon.Server.prototype, 'loadAccount').mockRejectedValue(new NotFoundError('Not Found', { status: 404 }))
    await expect(loadAccount(address)).resolves.toEqual({ exists: false, hasUsdc: false, usdc: 0n, xlm: 0 })
  })

  it('reads the USDC balance to exact token units (no float rounding)', async () => {
    const balances = [
      { asset_type: 'native', balance: '9999.5000000' },
      { asset_type: 'credit_alphanum4', asset_code: USDC_CODE, asset_issuer: USDC_ISSUER, balance: '2.9960000' },
    ]
    vi.spyOn(Horizon.Server.prototype, 'loadAccount').mockResolvedValue({ balances } as unknown as Horizon.AccountResponse)
    await expect(loadAccount(address)).resolves.toEqual({ exists: true, hasUsdc: true, usdc: 29_960_000n, xlm: 9999.5 })
  })

  it('throws any other Horizon failure instead of reporting a missing account', async () => {
    const down = new NetworkError('Service Unavailable', { status: 503 })
    vi.spyOn(Horizon.Server.prototype, 'loadAccount').mockRejectedValue(down)
    await expect(loadAccount(address)).rejects.toBe(down)
  })

  it('throws a network failure that never reached Horizon', async () => {
    const offline = new TypeError('Failed to fetch')
    vi.spyOn(Horizon.Server.prototype, 'loadAccount').mockRejectedValue(offline)
    await expect(loadAccount(address)).rejects.toBe(offline)
  })
})
