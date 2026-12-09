import { describe, expect, it } from 'vitest'
import { errorKey } from './contract'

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
