import { describe, expect, it } from 'vitest'
import { clearPendingHeroSetup, savePendingHeroSetup, takePendingHeroSetup } from './heroSetup'

function memoryStorage() {
  const data = new Map<string, string>()
  return {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => {
      data.set(key, value)
    },
    removeItem: (key: string) => {
      data.delete(key)
    },
  }
}

describe('heroSetup persistence across OAuth redirect', () => {
  it('returns null when nothing was saved', () => {
    const store = memoryStorage()
    expect(takePendingHeroSetup(store)).toBeNull()
  })

  it('reads the saved handle once and clears it so later loads start compact', () => {
    const store = memoryStorage()
    savePendingHeroSetup('cafecito_demo', store)
    expect(takePendingHeroSetup(store)).toBe('cafecito_demo')
    expect(takePendingHeroSetup(store)).toBeNull()
  })

  it('clears a pending handle when cancelled or left via SPA navigation', () => {
    const store = memoryStorage()
    savePendingHeroSetup('cafecito_demo', store)
    clearPendingHeroSetup(store)
    expect(takePendingHeroSetup(store)).toBeNull()
  })

  it('handles unavailable or throwing storage without failing', () => {
    const broken = {
      getItem: () => {
        throw new Error('blocked')
      },
      setItem: () => {
        throw new Error('blocked')
      },
      removeItem: () => {
        throw new Error('blocked')
      },
    }
    expect(() => savePendingHeroSetup('cafecito_demo', broken)).not.toThrow()
    expect(takePendingHeroSetup(broken)).toBeNull()
    expect(() => clearPendingHeroSetup(broken)).not.toThrow()
    expect(takePendingHeroSetup(null)).toBeNull()
  })
})
