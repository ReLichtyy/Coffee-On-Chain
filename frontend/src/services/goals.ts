import { Address, FeeBumpTransaction, scValToNative, TransactionBuilder, xdr } from '@stellar/stellar-sdk'
import { ApiError } from '../api/client'
import type { ApiErrorCode } from '../api/client'
import { prepareCompletion, prepareContribution, prepareGoal, submitGoalTransaction } from '../api/goals'
import type { Goal, PreparedGoalTx } from '../api/goals'
import { NETWORK_PASSPHRASE, USDC_UNIT } from '../config'
import type { Messages } from '../i18n/en'
import type { PhaseListener } from '../lib/contract'
import { isWalletRejection } from '../wallet'
import type { Wallet } from '../wallet'

// Goals with a Trustless Work escrow (docs/decisiones/0011). The backend talks
// to Trustless Work and prepares each transaction; the wallet signs it here
// and the backend sends it and records the result. Only browser wallets can
// take part: Cavos does not sign transactions built by someone else.

/** Limits enforced by the backend (backend/src/modules/goals/model.rs). */
export const GOAL_TITLE_MAX = 80
export const GOAL_DESCRIPTION_MAX = 280
export const GOAL_EVIDENCE_MAX = 500
export const GOAL_TARGET_MIN = USDC_UNIT
export const GOAL_TARGET_MAX = 100_000n * USDC_UNIT
/** Smallest contribution: one cent (amounts are whole cents). */
export const GOAL_CONTRIBUTION_MIN = USDC_UNIT / 100n
export const GOAL_MIN_DURATION_S = 2 * 60
export const GOAL_MAX_DURATION_S = 90 * 24 * 60 * 60

/**
 * Highest fee a prepared goal transaction may offer: 10 XLM, the same cap the
 * backend puts on its own transactions (MAX_PLATFORM_FEE_STROOPS in
 * backend/src/modules/goals/verify.rs). A contract call costs well under 1 XLM.
 */
const MAX_GOAL_TX_FEE_STROOPS = 100_000_000n

/**
 * How long after its `maxTime` the backend keeps waiting for a wallet
 * transaction before it forgets it (LANDING_GRACE_SECS in
 * backend/src/modules/goals/service.rs). Past that it can no longer land.
 */
const LANDING_GRACE_S = 2 * 60

/** Trustless Work keeps 0.3% of what the escrow pays out, on release and on refund. */
const TRUSTLESS_FEE_PER_MILLE = 3n

/** What reaches the creator (release) or a contributor (refund) out of `amount`. */
export function afterTrustlessFee(amount: bigint): bigint {
  return amount - (amount * TRUSTLESS_FEE_PER_MILLE) / 1000n
}

/** What is left to reach the target (never negative). */
export function goalRemaining(goal: Goal): bigint {
  const left = goal.target - goal.raised
  return left > 0n ? left : 0n
}

/** Whether the goal still takes contributions: active and before its deadline. */
export function goalOpen(goal: Goal, now: number = Date.now()): boolean {
  return goal.status === 'active' && now < goal.deadline.getTime() && goalRemaining(goal) > 0n
}

// ------------------------------------------------------------------ errors

/** Thrown before preparing anything when the wallet is Cavos. */
export class GoalNeedsBrowserWalletError extends Error {
  constructor() {
    super('goals: Cavos cannot sign transactions built by Trustless Work; connect a browser wallet like Freighter')
    this.name = 'GoalNeedsBrowserWalletError'
  }
}

/** Thrown before signing when the backend prepared a transaction for another network. */
export class GoalNetworkError extends Error {
  constructor(got: string) {
    super(`goals: the backend prepared a transaction for "${got}", the app uses "${NETWORK_PASSPHRASE}"`)
    this.name = 'GoalNetworkError'
  }
}

/**
 * Thrown before signing when the transaction the backend prepared is not the
 * one the person asked for (another payer, contract or amount). Nothing is
 * signed: the backend checks the same, but the wallet must not trust it blindly.
 */
export class GoalTxMismatchError extends Error {
  constructor(reason: string, cause?: unknown) {
    super(`goals: the prepared transaction does not match the request: ${reason}`, { cause })
    this.name = 'GoalTxMismatchError'
  }
}

/** The three signed goal actions. */
export type GoalTxKind = 'create' | 'contribute' | 'complete'

/** A transaction signed by the wallet, ready to send (again). */
export interface SignedGoalTx {
  kind: GoalTxKind
  goalId: number
  /** The transaction hash (hex): also what a contribution lists as `txHash`. */
  transactionId: string
  signedXdr: string
  /** Unix seconds after which the network refuses it; 0 when it never expires. */
  maxTime: number
}

