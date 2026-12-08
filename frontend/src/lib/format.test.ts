import { describe, expect, it } from 'vitest'
import { USDC_UNIT } from '../config'
import { parseUsdc, toUnits, usdc } from './format'

describe('parseUsdc', () => {
  it('reads whole amounts and up to two decimals exactly', () => {
    expect(parseUsdc('3')).toBe(3n * USDC_UNIT)
    expect(parseUsdc('2.5')).toBe(25_000_000n)
    expect(parseUsdc('2.50')).toBe(25_000_000n)
    expect(parseUsdc('0.01')).toBe(100_000n)
    expect(parseUsdc('0')).toBe(0n)
  })

  it('takes a decimal comma and surrounding spaces', () => {
    expect(parseUsdc('2,5')).toBe(25_000_000n)
    expect(parseUsdc('  7.25 ')).toBe(72_500_000n)
  })

  it('has no float rounding on amounts a float would get wrong', () => {
    // 0.29 * 100 is 28.999999999999996 as a float.
    expect(parseUsdc('0.29')).toBe(2_900_000n)
    expect(parseUsdc('999999999999.99')).toBe(9_999_999_999_999_900_000n)
  })

  it('rejects anything that is not a plain amount with at most two decimals', () => {
    for (const text of ['', ' ', '1.234', '-1', '+1', '1e3', 'abc', '1.', '.5', '1.2.3', '1 000', '0x10', '1234567890123']) {
      expect(parseUsdc(text), text).toBeNull()
    }
  })
})

describe('usdc', () => {
  it('formats whole amounts without decimals', () => {
    expect(usdc(0n)).toBe('0')
    expect(usdc(3n * USDC_UNIT)).toBe('3')
  })

  it('formats up to two decimals, trimming trailing zeros', () => {
    expect(usdc(25_000_000n)).toBe('2.5')
    expect(usdc(100_000n)).toBe('0.01')
    expect(usdc(12_340_000n)).toBe('1.23')
  })

  it('cuts (does not round) beyond two decimals', () => {
    expect(usdc(19_999_999n)).toBe('1.99')
    // Sub-cent dust reads as 0.00: amounts in the app are whole cents.
    expect(usdc(1n)).toBe('0.00')
  })

  it('round-trips with parseUsdc', () => {
    for (const text of ['0.01', '1', '2.5', '10.99', '100000']) {
      expect(usdc(parseUsdc(text)!)).toBe(text)
    }
  })
})

describe('toUnits', () => {
  it('converts a number of whole cents to token units', () => {
    expect(toUnits(2.5)).toBe(25_000_000n)
    expect(toUnits(0.29)).toBe(2_900_000n)
  })
})
