import type { CavosStellar } from '@cavos/kit/stellar'
import type { Wallet } from './types'

// Cavos embedded wallet (docs/decisiones/0004): a classic Stellar account whose
// key lives in the Cavos vault. With an App ID the Cavos relayer pays every fee
// and reserve, so the person never holds XLM. Docs: https://docs.cavos.xyz/docs/stellar
//
// Type-only import: the SDK itself is loaded lazily by CavosBridge.tsx.

/** Thrown when the signed-in identity owns a wallet this browser holds no key for yet. */
export const CAVOS_DEVICE_ERROR = 'cavos: this device does not hold the wallet key yet; sign in again to restore it'

/** What CavosBridge reports up to the WalletProvider. */
export interface CavosControls {
  /** Set once the person is signed in and their Stellar wallet is connected. */
  wallet: Wallet | null
  /** A sign-in or connect is in flight (including the return from Google). */
  loading: boolean
  /**
   * The SDK's `authError`, untranslated: the last failed sign-in or connect of
   * any kind, including the silent reconnect it runs at startup. The
   * WalletProvider decides which of these the person should see.
   */
  error: string | null
  needsDeviceApproval: boolean
  /** Redirects to Google; the page comes back to the URL it started from. */
  loginWithGoogle(): Promise<void>
  sendEmailCode(email: string): Promise<void>
  verifyEmailCode(email: string, code: string): Promise<void>
  logout(): void
}

/** The `Wallet` for a connected Cavos Stellar account. */
export function cavosWallet(stellar: CavosStellar): Wallet {
  function requireDevice(): void {
    if (stellar.status === 'needs-device-approval') throw new Error(CAVOS_DEVICE_ERROR)
  }

  // `invokeContract` and `addTrustline` need the account on-chain; `create()`
  // is sponsored and does nothing once the account exists.
  async function ensureAccount(): Promise<void> {
    requireDevice()
    if (stellar.status === 'undeployed') await stellar.create()
  }

  return {
    kind: 'cavos',
    address: stellar.address,
    async signTransaction(xdr) {
      requireDevice()
      return stellar.signXdr(xdr)
    },
    sponsored: {
      createAccount: ensureAccount,
      async addTrustline(asset) {
        await ensureAccount()
        return stellar.addTrustline(asset)
      },
      async invokeContract({ contractId, method, args }) {
        await ensureAccount()
        return stellar.invokeContract({ contractId, method, args })
      },
    },
  }
}