/**
 * When a signed transaction that never confirmed can be dropped (ms since the
 * epoch): once it can no longer land, `LANDING_GRACE_S` after its `maxTime`.
 * `null` when it never expires: it can only be sent again until the backend
 * gives a definite answer, since dropping it could pay or deploy twice.
 */
export function goalTxDiscardableAt(signed: SignedGoalTx): number | null {
  return signed.maxTime > 0 ? (signed.maxTime + LANDING_GRACE_S) * 1000 : null
}

/**
 * The signed transaction may or may not have landed: the send failed in a way
 * that is not a definite "no" (502 `chain_error`, 429, a network error, a
 * 5xx). Sending the same `signed` again is safe: the backend looks the hash up
 * on-chain first, so it never lands twice.
 */
export class GoalTxUnconfirmedError extends Error {
  readonly signed: SignedGoalTx

  constructor(signed: SignedGoalTx, cause: unknown) {
    super(`goals: transaction ${signed.transactionId} was signed but its sending is not confirmed`, { cause })
    this.name = 'GoalTxUnconfirmedError'
    this.signed = signed
  }
}

/**
 * Backend answers to a send that mean the transaction did not and will not
 * land as sent (failed on-chain, not the prepared one, unknown id, the goal no
 * longer allows it, gone). Anything else keeps the signed XDR for a resend.
 */
const DEFINITE_REJECTIONS: ReadonlySet<ApiErrorCode | 'unexpected'> = new Set<ApiErrorCode>([
  'transaction_failed',
  'invalid_transaction',
  'transaction_not_found',
  'goal_conflict',
  'invalid_goal',
  'goal_not_found',
  'payload_too_large',
])

/**
 * Backend answers to sending a signed transaction again that mean it can never
 * land: it failed on-chain, it is not the prepared one, the backend no longer
 * knows it (it expired) or its goal is gone. Any other answer (a
 * `goal_conflict` included: an earlier send may still be in the mempool) keeps
 * it for another resend.
 */
const DEAD_ON_RESEND: ReadonlySet<ApiErrorCode | 'unexpected'> = new Set<ApiErrorCode>([
  'transaction_failed',
  'invalid_transaction',
  'transaction_not_found',
  'goal_not_found',
])

/** Whether `err`, thrown by `resendGoalTx`, means the signed transaction can be dropped. */
export function goalTxDeadOnResend(err: unknown): boolean {
  return err instanceof ApiError && DEAD_ON_RESEND.has(err.code)
}

// ------------------------------------------------------------------ pending

/**
 * A signed transaction that never confirmed is kept in sessionStorage, one per
 * creator page and wallet (a page runs one goal action at a time), so a reload
 * or a visit to another page does not lose it and lead to signing a second one.
 */
const PENDING_KEY_PREFIX = 'coc.goalTx'

function pendingKey(handle: string, address: string): string {
  return `${PENDING_KEY_PREFIX}:${handle}:${address}`
}

const KINDS: readonly string[] = ['create', 'contribute', 'complete'] satisfies GoalTxKind[]

function toSignedGoalTx(value: unknown): SignedGoalTx | null {
  if (typeof value !== 'object' || value === null) return null
  const v = value as Record<string, unknown>
  const ok =
    typeof v.kind === 'string' &&
    KINDS.includes(v.kind) &&
    Number.isSafeInteger(v.goalId) &&
    typeof v.transactionId === 'string' &&
    typeof v.signedXdr === 'string' &&
    Number.isSafeInteger(v.maxTime) &&
    (v.maxTime as number) >= 0
  if (!ok) return null
  return {
    kind: v.kind as GoalTxKind,
    goalId: v.goalId as number,
    transactionId: v.transactionId as string,
    signedXdr: v.signedXdr as string,
    maxTime: v.maxTime as number,
  }
}

/** The signed transaction waiting on this page for this wallet, or null. A broken entry is logged and removed. */
export function loadPendingGoalTx(handle: string, address: string): SignedGoalTx | null {
  const key = pendingKey(handle, address)
  let raw: string | null
  try {
    raw = sessionStorage.getItem(key)
  } catch (err) {
    console.error(`[goal] reading ${key} from sessionStorage failed; no waiting transaction restored`, err)
    return null
  }
  if (raw === null) return null
  let parsed: unknown = null
  let parseError: unknown = null
  try {
    parsed = JSON.parse(raw)
  } catch (err) {
    parseError = err
  }
  const signed = toSignedGoalTx(parsed)
  if (!signed) {
    console.error(`[goal] ${key} in sessionStorage is not a signed goal transaction; removing it`, raw, parseError)
    storePendingGoalTx(handle, address, null)
  }
  return signed
}

/**
 * Keeps (`signed`) or forgets (null) the waiting transaction of this page and
 * wallet. A storage failure is logged: the transaction still waits in memory,
 * it just does not survive a reload.
 */
