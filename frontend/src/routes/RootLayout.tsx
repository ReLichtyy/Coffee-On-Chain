import type { ReactNode } from 'react'
import { I18nProvider } from '../i18n'
import { WalletProvider } from '../wallet/useWallet'

/** Root of every screen: the providers all pages share (language and wallet). */
export function RootLayout({ children }: { children: ReactNode }) {
  return (
    <I18nProvider>
      <WalletProvider>{children}</WalletProvider>
    </I18nProvider>
  )
}