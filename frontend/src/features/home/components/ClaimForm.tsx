import { useId, useRef, useState } from 'react'
import { useI18n } from '../../../i18n'
import { navigate } from '../../../lib/router'

export function ClaimForm() {
  const { t } = useI18n()
  const helpId = useId()
  const inputRef = useRef<HTMLInputElement>(null)
  const [handle, setHandle] = useState('')
  const clean = handle.toLowerCase().replace(/[^a-z0-9_]/g, '').slice(0, 24)
  return (
    <div className="claim-wrap">
      <form
        className="claim"
        onSubmit={(e) => {
          e.preventDefault()
          navigate(clean ? `/create?handle=${clean}` : '/create')
        }}
      >
        <div
          className="claim-field"
          onMouseDown={(e) => {
            if (e.target !== inputRef.current) {
              e.preventDefault()
              inputRef.current?.focus()
            }
          }}
        >
          <span className="pre" aria-hidden="true">
            <span className="pre-host">{window.location.host}</span>
            <span className="pre-slash">/</span>
          </span>
          <input
            ref={inputRef}
            value={clean}
            onChange={(e) => setHandle(e.target.value)}
            placeholder={t.claim.placeholder}
            aria-label={t.claim.label}
            aria-describedby={helpId}
            autoCapitalize="none"
            autoComplete="off"
            spellCheck={false}
          />
        </div>
        <button className="btn btn-primary" type="submit">
          {t.claim.cta}
        </button>
      </form>
      <p className="claim-help" id={helpId}>
        {t.claim.help}
      </p>
    </div>
  )
}