export function storePendingGoalTx(handle: string, address: string, signed: SignedGoalTx | null): void {
  const key = pendingKey(handle, address)
  try {
    if (signed) sessionStorage.setItem(key, JSON.stringify(signed))
    else sessionStorage.removeItem(key)
  } catch (err) {
    console.error(`[goal] ${signed ? 'saving' : 'removing'} ${key} in sessionStorage failed`, err)
  }
}

// ------------------------------------------------------------------ actions

/** What the creator types in the new goal form, already checked and converted. */
export interface GoalDraft {
  title: string
  description: string
  target: bigint
  /** Unix seconds. */
  deadline: number
}

/** Deploys the escrow of a new goal, signed by the creator. Resolves to the new (active) goal. */
export function createGoal(wallet: Wallet, handle: string, draft: GoalDraft, onPhase: PhaseListener): Promise<Goal> {
  return run(wallet, { kind: 'create' }, () => prepareGoal(handle, draft), onPhase)
}

/** Funds `goal` with `amount` token units from the wallet. Resolves to the goal with it counted. */
export function contributeToGoal(wallet: Wallet, goal: Goal, amount: bigint, onPhase: PhaseListener): Promise<Goal> {
  return run(
    wallet,
    { kind: 'contribute', escrowId: goal.escrowId, amount },
    () => prepareContribution(goal.id, wallet.address, amount),
    onPhase,
  )
}

/**
 * Marks a fully funded goal as reached, signed by the creator. The backend
 * then approves and releases the escrow on its own.
 */
export function completeGoal(wallet: Wallet, goal: Goal, evidence: string, onPhase: PhaseListener): Promise<Goal> {
  const trimmed = evidence.trim()
  return run(
    wallet,
    { kind: 'complete', escrowId: goal.escrowId, creator: goal.creator },
    () => prepareCompletion(goal.id, trimmed.length > 0 ? trimmed : null),
    onPhase,
  )
}

/** Sends a transaction that already was signed again (after a `GoalTxUnconfirmedError`). */
export async function resendGoalTx(signed: SignedGoalTx, onPhase: PhaseListener): Promise<Goal> {
  onPhase('sending')
  return submit(signed)
}

/** What the prepared transaction must do, checked before the wallet signs it. */
export type ExpectedGoalTx =
  | { kind: 'create' }
  | { kind: 'contribute'; escrowId: string | null; amount: bigint }
  | { kind: 'complete'; escrowId: string | null; creator: string }

async function run(wallet: Wallet, expected: ExpectedGoalTx, prepare: () => Promise<PreparedGoalTx>, onPhase: PhaseListener): Promise<Goal> {
  if (wallet.kind === 'cavos') throw new GoalNeedsBrowserWalletError()
  onPhase('preparing')
  const prepared = await prepare()
  if (prepared.networkPassphrase !== NETWORK_PASSPHRASE) throw new GoalNetworkError(prepared.networkPassphrase)
  const maxTime = checkPrepared(prepared, wallet.address, expected)
  onPhase('signing')
  const signedXdr = await wallet.signTransaction(prepared.unsignedXdr)
  onPhase('sending')
  return submit({ kind: expected.kind, goalId: prepared.goalId, transactionId: prepared.transactionId, signedXdr, maxTime })
}

/**
 * Throws a `GoalTxMismatchError` unless the prepared transaction is a single
 * contract call paid by `source`, with the id the backend gave it and a fee of
 * at most `MAX_GOAL_TX_FEE_STROOPS`. A contribution or a completion must also
 * expire (`maxTime` > 0, the backend caps it before the deadline) and call the
 * goal's escrow: `fund_escrow` with `source` and `amount` among its arguments,
 * or `change_milestone_status` with the creator among them (matched by value,
 * as the backend does in `check_fund_call` and `check_complete_call`). The
 * deploy of a new escrow goes through Trustless Work's own deployer, so only
 * its payer, fee and shape are checked. Returns its `maxTime` (unix seconds,
 * 0 when it never expires).
 */
