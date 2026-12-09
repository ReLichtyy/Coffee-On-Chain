import { useId, type ReactNode } from 'react'
import { Card } from '../../../components/ui/Card'
import { Icon, type IconName } from '../../../components/Icon'

/** One icon per step, in order: create the page, share the link, receive USDC. */
const STEP_ICONS: IconName[] = ['pen', 'chain', 'wallet']

/**
 * One step of "How it works": an illustration on top and a numbered text.
 * `vizHidden` hides the whole illustration from screen readers; pass false
 * when part of it is meaningful and hide the decorative parts inside instead.
 */
export function StepCard({
  n,
  item,
  visual,
  vizHidden = true,
}: {
  n: number
  item: { title: string; body: string }
  visual: ReactNode
  vizHidden?: boolean
}) {
  // Focusable with Tab so keyboard users read the landing card by card.
  const titleId = useId()
  return (
    <Card as="li" className="step" hover="lift" tabIndex={0} aria-labelledby={titleId}>
      <div className="step-viz" aria-hidden={vizHidden ? 'true' : undefined}>
        {visual}
      </div>
      <div className="step-txt">
        <span className="step-n" aria-hidden="true">
          {n}
        </span>
        <h3 className="track-title" id={titleId}>
          {item.title}
          <span className="track-ico" aria-hidden="true">
            <Icon name={STEP_ICONS[n - 1]} />
          </span>
        </h3>
        <p>{item.body}</p>
      </div>
    </Card>
  )
}