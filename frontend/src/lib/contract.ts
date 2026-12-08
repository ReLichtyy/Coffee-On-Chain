import { Client, Errors } from 'coffee'
import type { Creator, Support } from 'coffee'
import { ApiError } from '../api/client'
import { CONTRACT_ID, NETWORK_PASSPHRASE, RPC_URL } from '../config'
import type { Messages } from '../i18n/en'
import { wallet } from '../wallet'

// Contract writes, signed in the browser with the connected wallet. Reads go
// through the backend (src/api).

export type { Creator, Support }

/** Steps of a signed action, shown in the UI. */
export type Phase = 'preparing' | 'signing' | 'sending'
export type PhaseListener = (phase: Phase) => void

function writer(address: string, onPhase: PhaseListener): Client {
  return new Client({
    contractId: CONTRACT_ID,
    networkPassphrase: NETWORK_PASSPHRASE,
    rpcUrl: RPC_URL,
    publicKey: address,
    signTransaction: async (txXdr: string, opts?: { address?: string }) => {
      onPhase('signing')
      const signedTxXdr = await wallet.signTransaction(txXdr, opts?.address ?? address)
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

/** Maps contract, wallet, network and API errors to a translatable key. */
export function errorKey(err: unknown): ErrorKey {
  // Backend read failures have no specific message.
  if (err instanceof ApiError) return 'generic'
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
