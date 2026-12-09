import { describe, expect, it } from 'vitest'
import { USDC_UNIT } from '../config'
import { balanceUnits, money, parseUsdc, toUnits, usdc } from './format'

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

describe('money', () => {
  it('always shows two decimals', () => {
    expect(money(0n, 'en')).toBe('0.00')
    expect(money(3n * USDC_UNIT, 'en')).toBe('3.00')
    expect(money(25_000_000n, 'en')).toBe('2.50')
    expect(money(2_900_000n, 'en')).toBe('0.29')
  })

  it('uses the decimal comma and grouping of the language', () => {
    expect(money(3n * USDC_UNIT, 'es')).toBe('3,00')
    expect(money(25_000_000n, 'es')).toBe('2,50')
    expect(money(12_345n * USDC_UNIT, 'es')).toBe('12.345,00')
    expect(money(12_345_000_000n, 'en')).toBe('1,234.50')
  })

  it('cuts (does not round) beyond two decimals, like usdc', () => {
    expect(money(19_999_999n, 'en')).toBe('1.99')
    expect(money(1n, 'es')).toBe('0,00')
  })
})

describe('toUnits', () => {
  it('converts a number of whole cents to token units', () => {
    expect(toUnits(2.5)).toBe(25_000_000n)
    expect(toUnits(0.29)).toBe(2_900_000n)
  })
})

describe('balanceUnits', () => {
  it('reads a Horizon balance to token units exactly', () => {
    expect(balanceUnits('2.9960000')).toBe(29_960_000n)
    expect(balanceUnits('0.0000001')).toBe(1n)
    expect(balanceUnits('10000')).toBe(10_000n * USDC_UNIT)
    expect(balanceUnits('0.29')).toBe(2_900_000n)
  })

  it('shows a balance just under a whole amount cut, not rounded up', () => {
    expect(money(balanceUnits('2.9960000'), 'es')).toBe('2,99')
  })

  it('throws on text that is not a balance', () => {
    for (const bad of ['', '-1', '1.', '1.12345678', 'abc', '1e5']) expect(() => balanceUnits(bad)).toThrow()
  })
})
