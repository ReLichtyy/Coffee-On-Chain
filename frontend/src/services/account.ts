import { Asset, BASE_FEE, Horizon, NotFoundError, Operation, TransactionBuilder } from '@stellar/stellar-sdk'
import { FRIENDBOT_URL, HORIZON_URL, NETWORK_PASSPHRASE, USDC_CODE, USDC_ISSUER } from '../config'
import type { PhaseListener } from '../lib/contract'
import { balanceUnits } from '../lib/format'
import type { Wallet } from '../wallet'

// Getting a wallet ready to use USDC on testnet: account activated and USDC
// trustline added. A browser wallet activates with Friendbot and signs a
// classic changeTrust on Horizon; a sponsored wallet (Cavos) has its relayer
// create the account and pay the trustline reserve. The backend is not involved.

const USDC = { code: USDC_CODE, issuer: USDC_ISSUER }

export interface Account {
  exists: boolean
  hasUsdc: boolean
  /** USDC balance in token units (7 decimals), read exactly from Horizon's decimal string. */
  usdc: bigint
  xlm: number
}

let horizonServer: Horizon.Server | null = null
function horizon(): Horizon.Server {
  horizonServer ??= new Horizon.Server(HORIZON_URL)
  return horizonServer
}

/**
 * The account as Horizon sees it. Only Horizon's 404 means the account does
 * not exist yet; any other failure (network, rate limit, Horizon down) is
 * thrown, so a flaky Horizon never reads as "activate your account".
 */
export async function loadAccount(address: string): Promise<Account> {
  let acc: Horizon.AccountResponse
  try {
    acc = await horizon().loadAccount(address)
  } catch (err) {
    if (err instanceof NotFoundError) return { exists: false, hasUsdc: false, usdc: 0n, xlm: 0 }
    throw err
  }
  const usdc = acc.balances.find(
    (b) => 'asset_code' in b && b.asset_code === USDC_CODE && 'asset_issuer' in b && b.asset_issuer === USDC_ISSUER,
  )
  const xlm = acc.balances.find((b) => b.asset_type === 'native')
  return { exists: true, hasUsdc: !!usdc, usdc: usdc ? balanceUnits(usdc.balance) : 0n, xlm: xlm ? Number(xlm.balance) : 0 }
}

/** Creates the wallet's account on testnet: sponsored by the relayer, or funded by Friendbot. */
export async function activateAccount(wallet: Wallet): Promise<void> {
  if (wallet.sponsored) return wallet.sponsored.createAccount()
  return fundWithFriendbot(wallet.address)
}

async function fundWithFriendbot(address: string): Promise<void> {
  const res = await fetch(`${FRIENDBOT_URL}?addr=${encodeURIComponent(address)}`)
  if (!res.ok) throw new Error(`Friendbot responded ${res.status}`)
}

/** Adds the USDC trustline to the account (needed to receive and pay USDC). */
export async function addUsdcTrustline(wallet: Wallet, onPhase: PhaseListener): Promise<string> {
  onPhase('preparing')
  if (wallet.sponsored) {
    onPhase('sending')
    return wallet.sponsored.addTrustline(USDC)
  }
  const address = wallet.address
  const account = await horizon().loadAccount(address)
  const tx = new TransactionBuilder(account, { fee: BASE_FEE, networkPassphrase: NETWORK_PASSPHRASE })
    .addOperation(Operation.changeTrust({ asset: new Asset(USDC.code, USDC.issuer) }))
    .setTimeout(180)
    .build()
  onPhase('signing')
  const signed = await wallet.signTransaction(tx.toXDR())
  onPhase('sending')
  const res = await horizon().submitTransaction(TransactionBuilder.fromXDR(signed, NETWORK_PASSPHRASE))
  return res.hash
}
