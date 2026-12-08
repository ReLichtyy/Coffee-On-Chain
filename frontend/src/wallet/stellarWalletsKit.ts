import { Networks, StellarWalletsKit } from '@creit.tech/stellar-wallets-kit'
import { FreighterModule } from '@creit.tech/stellar-wallets-kit/modules/freighter'
import { LobstrModule } from '@creit.tech/stellar-wallets-kit/modules/lobstr'
import { xBullModule } from '@creit.tech/stellar-wallets-kit/modules/xbull'
import { ALBEDO_ID, AlbedoModule } from '@creit.tech/stellar-wallets-kit/modules/albedo'
import { NETWORK_PASSPHRASE } from '../config'
import { SignMessageError } from './types'
import type { Wallet } from './types'

// Browser wallets (SEP-43) through Stellar Wallets Kit.

let initialized = false

function init(): void {
  if (initialized) return
  StellarWalletsKit.init({
    modules: [new FreighterModule(), new xBullModule(), new AlbedoModule(), new LobstrModule()],
    network: Networks.TESTNET,
    authModal: { showInstallLabel: true, hideUnsupportedWallets: false },
  })
  initialized = true
}

/** Session handling for browser wallets: pick, restore and forget. */
export const extensionSession = {
  /** The address of a session that survived a reload, or null if there is none. */
  async restore(): Promise<string | null> {
    init()
    try {
      const { address } = await StellarWalletsKit.getAddress()
      return address && address.length > 0 ? address : null
    } catch {
      // The kit throws when no wallet was selected yet: that is "no session".
      return null
    }
  },

  /** Asks the person to pick and unlock a wallet. Rejects if they cancel. */
  async connect(): Promise<string> {
    init()
    const { address } = await StellarWalletsKit.authModal()
    return address
  },

  async disconnect(): Promise<void> {
    await StellarWalletsKit.disconnect()
  },
}

/** The kit rejects with plain `{ code, message }` objects, not `Error`s. */
function kitError(err: unknown): { code?: number; message: string } {
  if (err instanceof Error) return { message: err.message }
  if (typeof err === 'object' && err !== null) {
    const { code, message } = err as { code?: unknown; message?: unknown }
    return { code: typeof code === 'number' ? code : undefined, message: typeof message === 'string' ? message : String(err) }
  }
  return { message: String(err) }
}

/**
 * Wallets (kit module ids) whose module has no SEP-53 `signMessage`. Not a
 * kit error code: the kit uses -3 for that, but also for "Please set the
 * wallet first" and for a wallet that returned no signature.
 */
const NO_SIGN_MESSAGE: ReadonlySet<string> = new Set([ALBEDO_ID])

/** The kit's text when a module lacks a method, for wallets not listed above. */
const UNSUPPORTED_TEXT = /does not support the "?signMessage"?/i

function signMessageFailure(err: unknown, moduleId: string | null): SignMessageError {
  const { code, message: text } = kitError(err)
  const reason =
    (moduleId !== null && NO_SIGN_MESSAGE.has(moduleId)) || UNSUPPORTED_TEXT.test(text)
      ? 'unsupported'
      : /reject|declin|cancel|denied/i.test(text)
        ? 'rejected'
        : 'failed'
  return new SignMessageError(
    reason,
    `wallet: signMessage failed in ${moduleId ?? 'no wallet selected'} (${code ?? 'no code'}): ${text}`,
    { cause: err },
  )
}

/** The id of the wallet picked in the kit, or null if none is (the kit throws then). */
function selectedModuleId(): string | null {
  try {
    return StellarWalletsKit.selectedModule.productId
  } catch {
    // "Please set the wallet first": signMessage below fails with the kit's own text.
    return null
  }
}

/** The `Wallet` for a browser wallet connected as `address`. */
export function extensionWallet(address: string): Wallet {
  return {
    kind: 'extension',
    address,
    async signTransaction(xdr) {
      init()
      const { signedTxXdr } = await StellarWalletsKit.signTransaction(xdr, { networkPassphrase: NETWORK_PASSPHRASE, address })
      return signedTxXdr
    },
    // SEP-53 through the kit; Freighter returns the signature in base64.
    async signMessage(message) {
      init()
      const moduleId = selectedModuleId()
      let result: { signedMessage: string; signerAddress?: string }
      try {
        result = await StellarWalletsKit.signMessage(message, { networkPassphrase: NETWORK_PASSPHRASE, address })
      } catch (err) {
        // The message keeps the wallet's own text; the caller logs it
        // (ProfileEditor logs every failed save).
        throw signMessageFailure(err, moduleId)
      }
      // Some wallets (Lobstr) ignore `address` and sign with whatever account is active.
      if (result.signerAddress && result.signerAddress !== address) {
        throw new SignMessageError('wrongAccount', `wallet: signed with ${result.signerAddress}, expected ${address}`)
      }
      if (!result.signedMessage) throw new SignMessageError('failed', 'wallet: signMessage returned no signature')
      return result.signedMessage
    },
  }
}
