import { useEffect, useId, useRef, useState } from 'react'
import { useI18n } from '../i18n'
import { isBackdropClick, isBackdropEvent } from '../lib/dialog'
import { useWallet } from '../wallet/useWallet'
import { ConnectOptions } from './ConnectOptions'
import { LogoMark } from './Logo'

/**
 * The nav's "Connect" button and the dialog it opens (Cavos email or Google,
 * or a browser wallet). A native modal <dialog>: focus stays inside, Escape
 * and a click on the backdrop close it. Mounted only while no wallet is
 * connected, so it goes away on its own once the sign-in lands.
 */
export function ConnectButton({ className }: { className: string }) {
  const { t } = useI18n()
  const { connecting } = useWallet()
  const [open, setOpen] = useState(false)
  const dialog = useRef<HTMLDialogElement>(null)
  const backdropDown = useRef(false)
  const titleId = useId()

  useEffect(() => {
    const d = dialog.current
    if (!d) return
    if (open && !d.open) d.showModal()
    else if (!open && d.open) d.close()
  }, [open])

  return (
    <>
      <button type="button" className={className} aria-haspopup="dialog" onClick={() => setOpen(true)} disabled={connecting}>
        {connecting ? t.nav.connecting : t.nav.connect}
      </button>
      <dialog
        ref={dialog}
        className="cdialog"
        aria-labelledby={titleId}
        onClose={() => {
          backdropDown.current = false
          setOpen(false)
        }}
        onPointerDown={(e) => {
          backdropDown.current = isBackdropEvent(e)
        }}
        onClick={(e) => {
          const startedOnBackdrop = backdropDown.current
          backdropDown.current = false
          if (startedOnBackdrop && isBackdropClick(e)) setOpen(false)
        }}
      >
        {open && (
          <div className="cdialog-box">
            <button type="button" className="cdialog-x" aria-label={t.connect.close} onClick={() => setOpen(false)}>
              <span aria-hidden="true">×</span>
            </button>
            <span className="cdialog-mark">
              <LogoMark size={36} />
            </span>
            <ConnectOptions titleId={titleId} onExtension={() => setOpen(false)} />
            <p className="cdialog-foot">{t.connect.poweredBy}</p>
          </div>
        )}
      </dialog>
    </>
  )
}
