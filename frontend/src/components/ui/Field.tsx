import { useId } from 'react'
import type { ReactNode } from 'react'

/** Props the field hands its control: spread them on the input or textarea. */
export type FieldControlProps = {
  id: string
  'aria-invalid': true | undefined
  'aria-describedby': string | undefined
}

/**
 * A form field (`.field` in styles.css): label, control, the field's own error
 * right under the control, then its help. While `error` is set the control is
 * marked invalid (red border, aria-invalid) and described by the error.
 *
 *   <Field label="Title" help="0/60" error={problem === 'title' && 'Write a title.'}>
 *     {(control) => <input {...control} value={title} onChange={...} />}
 *   </Field>
 */
export function Field({
  label,
  help,
  helpClassName = 'muted',
  error,
  className,
  children,
}: {
  label: ReactNode
  help?: ReactNode
  helpClassName?: string
  /** The field's problem; anything falsy means it is valid. */
  error?: ReactNode
  className?: string
  children: (control: FieldControlProps) => ReactNode
}) {
  const id = useId()
  const helpId = help ? `${id}-help` : undefined
  const errorId = error ? `${id}-error` : undefined
  const describedBy = [errorId, helpId].filter(Boolean).join(' ') || undefined
  return (
    <div className={['field', error && 'field--invalid', className].filter(Boolean).join(' ')}>
      <label htmlFor={id}>{label}</label>
      {children({ id, 'aria-invalid': error ? true : undefined, 'aria-describedby': describedBy })}
      {error && (
        <p className="field-error" id={errorId}>
          {error}
        </p>
      )}
      {help && (
        <small className={helpClassName} id={helpId}>
          {help}
        </small>
      )}
    </div>
  )
}
