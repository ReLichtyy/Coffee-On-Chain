import type { ReactNode } from 'react'
import { useI18n } from '../../../i18n'
import { Icon } from '../../../components/Icon'

export type StepState = 'done' | 'now' | 'todo'

/** One step of the wizard: number (or a tick once done), title, an optional chip and its body while it is the current one. */
export function Step({ n, state, title, chip, children }: { n: number; state: StepState; title: string; chip?: ReactNode; children?: ReactNode }) {
  const { t } = useI18n()
  return (
    <li className={`wz is-${state}`} aria-current={state === 'now' ? 'step' : undefined}>
      <div className="wz-h">
        <span className="wz-n" aria-hidden="true">
          {state === 'done' ? <Icon name="tick" /> : n}
        </span>
        <h2>
          {title}
          <span className="sr-only"> ({t.create.stepState[state]})</span>
        </h2>
        {chip}
      </div>
      {state === 'now' && children && <div className="wz-b">{children}</div>}
    </li>
  )
}
