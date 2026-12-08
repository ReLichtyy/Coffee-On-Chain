import { Networks, StellarWalletsKit } from '@creit.tech/stellar-wallets-kit'
import { FreighterModule } from '@creit.tech/stellar-wallets-kit/modules/freighter'
import { LobstrModule } from '@creit.tech/stellar-wallets-kit/modules/lobstr'
import { xBullModule } from '@creit.tech/stellar-wallets-kit/modules/xbull'
import { AlbedoModule } from '@creit.tech/stellar-wallets-kit/modules/albedo'
import { NETWORK_PASSPHRASE } from '../config'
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
  }
}
