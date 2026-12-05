import { Client, Errors, rpc } from 'coffee'
import type { Creator, Support } from 'coffee'
import {
  Address,
  Asset,
  BASE_FEE,
  Horizon,
  nativeToScVal,
  Operation,
  scValToNative,
  TransactionBuilder,
  xdr,
} from '@stellar/stellar-sdk'
import {
  CONTRACT_ID,
  CONTRACT_START_LEDGER,
  FRIENDBOT_URL,
  HORIZON_URL,
  NETWORK_PASSPHRASE,
  RPC_URL,
  USDC_CODE,
  USDC_ISSUER,
} from '../config'
import type { Messages } from '../i18n/en'
import { signWithWallet } from './wallet'

export type { Creator, Support }

/** Steps of a signed action, shown in the UI. */
export type Phase = 'preparing' | 'signing' | 'sending'
export type PhaseListener = (phase: Phase) => void

let readClient: Client | null = null
function reader(): Client {
  readClient ??= new Client({ contractId: CONTRACT_ID, networkPassphrase: NETWORK_PASSPHRASE, rpcUrl: RPC_URL })
  return readClient
}

let rpcServer: rpc.Server | null = null
function server(): rpc.Server {
  rpcServer ??= new rpc.Server(RPC_URL)
  return rpcServer
}

let horizonServer: Horizon.Server | null = null
function horizon(): Horizon.Server {
  horizonServer ??= new Horizon.Server(HORIZON_URL)
  return horizonServer
}

function writer(address: string, onPhase: PhaseListener): Client {
  return new Client({
    contractId: CONTRACT_ID,
    networkPassphrase: NETWORK_PASSPHRASE,
    rpcUrl: RPC_URL,
    publicKey: address,
    signTransaction: async (txXdr: string, opts?: { address?: string }) => {
      onPhase('signing')
      const signedTxXdr = await signWithWallet(txXdr, opts?.address ?? address)
      onPhase('sending')
      return { signedTxXdr }
    },
  })
}

interface Sent {
  result: unknown
  sendTransactionResponse?: { hash?: string }
  getTransactionResponse?: { txHash?: string }
}

async function send<T>(call: Promise<{ signAndSend: () => Promise<unknown> }>): Promise<{ result: T; hash?: string }> {
  const assembled = await call
  const sent = (await assembled.signAndSend()) as Sent
  return { result: sent.result as T, hash: sent.sendTransactionResponse?.hash ?? sent.getTransactionResponse?.txHash }
}

// ------------------------------------------------------------------ reads

export async function resolveHandle(handle: string): Promise<string | undefined> {
  return (await reader().resolve({ handle })).result ?? undefined
}

export async function loadCreator(owner: string): Promise<Creator | undefined> {
  return (await reader().creator({ owner })).result ?? undefined
}

export async function loadSupport(creator: string, supporter: string): Promise<Support> {
  return (await reader().support({ creator, supporter })).result
}

export async function loadCreatorCount(): Promise<number> {
  return (await reader().creators()).result
}

/** One tip on the wall, read from the contract's events. */
export interface Tip {
  id: string
  from: string
  amount: bigint
  coffees: number
  message: string
  at: Date
  txHash: string
}

/**
 * Reads a creator's tips from the `tip` events. The RPC scans about 10,000
 * ledgers per request and returns a cursor to continue, so we page from the
 * deploy ledger (or from the oldest ledger the RPC keeps, about 7 days).
 * A complete history wall needs an indexer.
 */
export async function loadTips(creator: string): Promise<Tip[]> {
  const topics = [
    nativeToScVal('tip', { type: 'symbol' }).toXDR('base64'),
    Address.fromString(creator).toScVal().toXDR('base64'),
    '*',
  ]
  const filters = [{ type: 'contract' as const, contractIds: [CONTRACT_ID], topics: [topics] }]
  const latest = (await server().getLatestLedger()).sequence
  const events: rpc.Api.EventResponse[] = []

  let res: rpc.Api.GetEventsResponse
  try {
    res = await server().getEvents({ startLedger: Math.max(CONTRACT_START_LEDGER, latest - 120_000), filters, limit: 200 })
  } catch {
    // start is older than the RPC's retention window: begin closer to now
    res = await server().getEvents({ startLedger: latest - 100_000, filters, limit: 200 })
  }
  for (let page = 0; page < 20; page++) {
    events.push(...res.events)
    const reached = Number(BigInt(res.cursor.split('-')[0]) >> 32n)
    if (reached >= res.latestLedger || !res.cursor) break
    res = await server().getEvents({ cursor: res.cursor, filters, limit: 200 })
  }

  return events
    .map((ev) => {
      const data = scValToNative(ev.value) as { amount: bigint; coffees: number; message: string }
      return {
        id: ev.id,
        from: scValToNative(ev.topic[2] as xdr.ScVal) as string,
        amount: BigInt(data.amount),
        coffees: Number(data.coffees),
        message: data.message ?? '',
        at: new Date(ev.ledgerClosedAt),
        txHash: ev.txHash,
      }
    })
    .reverse()
}

// ------------------------------------------------------------------ USDC

export interface Account {
  exists: boolean
  hasUsdc: boolean
  usdc: number
  xlm: number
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
  const signed = await signWithWallet(tx.toXDR(), address)
  onPhase('sending')
  const res = await horizon().submitTransaction(TransactionBuilder.fromXDR(signed, NETWORK_PASSPHRASE))
  return res.hash
}

// ------------------------------------------------------------------ actions

export async function registerCreator(owner: string, handle: string, price: bigint, onPhase: PhaseListener) {
  onPhase('preparing')
  return send<Creator>(writer(owner, onPhase).register({ owner, handle, price }))
}

export async function sendTip(from: string, creator: string, amount: bigint, message: string, onPhase: PhaseListener) {
  onPhase('preparing')
  return send<Support>(writer(from, onPhase).tip({ from, creator, amount, message }))
}

export type ErrorKey = keyof Messages['errors']

/** Maps contract, wallet and network errors to a translatable key. */
export function errorKey(err: unknown): ErrorKey {
  const text = err instanceof Error ? err.message : String(err)
  const code = /Error\(Contract, #(\d+)\)/.exec(text)?.[1]
  if (code) {
    const name = (Errors as Record<number, { message: string }>)[Number(code)]?.message
    if (name && name in CONTRACT_ERRORS) return name as ErrorKey
  }
  if (/trustline|resulting balance is not within the allowed range|balance/i.test(text)) return 'balance'
  if (/reject|declin|cancel|denied/i.test(text)) return 'rejected'
  if (/not found|does not exist/i.test(text)) return 'noAccount'
  return 'generic'
}

const CONTRACT_ERRORS = {
  InvalidHandle: 1,
  HandleTaken: 2,
  AlreadyRegistered: 3,
  NotRegistered: 4,
  InvalidAmount: 5,
  MessageTooLong: 6,
  SelfTip: 7,
}
