import type { CavosStellar } from '@cavos/kit/stellar'
import { isWalletRejection, SignMessageError, walletErrorText } from './types'
import type { MessageSigner, Wallet } from './types'

// Cavos embedded wallet (docs/decisiones/0004): a classic Stellar account whose
// key lives in the Cavos vault. With an App ID the Cavos relayer pays every fee
// and reserve, so the person never holds XLM. Docs: https://docs.cavos.xyz/docs/stellar
//
// Type-only import: the SDK itself is loaded lazily by CavosBridge.tsx.

/** Thrown when the signed-in identity owns a wallet this browser holds no key for yet. */
export const CAVOS_DEVICE_ERROR = 'cavos: this device does not hold the wallet key yet; sign in again to restore it'

/**
 * Thrown when the Cavos account's control key is no longer its address (rotated
 * after a device change): the backend checks message signatures against the
 * address, so this account cannot prove it owns the wallet with a message.
 * Still an `unsupported` signing failure for callers that do not tell it apart.
 */
export class CavosKeyRotatedError extends SignMessageError {
  constructor(message: string) {
    super('unsupported', message)
    this.name = 'CavosKeyRotatedError'
  }
}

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

/**
 * Signs with the kit's `signMessage` (@cavos/kit 0.7.0, CavosStellar): ed25519
 * with the account's control key over "Cavos Signed Message:\n" + byte length
 * + "\n" + message. No prompt and nothing on-chain. The backend checks the
 * signature against the wallet address, so a control key that is not the
 * address (rotated after a device change) cannot prove it: refused here
 * instead of failing there as a wrong signature.
 */
export function cavosMessageSigner(stellar: Pick<CavosStellar, 'address' | 'signMessage'>, requireDevice: () => void): MessageSigner {
  return {
    scheme: 'cavos',
    async sign(message) {
      requireDevice()
      let result: Awaited<ReturnType<CavosStellar['signMessage']>>
      try {
        result = await stellar.signMessage(message)
      } catch (err) {
        throw new SignMessageError(isWalletRejection(err) ? 'rejected' : 'failed', `wallet: Cavos signMessage failed: ${walletErrorText(err)}`, {
          cause: err,
        })
      }
      if (result.curve !== 'ed25519' || result.signature.length !== 64) {
        throw new SignMessageError(
          'failed',
          `wallet: Cavos signMessage returned a ${result.curve} signature of ${result.signature.length} bytes, expected 64-byte ed25519`,
        )
      }
      if (result.publicKey !== stellar.address) {
        throw new CavosKeyRotatedError(
          `wallet: Cavos signed with control key ${result.publicKey}, not the account ${stellar.address}; the backend cannot verify it`,
        )
      }
      return bytesToBase64(result.signature)
    },
  }
}

/** Standard base64 (with padding), what the backend decodes signatures from. */
export function bytesToBase64(bytes: Uint8Array): string {
  let binary = ''
  for (const byte of bytes) binary += String.fromCharCode(byte)
  return btoa(binary)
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
    messageSigner: cavosMessageSigner(stellar, requireDevice),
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
