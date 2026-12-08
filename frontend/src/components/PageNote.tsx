import type { ReactNode } from 'react'
import { Backdrop } from './Backdrop'
import { Icon } from './Icon'
import type { IconName } from './Icon'

/**
 * A whole page that only says one thing: still loading (`busy`, announced as
 * a status), or why there is nothing to show (title, lead and an optional
 * action as children).
 */
export function PageNote({
  title,
  lead,
  icon,
  busy = false,
  children,
}: {
  title: string
  lead?: string
  icon?: IconName
  busy?: boolean
  children?: ReactNode
}) {
  return (
    <section className="flow note-page">
      <Backdrop />
      <div className="wrap">
        {busy ? (
          <p className="card note-card note-busy" role="status">
            <span className="spin" aria-hidden="true" />
            {title}
          </p>
        ) : (
          <div className="card note-card">
            {icon && (
              <span className="setup-ico" aria-hidden="true">
                <Icon name={icon} />
              </span>
            )}
            <h1 className="note-title">{title}</h1>
            {lead && <p className="note-lead">{lead}</p>}
            {children}
          </div>
        )}
      </div>
    </section>
  )
}
