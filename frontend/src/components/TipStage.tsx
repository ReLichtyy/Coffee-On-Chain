import { useState } from 'react'
import type { ReactNode } from 'react'
import { DEFAULT_LOOK } from '../lib/tipLook'
import type { TipLook } from '../lib/tipLook'
import { TipBox } from './TipBox'
import type { WallPeekRow } from './TipBox'
import { TipToolbar } from './TipToolbar'
import { WhereBar } from './WhereBar'

/**
 * Editor-like canvas around a demo tip box: where the page lives on top, the
 * box in the middle, the customisation toolbar below. Everything is local
 * state; nothing is paid or saved. The home hero uses the tall version;
 * `flat` fits it inside a column (the create preview).
 */
export function TipStage({
  name,
  handle,
  subtitle,
  avatar,
  price,
  wall,
  where = true,
  widget = false,
  flat = false,
  initialLook = DEFAULT_LOOK,
}: {
  name: string
  handle: string
  subtitle?: string
  /** Replaces the initial in the avatar circle (e.g. the creator's photo). */
  avatar?: ReactNode
  /** USDC per coffee, for the demo totals. */
  price: number
  wall?: WallPeekRow[]
  /** Show the link bar on top (off when the page already shows it, e.g. the owner's preview). */
  where?: boolean
  /** Show the Widget tab (home demo only). */
  widget?: boolean
  flat?: boolean
  initialLook?: TipLook
}) {
  const [look, setLook] = useState(initialLook)
  return (
    <div className={`tip-stage ${flat ? 'is-flat' : ''}`}>
      {where && <WhereBar handle={handle} widget={widget} />}
      <TipBox
        demo
        name={name}
        handle={handle}
        subtitle={subtitle}
        avatar={avatar}
        look={look}
        wall={wall}
        amountLabel={(n) => (n * price).toFixed(2)}
      />
      <TipToolbar look={look} onChange={setLook} />
    </div>
  )
}
