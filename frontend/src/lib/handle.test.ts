import { describe, expect, it } from 'vitest'
import { HANDLE_RE, parseConfigHandle } from './handle'

describe('handle rule', () => {
  it('accepts 3 to 24 lowercase letters, digits or underscores', () => {
    expect(HANDLE_RE.test('ana_draws')).toBe(true)
    expect(HANDLE_RE.test('ab')).toBe(false)
    expect(HANDLE_RE.test('a'.repeat(25))).toBe(false)
    expect(HANDLE_RE.test('Ana')).toBe(false)
  })
})

describe('parseConfigHandle', () => {
  it('treats unset and blank as no handle', () => {
    expect(parseConfigHandle('VITE_DEMO_HANDLE', undefined)).toBeNull()
    expect(parseConfigHandle('VITE_DEMO_HANDLE', '')).toBeNull()
    expect(parseConfigHandle('VITE_DEMO_HANDLE', '   ')).toBeNull()
  })

  it('returns a valid handle, trimmed and without a leading @', () => {
    expect(parseConfigHandle('VITE_DEMO_HANDLE', ' ana_draws ')).toBe('ana_draws')
    expect(parseConfigHandle('VITE_DEMO_HANDLE', '@ana_draws')).toBe('ana_draws')
  })

  it('throws on a malformed handle, naming the variable', () => {
    expect(() => parseConfigHandle('VITE_DEMO_HANDLE', 'Ana Draws')).toThrow(/VITE_DEMO_HANDLE/)
    expect(() => parseConfigHandle('VITE_DEMO_HANDLE', 'ab')).toThrow(/VITE_DEMO_HANDLE/)
  })
})
