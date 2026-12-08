import { ApiError, getJson, int, list, nullableStr, postJson, record, seg, str, unixDate, units } from './client'
import type { Json } from './client'

// Goals with a Trustless Work escrow (docs/decisiones/0011), served by
// backend/src/modules/goals. Every write is two calls: a prepare that returns
// an unsigned transaction, and a submit with the transaction signed by the
// wallet (services/goals.ts runs both).

/** `draft` never reaches the API: goals are listed once their escrow is deployed. */
export type GoalStatus = 'active' | 'completed' | 'released' | 'refunding' | 'refunded' | 'expired'

const STATUSES: readonly string[] = [
  'active',
  'completed',
  'released',
  'refunding',
  'refunded',
  'expired',
] satisfies GoalStatus[]

export interface GoalContribution {
  contributor: string
  amount: bigint
  txHash: string
  at: Date
}

export interface Goal {
  id: number
  handle: string
  /** Creator's wallet: receives the funds on release. */
  creator: string
  title: string
  description: string
  target: bigint
  /** Sum of the confirmed contributions. */
  raised: bigint
  /** Distinct contributor wallets. */
  contributors: number
  contributionCount: number
  deadline: Date
  status: GoalStatus
  /** Trustless Work escrow contract (C...). */
  escrowId: string | null
  evidence: string | null
  createdAt: Date
  releaseTxHash: string | null
  refundTxHash: string | null
  /** Newest first, at most 50 (the totals count all of them). */
  contributions: GoalContribution[]
}

/** A transaction the backend prepared for a wallet to sign. */
export interface PreparedGoalTx {
  goalId: number
  /** Where the signed XDR goes: `POST /api/goal-transactions/{transactionId}`. */
  transactionId: string
  unsignedXdr: string
  networkPassphrase: string
}

/** Body of `POST /api/creators/{handle}/goal`. Amounts in token units, whole cents. */
export interface NewGoalBody {
  title: string
  description: string
  target: bigint
  /** Unix seconds. */
  deadline: number
}

function status(obj: Json): GoalStatus {
  const v = str(obj, 'status')
  if (!STATUSES.includes(v)) throw new ApiError(200, 'unexpected', `API response: "status" is not a goal status (${v})`)
  return v as GoalStatus
}

function toContribution(value: unknown): GoalContribution {
  const obj = record(value, 'contribution')
  return {
    contributor: str(obj, 'contributor'),
    amount: units(obj, 'amount'),
    txHash: str(obj, 'txHash'),
    at: unixDate(obj, 'createdAt'),
  }
}

function toGoal(body: unknown): Goal {
  const obj = record(body, 'goal')
  return {
    id: int(obj, 'id'),
    handle: str(obj, 'handle'),
    creator: str(obj, 'creator'),
    title: str(obj, 'title'),
    description: str(obj, 'description'),
    target: units(obj, 'target'),
    raised: units(obj, 'raised'),
    contributors: int(obj, 'contributors'),
    contributionCount: int(obj, 'contributionCount'),
    deadline: unixDate(obj, 'deadline'),
    status: status(obj),
    escrowId: nullableStr(obj, 'escrowId'),
    evidence: nullableStr(obj, 'evidence'),
    createdAt: unixDate(obj, 'createdAt'),
    releaseTxHash: nullableStr(obj, 'releaseTxHash'),
    refundTxHash: nullableStr(obj, 'refundTxHash'),
    contributions: list(obj, 'contributions').map(toContribution),
  }
}

function toPrepared(body: unknown): PreparedGoalTx {
  const obj = record(body, 'prepared transaction')
  return {
    goalId: int(obj, 'goalId'),
    transactionId: str(obj, 'transactionId'),
    unsignedXdr: str(obj, 'unsignedXdr'),
    networkPassphrase: str(obj, 'networkPassphrase'),
  }
}

/**
 * `GET /api/creators/{handle}/goal`: the creator's newest goal, or `undefined`
 * if they never had one (404 `goal_not_found`). Reads work even when goals are
 * off on the server; any other failure rejects.
 */
export async function fetchCurrentGoal(handle: string): Promise<Goal | undefined> {
  try {
    return toGoal(await getJson(`/api/creators/${seg(handle)}/goal`))
  } catch (err) {
    if (err instanceof ApiError && err.code === 'goal_not_found') return undefined
    throw err
  }
}

/** `GET /api/goals/{id}` */
export async function fetchGoal(id: number): Promise<Goal> {
  return toGoal(await getJson(`/api/goals/${id}`))
}

/** `POST /api/creators/{handle}/goal`: the escrow deploy, for the creator to sign. */
export async function prepareGoal(handle: string, goal: NewGoalBody): Promise<PreparedGoalTx> {
  const body = { title: goal.title, description: goal.description, target: goal.target.toString(), deadline: goal.deadline }
  return toPrepared(await postJson(`/api/creators/${seg(handle)}/goal`, body))
}

/** `POST /api/goals/{id}/contribute`: the funding, for `contributor` to sign. */
export async function prepareContribution(goalId: number, contributor: string, amount: bigint): Promise<PreparedGoalTx> {
  return toPrepared(await postJson(`/api/goals/${goalId}/contribute`, { contributor, amount: amount.toString() }))
}

/** `POST /api/goals/{id}/complete`: "goal reached", for the creator to sign. */
export async function prepareCompletion(goalId: number, evidence: string | null): Promise<PreparedGoalTx> {
  return toPrepared(await postJson(`/api/goals/${goalId}/complete`, evidence ? { evidence } : {}))
}

/**
 * `POST /api/goal-transactions/{id}`: sends the signed transaction and returns
 * the goal once it landed. A 502 `chain_error` means it did not confirm in
 * time; sending the same signed XDR again is safe.
 */
export async function submitGoalTransaction(transactionId: string, signedXdr: string): Promise<Goal> {
  return toGoal(await postJson(`/api/goal-transactions/${seg(transactionId)}`, { signedXdr }))
}
