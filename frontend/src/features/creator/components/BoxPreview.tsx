import { useId, useState } from 'react'
import type { ReactNode } from 'react'
import type { Tip } from '../../../api/tips'
import type { Creator } from '../../../lib/contract'
import { money, usdc } from '../../../lib/format'
import { DEFAULT_LOOK } from '../../../lib/tipLook'
import type { TipLook } from '../../../lib/tipLook'
import { useI18n } from '../../../i18n'
import type { WallPeekRow } from '../../../components/TipBox'
import { TipStage } from '../../../components/TipStage'
import { ReadmeEmbed } from './ReadmeEmbed'

/**
 * The owner's own tip box with the customisation bar and live README embed.
 * Changing color, banner or wall updates the Markdown card preview below.
 */
export function BoxPreview({ creator, name, avatar, tips }: { creator: Creator; name: string; avatar: ReactNode; tips: Tip[] | null }) {
  const { t, lang } = useI18n()
  const headingId = useId()
  const [look, setLook] = useState<TipLook>({ ...DEFAULT_LOOK, showWall: true })
  const wall: WallPeekRow[] = (tips ?? []).slice(0, 2).map((tip) => ({ message: tip.message, amount: money(tip.amount, lang) }))
  return (
    <section className="card form" aria-labelledby={headingId}>
      <div className="form-h">
        <h2 id={headingId}>{t.creator.boxTitle}</h2>
      </div>
      <p className="form-lead">{t.creator.boxLead}</p>
      <TipStage
        flat
        where={false}
        name={name}
        handle={creator.handle}
        subtitle={t.creator.price(money(creator.price, lang))}
        avatar={avatar}
        price={Number(usdc(creator.price))}
        wall={wall}
        look={look}
        onLookChange={setLook}
        demoNote={t.creator.boxPreviewPayNote}
      />
      <ReadmeEmbed handle={creator.handle} look={look} />
    </section>
  )
}
