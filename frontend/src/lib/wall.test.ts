import { describe, expect, it } from 'vitest'
import type { Tip } from '../api/tips'
import { appendWallPage, firstWallPage, mergeNewestPage, withPendingTip } from './wall'

const tip = (id: string, txHash = `tx-${id}`): Tip => ({
  id,
  from: 'GFROM',
  amount: 10_000_000n,
  coffees: 1,
  message: '',
  at: new Date(0),
  txHash,
})

describe('firstWallPage', () => {
  it('keeps the tips and the next cursor', () => {
    expect(firstWallPage({ tips: [tip('3'), tip('2')], nextCursor: '2' })).toEqual({ tips: [tip('3'), tip('2')], cursor: '2' })
  })
})

describe('appendWallPage', () => {
  it('adds the older page below and moves the cursor', () => {
    const wall = { tips: [tip('3'), tip('2')], cursor: '2' }
    expect(appendWallPage(wall, { tips: [tip('1')], nextCursor: null })).toEqual({
      tips: [tip('3'), tip('2'), tip('1')],
      cursor: null,
    })
  })

  it('does not repeat a tip that is already shown', () => {
    const wall = { tips: [tip('3'), tip('2')], cursor: '2' }
    expect(appendWallPage(wall, { tips: [tip('2'), tip('1')], nextCursor: '1' }).tips.map((t) => t.id)).toEqual(['3', '2', '1'])
  })
})

describe('mergeNewestPage', () => {
  it('is the first page when nothing is loaded yet', () => {
    expect(mergeNewestPage(null, { tips: [tip('1')], nextCursor: null })).toEqual({ tips: [tip('1')], cursor: null })
  })

  it('puts new tips on top and keeps older pages and their cursor', () => {
    const wall = { tips: [tip('3'), tip('2')], cursor: '2' }
    expect(mergeNewestPage(wall, { tips: [tip('5'), tip('4'), tip('3')], nextCursor: '3' })).toEqual({
      tips: [tip('5'), tip('4'), tip('3'), tip('2')],
      cursor: '2',
    })
  })
})

describe('withPendingTip', () => {
  it('shows the tip just sent on top while it is not indexed', () => {
    const pending = tip('pending', 'tx-new')
    expect(withPendingTip([tip('1')], [pending]).map((t) => t.id)).toEqual(['pending', '1'])
  })

  it('drops it once the indexed tip with the same hash is there', () => {
    const pending = tip('pending', 'tx-new')
    expect(withPendingTip([tip('9', 'tx-new'), tip('1')], [pending]).map((t) => t.id)).toEqual(['9', '1'])
  })

  it('keeps every tip sent in a row, newest first, until each is indexed', () => {
    const first = tip('p1', 'tx-a')
    const second = tip('p2', 'tx-b')
    expect(withPendingTip([tip('1')], [second, first]).map((t) => t.id)).toEqual(['p2', 'p1', '1'])
    // Only the first one is indexed so far: the second stays on top of it.
    expect(withPendingTip([tip('9', 'tx-a'), tip('1')], [second, first]).map((t) => t.id)).toEqual(['p2', '9', '1'])
  })

  it('returns the tips as they are without a pending tip', () => {
    const tips = [tip('1')]
    expect(withPendingTip(tips, [])).toBe(tips)
  })

  it('returns the tips as they are once every pending tip is indexed', () => {
    const tips = [tip('9', 'tx-new'), tip('1')]
    expect(withPendingTip(tips, [tip('pending', 'tx-new')])).toBe(tips)
  })
})
