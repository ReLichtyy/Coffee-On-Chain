import { afterEach, describe, expect, it } from 'vitest'
import { forgetClaimedHandleUnless, getClaimedHandle, rememberClaimedHandle, resolveOwnHandle } from './ownHandle'

const A = 'GAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA'
const B = 'GBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB'

describe('resolveOwnHandle', () => {
  it('is null without a wallet', () => {
    expect(resolveOwnHandle(null, { address: A, handle: 'ana' }, { address: A, handle: 'ana' })).toBeNull()
  })

  it('uses the handle just claimed while the lookup is empty or not back yet', () => {
    expect(resolveOwnHandle(A, null, { address: A, handle: 'ana' })).toBe('ana')
  })

  it('prefers the lookup once it returns a handle for this wallet', () => {
    expect(resolveOwnHandle(A, { address: A, handle: 'ana_draws' }, { address: A, handle: 'ana' })).toBe('ana_draws')
  })

  it('ignores a lookup or a claim that belongs to another wallet', () => {
    expect(resolveOwnHandle(A, { address: B, handle: 'bob' }, null)).toBeNull()
    expect(resolveOwnHandle(A, null, { address: B, handle: 'bob' })).toBeNull()
    expect(resolveOwnHandle(A, { address: B, handle: 'bob' }, { address: A, handle: 'ana' })).toBe('ana')
  })
})

describe('claimed handle store', () => {
  afterEach(() => forgetClaimedHandleUnless(null))

  it('keeps the claim while the same wallet stays connected', () => {
    rememberClaimedHandle(A, 'ana')
    forgetClaimedHandleUnless(A)
    expect(getClaimedHandle()).toEqual({ address: A, handle: 'ana' })
  })

  it('drops the claim when the wallet changes or disconnects', () => {
    rememberClaimedHandle(A, 'ana')
    forgetClaimedHandleUnless(B)
    expect(getClaimedHandle()).toBeNull()

    rememberClaimedHandle(A, 'ana')
    forgetClaimedHandleUnless(null)
    expect(getClaimedHandle()).toBeNull()
  })
})