export function checkPrepared(prepared: PreparedGoalTx, source: string, expected: ExpectedGoalTx): number {
  let tx
  try {
    tx = TransactionBuilder.fromXDR(prepared.unsignedXdr, NETWORK_PASSPHRASE)
  } catch (err) {
    throw new GoalTxMismatchError('its XDR is not a transaction envelope', err)
  }
  if (tx instanceof FeeBumpTransaction) throw new GoalTxMismatchError('it is a fee bump')
  const hash = Array.from(tx.hash(), (byte) => byte.toString(16).padStart(2, '0')).join('')
  if (hash !== prepared.transactionId) throw new GoalTxMismatchError(`its hash is ${hash}, the backend said ${prepared.transactionId}`)
  if (tx.source !== source) throw new GoalTxMismatchError(`it is paid by ${tx.source}, not by the wallet ${source}`)
  const fee = BigInt(tx.fee)
  if (fee > MAX_GOAL_TX_FEE_STROOPS) throw new GoalTxMismatchError(`its fee ${fee} is above ${MAX_GOAL_TX_FEE_STROOPS} stroops`)
  const maxTime = Number(tx.timeBounds?.maxTime ?? '0')
  if (!Number.isSafeInteger(maxTime) || maxTime < 0) throw new GoalTxMismatchError(`its maxTime ${tx.timeBounds?.maxTime} is not a time`)
  if (tx.operations.length !== 1) throw new GoalTxMismatchError(`it has ${tx.operations.length} operations, not 1`)
  const [op] = tx.operations
  if (op.type !== 'invokeHostFunction') throw new GoalTxMismatchError(`its operation is ${op.type}, not invokeHostFunction`)
  if (op.source !== undefined && op.source !== source) throw new GoalTxMismatchError(`its operation runs as ${op.source}`)
  if (expected.kind === 'create') return maxTime
  if (maxTime === 0) throw new GoalTxMismatchError('it never expires (maxTime 0)')

  if (op.func.switch().name !== 'hostFunctionTypeInvokeContract')
    throw new GoalTxMismatchError(`its host function is ${op.func.switch().name}, not a contract call`)
  const call = op.func.invokeContract()
  const contract = decoded('its contract address', () => Address.fromScAddress(call.contractAddress()).toString())
  if (expected.escrowId === null || contract !== expected.escrowId)
    throw new GoalTxMismatchError(`it calls ${contract}, not the goal's escrow ${expected.escrowId ?? '(none)'}`)

  const fn = call.functionName().toString()
  const args = call.args()
  if (expected.kind === 'complete') {
    if (fn !== 'change_milestone_status') throw new GoalTxMismatchError(`it calls ${fn}, not change_milestone_status`)
    if (!args.some((arg) => isAddress(arg, expected.creator)))
      throw new GoalTxMismatchError(`no argument is the creator ${expected.creator}`)
    return maxTime
  }

  if (fn !== 'fund_escrow') throw new GoalTxMismatchError(`it calls ${fn}, not fund_escrow`)
  if (!args.some((arg) => isAddress(arg, source))) throw new GoalTxMismatchError(`no argument is the contributor ${source}`)
  if (!args.some((arg) => isI128(arg, expected.amount)))
    throw new GoalTxMismatchError(`no i128 argument is the amount ${expected.amount}`)
  return maxTime
}

/** Runs an XDR decode; a value that does not decode is a mismatch, never an unexpected crash. */
function decoded<T>(what: string, decode: () => T): T {
  try {
    return decode()
  } catch (err) {
    throw new GoalTxMismatchError(`${what} does not decode`, err)
  }
}

function isAddress(arg: xdr.ScVal, address: string): boolean {
  return arg.switch().name === 'scvAddress' && decoded('an address argument', () => Address.fromScVal(arg).toString()) === address
}

function isI128(arg: xdr.ScVal, amount: bigint): boolean {
  return arg.switch().name === 'scvI128' && decoded('an i128 argument', () => scValToNative(arg)) === amount
}

async function submit(signed: SignedGoalTx): Promise<Goal> {
  try {
    return await submitGoalTransaction(signed.transactionId, signed.signedXdr)
  } catch (err) {
    if (err instanceof ApiError && DEFINITE_REJECTIONS.has(err.code)) throw err
    throw new GoalTxUnconfirmedError(signed, err)
  }
}

// ------------------------------------------------------------------ messages

export type GoalErrorKey = keyof Messages['goalErrors']

/** Maps a failed goal action to a translatable message. */
export function goalErrorKey(err: unknown): GoalErrorKey {
  if (err instanceof GoalNeedsBrowserWalletError) return 'needsBrowserWallet'
  if (err instanceof GoalNetworkError) return 'network'
  if (err instanceof GoalTxMismatchError) return 'mismatch'
  if (err instanceof GoalTxUnconfirmedError) {
    return err.cause instanceof ApiError && err.cause.code === 'rate_limited' ? 'rateLimited' : 'unconfirmed'
  }
  if (err instanceof ApiError) {
    switch (err.code) {
      case 'goals_unavailable':
        return 'unavailable'
      case 'invalid_goal':
      case 'payload_too_large':
        return 'invalid'
      case 'goal_conflict':
        return 'conflict'
      case 'trustless_work_error':
        return 'trustlessWork'
      case 'transaction_failed':
        return 'failed'
      case 'invalid_transaction':
      case 'transaction_not_found':
        return 'stale'
      case 'creator_not_found':
      case 'goal_not_found':
        return 'missing'
      case 'rate_limited':
        return 'rateLimited'
      default:
        return 'generic'
    }
  }
  if (isWalletRejection(err)) return 'rejected'
  return 'generic'
}
