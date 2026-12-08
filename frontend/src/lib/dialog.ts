export interface DialogEventLike {
  target: unknown
  currentTarget: { getBoundingClientRect(): Pick<DOMRectReadOnly, 'left' | 'right' | 'top' | 'bottom'> }
  clientX: number
  clientY: number
}

export interface DialogClickLike extends DialogEventLike {
  detail: number
}

/**
 * True when a pointer or mouse event targets the dialog itself at coordinates
 * strictly outside its bounding box (on `::backdrop`, not its border or scrollbar).
 */
export function isBackdropEvent(e: DialogEventLike): boolean {
  if (e.target !== e.currentTarget) return false
  const r = e.currentTarget.getBoundingClientRect()
  return e.clientX < r.left || e.clientX > r.right || e.clientY < r.top || e.clientY > r.bottom
}

/**
 * True only for a real pointer click that landed outside the dialog's box
 * (on `::backdrop`). Ignores clicks on the dialog's own border or scrollbar
 * when it overflows, and non-pointer clicks with zero coordinates and detail.
 */
export function isBackdropClick(e: DialogClickLike): boolean {
  if (e.detail === 0 && e.clientX === 0 && e.clientY === 0) return false
  return isBackdropEvent(e)
}
