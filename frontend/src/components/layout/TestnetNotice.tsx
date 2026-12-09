import { useI18n } from '../../i18n'

/** Footer notice: the app runs on Stellar testnet, so its USDC has no real value. */
export function TestnetNotice() {
  const { t } = useI18n()
  return (
    <aside className="foot-net" role="note">
      <span className="chip foot-net-badge">
        <span className="dot" aria-hidden="true" />
        {t.footer.netBadge}
      </span>
      <p className="foot-net-text">
        <strong>{t.footer.netTitle}</strong>
        <span>{t.footer.note}</span>
      </p>
    </aside>
  )
}
