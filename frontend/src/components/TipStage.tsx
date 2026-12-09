import { useState } from 'react'
import type { ReactNode } from 'react'
import { API_URL } from '../config'
import { useI18n } from '../i18n'
import { money, toUnits } from '../lib/format'
import { DEFAULT_LOOK, readmeEmbedSnippet } from '../lib/tipLook'
import type { TipLook } from '../lib/tipLook'
import { TipBox } from './TipBox'
import type { WallPeekRow } from './TipBox'
import { TipToolbar } from './TipToolbar'
import { WhereBar } from './WhereBar'

/**
 * Editor-like canvas around a demo tip box: where the page lives on top, the
 * box in the middle, the customisation toolbar below. The home hero uses the
 * tall version; `flat` fits it inside a column (the create and owner previews).
 */
export function TipStage({
  name,
  handle,
  subtitle,
  avatar,
  price,
  wall,
  where = true,
  readme = false,
  widget = false,
  flat = false,
  demoNote,
  initialLook = DEFAULT_LOOK,
  look: controlledLook,
  onLookChange,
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
  /** Show the live README Markdown embed tab in the bar on top. */
  readme?: boolean
  /** Show the Widget tab (home demo only). */
  widget?: boolean
  flat?: boolean
  demoNote?: string
  initialLook?: TipLook
  look?: TipLook
  onLookChange?: (look: TipLook) => void
}) {
  const { lang } = useI18n()
  const [localLook, setLocalLook] = useState(initialLook)
  const look = controlledLook ?? localLook
  const setLook = (next: TipLook) => {
    if (controlledLook === undefined) setLocalLook(next)
    onLookChange?.(next)
  }
  const embed = readme ? readmeEmbedSnippet(window.location.origin, API_URL, handle, look, lang) : undefined

  return (
    <div className={`tip-stage ${flat ? 'is-flat' : ''}`}>
      {where && <WhereBar handle={handle} embed={embed} widget={widget} />}
      <TipBox
        demo
        demoNote={demoNote}
        name={name}
        handle={handle}
        subtitle={subtitle}
        avatar={avatar}
        look={look}
        wall={wall}
        amountLabel={(n) => money(toUnits(price) * BigInt(n), lang)}
      />
      <TipToolbar look={look} onChange={setLook} />
    </div>
  )
}
