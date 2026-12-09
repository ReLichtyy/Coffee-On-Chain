import { useId, useState } from 'react'
import { useI18n } from '../../../i18n'
import { navigate } from '../../../lib/router'

export function ClaimForm() {
  const { t } = useI18n()
  const helpId = useId()
  const [handle, setHandle] = useState('')
  const clean = handle.toLowerCase().replace(/[^a-z0-9_]/g, '').slice(0, 24)
  return (
    <>
      <form
        className="claim"
        onSubmit={(e) => {
          e.preventDefault()
          navigate(clean ? `/create?handle=${clean}` : '/create')
        }}
      >
        <span className="pre" aria-hidden="true">
          {window.location.host}/
        </span>
        <input
          value={clean}
          onChange={(e) => setHandle(e.target.value)}
          placeholder={t.claim.placeholder}
          aria-label={t.claim.label}
          aria-describedby={helpId}
          autoCapitalize="none"
          autoComplete="off"
          spellCheck={false}
        />
        <button className="btn btn-primary" type="submit">
          {t.claim.cta}
        </button>
      </form>
      <p className="claim-help" id={helpId}>
        {t.claim.help}
      </p>
    </>
  )
}