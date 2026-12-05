import { Networks, StellarWalletsKit } from '@creit.tech/stellar-wallets-kit'
import { FreighterModule } from '@creit.tech/stellar-wallets-kit/modules/freighter'
import { LobstrModule } from '@creit.tech/stellar-wallets-kit/modules/lobstr'
import { xBullModule } from '@creit.tech/stellar-wallets-kit/modules/xbull'
import { AlbedoModule } from '@creit.tech/stellar-wallets-kit/modules/albedo'
import { NETWORK_PASSPHRASE } from '../config'

// Browser wallets (SEP-43). The Cavos embedded wallet becomes another signing
// path once it's integrated (docs/decisiones/0004).

let initialized = false

export function initWallet(): void {
  if (initialized) return
  StellarWalletsKit.init({
    modules: [new FreighterModule(), new xBullModule(), new AlbedoModule(), new LobstrModule()],
    network: Networks.TESTNET,
    authModal: { showInstallLabel: true, hideUnsupportedWallets: false },
  })
  initialized = true
}

export async function storedAddress(): Promise<string | null> {
  try {
    const { address } = await StellarWalletsKit.getAddress()
    return address && address.length > 0 ? address : null
  } catch {
    return null
  }
}

export async function connectWallet(): Promise<string> {
  const { address } = await StellarWalletsKit.authModal()
  return address
}

export async function disconnectWallet(): Promise<void> {
  await StellarWalletsKit.disconnect()
}

export async function signWithWallet(xdr: string, address: string): Promise<string> {
  const { signedTxXdr } = await StellarWalletsKit.signTransaction(xdr, {
    networkPassphrase: NETWORK_PASSPHRASE,
    address,
  })
  return signedTxXdr
}
