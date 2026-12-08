import { describe, expect, it } from 'vitest'
import type { DialogClickLike, DialogEventLike } from './dialog'
import { isBackdropClick, isBackdropEvent } from './dialog'

const BOX = { left: 200, right: 600, top: 80, bottom: 480 }

function dialogEvent(overrides: Partial<DialogEventLike> = {}): DialogEventLike {
  const dialog = { getBoundingClientRect: () => BOX }
  return {
    target: dialog,
    currentTarget: dialog,
    clientX: 50,
    clientY: 200,
    ...overrides,
  }
}

function dialogClick(overrides: Partial<DialogClickLike> = {}): DialogClickLike {
  return {
    ...dialogEvent(overrides),
    detail: overrides.detail ?? 1,
  }
}

describe('isBackdropEvent', () => {
  it('accepts pointerdown strictly outside each edge of the dialog rect', () => {
    expect(isBackdropEvent(dialogEvent({ clientX: 199, clientY: 200 }))).toBe(true)
    expect(isBackdropEvent(dialogEvent({ clientX: 601, clientY: 200 }))).toBe(true)
    expect(isBackdropEvent(dialogEvent({ clientX: 400, clientY: 79 }))).toBe(true)
    expect(isBackdropEvent(dialogEvent({ clientX: 400, clientY: 481 }))).toBe(true)
  })

  it('accepts pointerdown at viewport origin (0, 0) when outside the rect (PointerEvent detail is 0)', () => {
    expect(isBackdropEvent(dialogEvent({ clientX: 0, clientY: 0 }))).toBe(true)
  })

  it('rejects pointerdown inside the dialog, on its border, or on a child input', () => {
    expect(isBackdropEvent(dialogEvent({ clientX: 400, clientY: 240 }))).toBe(false)
    expect(isBackdropEvent(dialogEvent({ clientX: 598, clientY: 240 }))).toBe(false)
    expect(isBackdropEvent(dialogEvent({ clientX: BOX.left, clientY: 200 }))).toBe(false)
    expect(isBackdropEvent(dialogEvent({ target: {}, clientX: 50, clientY: 200 }))).toBe(false)
  })
})

describe('isBackdropClick', () => {
  it('accepts pointer clicks strictly outside each edge of the dialog rect', () => {
    expect(isBackdropClick(dialogClick({ clientX: 199, clientY: 200 }))).toBe(true)
    expect(isBackdropClick(dialogClick({ clientX: 601, clientY: 200 }))).toBe(true)
    expect(isBackdropClick(dialogClick({ clientX: 400, clientY: 79 }))).toBe(true)
    expect(isBackdropClick(dialogClick({ clientX: 400, clientY: 481 }))).toBe(true)
  })

  it('accepts a real pointer click at viewport origin (0, 0) when outside the rect', () => {
    expect(isBackdropClick(dialogClick({ clientX: 0, clientY: 0, detail: 1 }))).toBe(true)
  })

  it('accepts a touch-like backdrop tap with non-zero coordinates even when detail is 0', () => {
    expect(isBackdropClick(dialogClick({ clientX: 24, clientY: 24, detail: 0 }))).toBe(true)
  })

  it('rejects a click on the scrollbar or inside the dialog rect when target is the dialog', () => {
    expect(isBackdropClick(dialogClick({ clientX: 598, clientY: 240 }))).toBe(false)
    expect(isBackdropClick(dialogClick({ clientX: 400, clientY: 240 }))).toBe(false)
  })

  it('rejects clicks landing on the dialog border edges', () => {
    expect(isBackdropClick(dialogClick({ clientX: BOX.left, clientY: 200 }))).toBe(false)
    expect(isBackdropClick(dialogClick({ clientX: BOX.right, clientY: 200 }))).toBe(false)
    expect(isBackdropClick(dialogClick({ clientX: 400, clientY: BOX.top }))).toBe(false)
    expect(isBackdropClick(dialogClick({ clientX: 400, clientY: BOX.bottom }))).toBe(false)
  })

  it('rejects clicks targeting a child element inside the dialog', () => {
    expect(isBackdropClick(dialogClick({ target: {}, clientX: 50, clientY: 200 }))).toBe(false)
  })

  it('rejects keyboard or synthetic clicks with zero coordinates and zero detail', () => {
    expect(isBackdropClick(dialogClick({ clientX: 0, clientY: 0, detail: 0 }))).toBe(false)
  })

  it('distinguishes a pointerdown inside a child input dragged onto the backdrop from a genuine backdrop click', () => {
    const downInside = isBackdropEvent(dialogEvent({ target: {}, clientX: 300, clientY: 200 }))
    const upOutside = isBackdropClick(dialogClick({ clientX: 50, clientY: 200 }))
    expect(downInside).toBe(false)
    expect(upOutside).toBe(true)
    expect(downInside && upOutside).toBe(false)

    const downOutside = isBackdropEvent(dialogEvent({ clientX: 50, clientY: 200 }))
    expect(downOutside && upOutside).toBe(true)
  })
})
