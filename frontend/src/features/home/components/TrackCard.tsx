import type { ReactNode } from 'react'
import { Card } from '../../../components/ui/Card'
import { Icon, type IconName } from '../../../components/Icon'

/** One upcoming track of "What's next": a decorative illustration and its text. */
export function TrackCard({
  item,
  visual,
  icon,
}: {
  item: { title: string; by: string; body: string }
  visual: ReactNode
  icon: IconName
}) {
  return (
    <Card as="li" className="track" hover="grow">
      <div className="step-viz" aria-hidden="true">
        {visual}
      </div>
      <div className="track-txt">
        <h3 className="track-title">
          {item.title}
          <span className="track-ico" aria-hidden="true">
            <Icon name={icon} />
          </span>
        </h3>
        <p className="by">{item.by}</p>
        <p>{item.body}</p>
      </div>
    </Card>
  )
}