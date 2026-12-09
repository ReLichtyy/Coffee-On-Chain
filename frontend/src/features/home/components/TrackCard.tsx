import type { ReactNode } from 'react'
import { Card } from '../../../components/ui/Card'

/** One upcoming track of "What's next": a decorative illustration and its text. */
export function TrackCard({ item, visual }: { item: { title: string; by: string; body: string }; visual: ReactNode }) {
  return (
    <Card as="li" className="track" hover="grow">
      <div className="step-viz" aria-hidden="true">
        {visual}
      </div>
      <div className="track-txt">
        <h3>{item.title}</h3>
        <p className="by">{item.by}</p>
        <p>{item.body}</p>
      </div>
    </Card>
  )
}