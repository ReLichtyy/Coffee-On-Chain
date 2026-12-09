import { rpc } from '@stellar/stellar-sdk'
import { Client, Errors } from 'coffee'
import type { Creator, Support } from 'coffee'
import { ApiError } from '../api/client'
import { CONTRACT_ID, NETWORK_PASSPHRASE, RPC_URL } from '../config'
import type { Messages } from '../i18n/en'
import { isWalletRejection, walletErrorText } from '../wallet'
import type { SponsoredActions, Wallet, WalletKind } from '../wallet'
import { CAVOS_DEVICE_ERROR } from '../wallet/cavos'

// Contract writes with the connected wallet. Reads go through the backend
// (src/api). A browser wallet signs the transaction the bindings build and its
// account pays the fee; a sponsored wallet (Cavos) submits the call itself
// through its relayer.

export type { Creator, Support }

/** Steps of a signed action, shown in the UI. */
export type Phase = 'preparing' | 'signing' | 'sending'
export type PhaseListener = (phase: Phase) => void

function writer(wallet: Wallet, onPhase: PhaseListener): Client {
  return new Client({
    contractId: CONTRACT_ID,
    networkPassphrase: NETWORK_PASSPHRASE,
    rpcUrl: RPC_URL,
    publicKey: wallet.address,
    signTransaction: async (txXdr: string) => {
      onPhase('signing')
      const signedTxXdr = await wallet.signTransaction(txXdr)
      onPhase('sending')
      return { signedTxXdr }
    },
  })
}

/** The contract's spec, to encode arguments and decode results for sponsored calls. */
let specClient: Client | null = null
function spec() {
  specClient ??= new Client({ contractId: CONTRACT_ID, networkPassphrase: NETWORK_PASSPHRASE, rpcUrl: RPC_URL })
  return specClient.spec
}

let rpcServer: rpc.Server | null = null
function server(): rpc.Server {
  rpcServer ??= new rpc.Server(RPC_URL)
  return rpcServer
}

const CONFIRM_POLLS = 30
const CONFIRM_INTERVAL_MS = 1000

/** Thrown when the network reports the transaction as failed: nothing was paid. */
class TransactionFailedError extends Error {}

/**
 * Waits for `hash` to show up on the RPC and returns its contract return value,
 * or `null` if it cannot be read in time (RPC down, slow, or no return value).
 */
async function confirmedReturnValue(hash: string) {
  for (let i = 0; i < CONFIRM_POLLS; i++) {
    const tx = await server().getTransaction(hash)
    if (tx.status === rpc.Api.GetTransactionStatus.SUCCESS) {
      if (!tx.returnValue) throw new Error(`transaction ${hash} succeeded without a return value`)
      return tx.returnValue
    }
    if (tx.status === rpc.Api.GetTransactionStatus.FAILED) throw new TransactionFailedError(`transaction ${hash} failed`)
    await new Promise((r) => setTimeout(r, CONFIRM_INTERVAL_MS))
  }
  throw new Error(`transaction ${hash} was not visible on the RPC in time`)
}

/**
 * Calls `method` through the wallet's relayer: no signature prompt, no fee for
 * the person. The relayer answers once the transaction is confirmed, so from
 * then on it counts as done; reading its return value afterwards is best
 * effort, and `result` is undefined when that read fails. Reporting an error
 * there would invite the person to pay a second time.
 */
async function sendSponsored<T>(
  sponsored: SponsoredActions,
  method: string,
  args: Record<string, unknown>,
  onPhase: PhaseListener,
): Promise<{ result?: T; hash: string }> {
  const s = spec()
  const scArgs = s.funcArgsToScVals(method, args)
  onPhase('sending')
  const hash = await sponsored.invokeContract({ contractId: CONTRACT_ID, method, args: scArgs })
  try {
    const value = await confirmedReturnValue(hash)
    return { result: s.funcResToNative(method, value) as T, hash }
  } catch (err) {
    if (err instanceof TransactionFailedError) throw err
    console.error(`[contract] ${method} went through (${hash}) but reading its result failed`, err)
    return { hash }
  }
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

// ------------------------------------------------------------------ actions

/**
 * Registers `handle` for the wallet's address: through its relayer when it is
 * sponsored (Cavos), else signed by the wallet. `result` is missing only when a
 * sponsored registration went through but its result could not be read.
 */
export async function registerCreator(
  wallet: Wallet,
  handle: string,
  price: bigint,
  onPhase: PhaseListener,
): Promise<{ result?: Creator; hash?: string }> {
  onPhase('preparing')
  const args = { owner: wallet.address, handle, price }
  if (wallet.sponsored) return sendSponsored<Creator>(wallet.sponsored, 'register', args, onPhase)
  return send<Creator>(writer(wallet, onPhase).register(args))
}

/** `result` is missing only when a sponsored tip went through but its result could not be read. */
export async function sendTip(
  wallet: Wallet,
  creator: string,
  amount: bigint,
  message: string,
  onPhase: PhaseListener,
): Promise<{ result?: Support; hash?: string }> {
  onPhase('preparing')
  const args = { from: wallet.address, creator, amount, message }
  if (wallet.sponsored) return sendSponsored<Support>(wallet.sponsored, 'tip', args, onPhase)
  return send<Support>(writer(wallet, onPhase).tip(args))
}

export type ErrorKey = keyof Messages['errors']

/**
 * Maps contract, wallet, network and API errors to a translatable key. Pass the
 * wallet kind that made the call: a Cavos wallet has no signature to cancel
 * and its account is created for it, so wallet-prompt and Friendbot hints
 * would mislead there.
 */
export function errorKey(err: unknown, walletKind?: WalletKind): ErrorKey {
  // Backend read failures have no specific message.
  if (err instanceof ApiError) return 'generic'
  // fetch() rejects with a TypeError when the server can't be reached at all
  // (backend down, wrong VITE_API_URL, CORS, offline). Nothing was signed or
  // sent, so "the transaction failed" would mislead.
  if (isUnreachable(err)) return 'unreachable'
  const text = walletErrorText(err)
  const code = /Error\(Contract, #(\d+)\)/.exec(text)?.[1]
  if (code) {
    const name = (Errors as Record<number, { message: string }>)[Number(code)]?.message
    if (name && name in CONTRACT_ERRORS) return name as ErrorKey
  }
  if (text === CAVOS_DEVICE_ERROR) return 'cavosDevice'
  if (/trustline|resulting balance is not within the allowed range|balance/i.test(text)) return 'balance'
  if (walletKind === 'cavos') return /relay failed/i.test(text) ? 'cavosRelay' : 'generic'
  if (isWalletRejection(err)) return 'rejected'
  if (/not found|does not exist/i.test(text)) return 'noAccount'
  return 'generic'
}

/** Chrome says "Failed to fetch", Firefox "NetworkError…", Safari "Load failed". */
function isUnreachable(err: unknown): boolean {
  return err instanceof TypeError && /failed to fetch|networkerror|load failed/i.test(err.message)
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
