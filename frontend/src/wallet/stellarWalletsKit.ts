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

export const stellarWalletsKit: Wallet = {
  async restore() {
    init()
    try {
      const { address } = await StellarWalletsKit.getAddress()
      return address && address.length > 0 ? address : null
    } catch {
      // The kit throws when no wallet was selected yet: that is "no session".
      return null
    }
  },

  async connect() {
    init()
    const { address } = await StellarWalletsKit.authModal()
    return address
  },

  async disconnect() {
    await StellarWalletsKit.disconnect()
  },

  async signTransaction(xdr, address) {
    init()
    const { signedTxXdr } = await StellarWalletsKit.signTransaction(xdr, { networkPassphrase: NETWORK_PASSPHRASE, address })
    return signedTxXdr
  },
}
