import { useState } from 'react'
import { useI18n } from '../../../i18n'

/** The creator's photo, or their initial when there is none or it fails to load. */
export function CreatorAvatar({ handle, name, url }: { handle: string; name: string; url: string | null }) {
  const { t } = useI18n()
  // Remembers which URL failed, so a new URL (after an edit) is tried again.
  const [failedUrl, setFailedUrl] = useState<string | null>(null)

  if (url && url !== failedUrl)
    return (
      <img
        className="av av-img"
        src={url}
        alt={t.creator.avatarAlt(name)}
        referrerPolicy="no-referrer"
        onError={() => {
          console.warn(`[creator] the photo of @${handle} failed to load; showing the initial instead`, url)
          setFailedUrl(url)
        }}
      />
    )
  return (
    <span className="av" aria-hidden="true">
      {handle[0]?.toUpperCase()}
    </span>
  )
}
