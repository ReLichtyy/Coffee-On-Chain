import { Asset, BASE_FEE, Horizon, Operation, TransactionBuilder } from '@stellar/stellar-sdk'
import { FRIENDBOT_URL, HORIZON_URL, NETWORK_PASSPHRASE, USDC_CODE, USDC_ISSUER } from '../config'
import type { PhaseListener } from '../lib/contract'
import { wallet } from '../wallet'

// Getting a wallet ready to use USDC on testnet: account activated (Friendbot)
// and USDC trustline added. Classic Stellar operations on Horizon, signed in
// the browser; the backend is not involved.

export interface Account {
  exists: boolean
  hasUsdc: boolean
  usdc: number
  xlm: number
}

let horizonServer: Horizon.Server | null = null
function horizon(): Horizon.Server {
  horizonServer ??= new Horizon.Server(HORIZON_URL)
  return horizonServer
}

export async function loadAccount(address: string): Promise<Account> {
  try {
    const acc = await horizon().loadAccount(address)
    const usdc = acc.balances.find(
      (b) => 'asset_code' in b && b.asset_code === USDC_CODE && 'asset_issuer' in b && b.asset_issuer === USDC_ISSUER,
    )
    const xlm = acc.balances.find((b) => b.asset_type === 'native')
    return { exists: true, hasUsdc: !!usdc, usdc: usdc ? Number(usdc.balance) : 0, xlm: xlm ? Number(xlm.balance) : 0 }
  } catch {
    return { exists: false, hasUsdc: false, usdc: 0, xlm: 0 }
  }
}

/** Activates a testnet account with Friendbot. */
export async function fundWithFriendbot(address: string): Promise<void> {
  const res = await fetch(`${FRIENDBOT_URL}?addr=${encodeURIComponent(address)}`)
  if (!res.ok) throw new Error(`Friendbot responded ${res.status}`)
}

/** Adds the USDC trustline to the account (needed to receive and pay USDC). */
export async function addUsdcTrustline(address: string, onPhase: PhaseListener): Promise<string> {
  onPhase('preparing')
  const account = await horizon().loadAccount(address)
  const tx = new TransactionBuilder(account, { fee: BASE_FEE, networkPassphrase: NETWORK_PASSPHRASE })
    .addOperation(Operation.changeTrust({ asset: new Asset(USDC_CODE, USDC_ISSUER) }))
    .setTimeout(180)
    .build()
  onPhase('signing')
  const signed = await wallet.signTransaction(tx.toXDR(), address)
  onPhase('sending')
  const res = await horizon().submitTransaction(TransactionBuilder.fromXDR(signed, NETWORK_PASSPHRASE))
  return res.hash
}
