import { describe, expect, it } from 'vitest'
import type { SponsoredActions } from '../../wallet'
import { createSteps } from './steps'

const sponsored = {} as SponsoredActions
const ready = { exists: true, hasUsdc: true }

describe('createSteps', () => {
  it('starts at the wallet when nobody is connected', () => {
    const steps = createSteps(null, null)
    expect(steps.walletOk).toBe(false)
    expect(steps.states).toEqual({ wallet: 'now', account: 'todo', page: 'todo' })
  })

  it('lets a Cavos (sponsored) wallet through to the account step instead of blocking it', () => {
    const steps = createSteps({ sponsored }, null)
    expect(steps.walletOk).toBe(true)
    expect(steps.sponsored).toBe(true)
    expect(steps.states).toEqual({ wallet: 'done', account: 'now', page: 'todo' })
  })

  it('opens the form once the account exists and holds the USDC trustline, for any wallet kind', () => {
    for (const wallet of [{ sponsored }, {}]) {
      const steps = createSteps(wallet, ready)
      expect(steps.accountOk).toBe(true)
      expect(steps.states).toEqual({ wallet: 'done', account: 'done', page: 'now' })
    }
  })

  it('keeps asking for the trustline: the creator receives tips as USDC in this account', () => {
    expect(createSteps({}, { exists: true, hasUsdc: false }).accountOk).toBe(false)
    expect(createSteps({}, { exists: false, hasUsdc: false }).accountOk).toBe(false)
  })

  it('only a wallet with a relayer is sponsored', () => {
    expect(createSteps({}, ready).sponsored).toBe(false)
    expect(createSteps(null, null).sponsored).toBe(false)
  })
})
