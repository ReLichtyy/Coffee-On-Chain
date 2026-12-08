import { Account, Address, Asset, Keypair, nativeToScVal, Operation, StrKey, TransactionBuilder } from '@stellar/stellar-sdk'
import type { Transaction, xdr } from '@stellar/stellar-sdk'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { ApiError } from '../api/client'
import type { ApiErrorCode } from '../api/client'
import { submitGoalTransaction } from '../api/goals'
import type { Goal, PreparedGoalTx } from '../api/goals'
import { NETWORK_PASSPHRASE } from '../config'
import {
  checkPrepared,
  goalErrorKey,
  goalTxDeadOnResend,
  goalTxDiscardableAt,
  GoalTxMismatchError,
  GoalTxUnconfirmedError,
  resendGoalTx,
} from './goals'
import type { SignedGoalTx } from './goals'

vi.mock('../api/goals', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../api/goals')>()),
  submitGoalTransaction: vi.fn(),
}))

const randomContract = () => StrKey.encodeContract(Keypair.random().rawPublicKey())

const wallet = Keypair.random().publicKey()
const creator = Keypair.random().publicKey()
const escrowId = randomContract()
const amount = 25_000_000n
/** Unix seconds a contribution expires at. */
const maxTime = 2_000_000_000

function fundOp(opts: { contract?: string; contributor?: string; value?: bigint; source?: string } = {}): xdr.Operation {
  return Operation.invokeContractFunction({
    contract: opts.contract ?? escrowId,
    function: 'fund_escrow',
    args: [new Address(opts.contributor ?? wallet).toScVal(), nativeToScVal(opts.value ?? amount, { type: 'i128' })],
    source: opts.source,
  })
}

function completeOp(who: string = creator): xdr.Operation {
  return Operation.invokeContractFunction({
    contract: escrowId,
    function: 'change_milestone_status',
    args: [nativeToScVal('0', { type: 'string' }), new Address(who).toScVal()],
  })
}

function buildTx(opts: { source?: string; fee?: string; ops?: xdr.Operation[]; expires?: number } = {}): Transaction {
  const builder = new TransactionBuilder(new Account(opts.source ?? wallet, '1'), {
    fee: opts.fee ?? '100000',
    networkPassphrase: NETWORK_PASSPHRASE,
  })
  for (const op of opts.ops ?? [fundOp()]) builder.addOperation(op)
  const expires = opts.expires ?? maxTime
  if (expires === 0) builder.setTimeout(0)
  else builder.setTimebounds(0, expires)
  return builder.build()
}

const hex = (bytes: Uint8Array) => Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('')

function prepared(tx: Transaction, transactionId: string = hex(tx.hash())): PreparedGoalTx {
  return { goalId: 7, transactionId, unsignedXdr: tx.toXDR(), networkPassphrase: NETWORK_PASSPHRASE }
}

const contribute = { kind: 'contribute', escrowId, amount } as const

function mismatch(fn: () => unknown): string {
  try {
    fn()
  } catch (err) {
    expect(err).toBeInstanceOf(GoalTxMismatchError)
    return (err as Error).message
  }
  throw new Error('expected a GoalTxMismatchError, nothing was thrown')
}

describe('checkPrepared', () => {
  it('accepts the contribution the person asked for and returns its maxTime', () => {
    expect(checkPrepared(prepared(buildTx()), wallet, contribute)).toBe(maxTime)
  })

  it('rejects a transaction paid by another account', () => {
    const other = Keypair.random().publicKey()
    expect(mismatch(() => checkPrepared(prepared(buildTx({ source: other })), wallet, contribute))).toMatch(/paid by/)
  })

  it('rejects an operation that runs as another account', () => {
    const other = Keypair.random().publicKey()
    expect(mismatch(() => checkPrepared(prepared(buildTx({ ops: [fundOp({ source: other })] })), wallet, contribute))).toMatch(
      /runs as/,
    )
  })

  it('rejects two operations', () => {
    expect(mismatch(() => checkPrepared(prepared(buildTx({ ops: [fundOp(), fundOp()] })), wallet, contribute))).toMatch(
      /2 operations/,
    )
  })

  it('rejects a call to another contract', () => {
    const tx = buildTx({ ops: [fundOp({ contract: randomContract() })] })
    expect(mismatch(() => checkPrepared(prepared(tx), wallet, contribute))).toMatch(/not the goal's escrow/)
  })

  it('rejects another amount', () => {
    const tx = buildTx({ ops: [fundOp({ value: amount + 1n })] })
    expect(mismatch(() => checkPrepared(prepared(tx), wallet, contribute))).toMatch(/amount/)
  })

  it('rejects funding on behalf of another contributor', () => {
    const tx = buildTx({ ops: [fundOp({ contributor: Keypair.random().publicKey() })] })
    expect(mismatch(() => checkPrepared(prepared(tx), wallet, contribute))).toMatch(/contributor/)
  })

  it('rejects a fee above 10 XLM', () => {
    expect(mismatch(() => checkPrepared(prepared(buildTx({ fee: '100000001' })), wallet, contribute))).toMatch(/fee/)
    // Exactly the cap is fine.
    expect(checkPrepared(prepared(buildTx({ fee: '100000000' })), wallet, contribute)).toBe(maxTime)
  })

  it('rejects a hash that is not the id the backend gave', () => {
    expect(mismatch(() => checkPrepared(prepared(buildTx(), 'ab'.repeat(32)), wallet, contribute))).toMatch(/hash/)
  })

  it('rejects a contribution that never expires', () => {
    expect(mismatch(() => checkPrepared(prepared(buildTx({ expires: 0 })), wallet, contribute))).toMatch(/never expires/)
  })

  it('rejects an operation that is not a contract call', () => {
    const payment = Operation.payment({ destination: creator, asset: Asset.native(), amount: '1' })
    expect(mismatch(() => checkPrepared(prepared(buildTx({ ops: [payment] })), wallet, contribute))).toMatch(
      /payment, not invokeHostFunction/,
    )
  })

  it('rejects an XDR that is not a transaction envelope', () => {
    const bad = { goalId: 7, transactionId: '00', unsignedXdr: 'not xdr', networkPassphrase: NETWORK_PASSPHRASE }
    expect(mismatch(() => checkPrepared(bad, wallet, contribute))).toMatch(/not a transaction envelope/)
  })

  it('accepts a completion that names the creator, and rejects one that does not', () => {
    const complete = { kind: 'complete', escrowId, creator } as const
    expect(checkPrepared(prepared(buildTx({ ops: [completeOp()] })), wallet, complete)).toBe(maxTime)
    const tx = buildTx({ ops: [completeOp(Keypair.random().publicKey())] })
    expect(mismatch(() => checkPrepared(prepared(tx), wallet, complete))).toMatch(/creator/)
  })

  it('checks only payer, fee and shape for the deploy of a new escrow (which may never expire)', () => {
    const tx = buildTx({ ops: [fundOp({ contract: randomContract() })], expires: 0 })
    expect(checkPrepared(prepared(tx), wallet, { kind: 'create' })).toBe(0)
    expect(mismatch(() => checkPrepared(prepared(buildTx({ source: creator })), wallet, { kind: 'create' }))).toMatch(/paid by/)
  })
})

describe('goalTxDiscardableAt', () => {
  const signed = (maxTime: number): SignedGoalTx => ({ kind: 'contribute', goalId: 1, transactionId: 'aa', signedXdr: 'x', maxTime })

  it('is two minutes after maxTime, in ms', () => {
    expect(goalTxDiscardableAt(signed(1_000))).toBe(1_120_000)
  })

  it('is null for a transaction that never expires', () => {
    expect(goalTxDiscardableAt(signed(0))).toBeNull()
  })
})

describe('sending a signed transaction', () => {
  const signed: SignedGoalTx = { kind: 'contribute', goalId: 1, transactionId: 'cd'.repeat(32), signedXdr: 'signed', maxTime }
  const submit = vi.mocked(submitGoalTransaction)
  const api = (code: ApiErrorCode, status = 400) => new ApiError(status, code, code)

  beforeEach(() => {
    submit.mockReset()
  })

  it('resolves to the goal the backend returns', async () => {
    const goal = { id: 1 } as Goal
    submit.mockResolvedValue(goal)
    await expect(resendGoalTx(signed, () => {})).resolves.toBe(goal)
    expect(submit).toHaveBeenCalledWith(signed.transactionId, signed.signedXdr)
  })

  it.each<ApiErrorCode>([
    'transaction_failed',
    'invalid_transaction',
    'transaction_not_found',
    'goal_conflict',
    'invalid_goal',
    'goal_not_found',
    'payload_too_large',
  ])('passes the definite rejection %s through as is', async (code) => {
    const err = api(code)
    submit.mockRejectedValue(err)
    await expect(resendGoalTx(signed, () => {})).rejects.toBe(err)
  })

  it.each<[string, unknown]>([
    ['chain_error', api('chain_error', 502)],
    ['rate_limited', api('rate_limited', 429)],
    ['internal', api('internal', 500)],
    ['an unexpected answer', new ApiError(502, 'unexpected', 'proxy page')],
    ['a network error', new TypeError('Failed to fetch')],
  ])('keeps the signed transaction for a resend after %s', async (_, cause) => {
    submit.mockRejectedValue(cause)
    const err = await resendGoalTx(signed, () => {}).catch((e: unknown) => e)
    expect(err).toBeInstanceOf(GoalTxUnconfirmedError)
    expect((err as GoalTxUnconfirmedError).signed).toBe(signed)
    expect((err as GoalTxUnconfirmedError).cause).toBe(cause)
  })

  it('tells a rate limit apart from other unconfirmed sends', () => {
    expect(goalErrorKey(new GoalTxUnconfirmedError(signed, api('rate_limited', 429)))).toBe('rateLimited')
    expect(goalErrorKey(new GoalTxUnconfirmedError(signed, api('chain_error', 502)))).toBe('unconfirmed')
  })
})

describe('goalTxDeadOnResend', () => {
  it.each<ApiErrorCode>(['transaction_failed', 'invalid_transaction', 'transaction_not_found', 'goal_not_found'])(
    'drops the transaction after %s',
    (code) => {
      expect(goalTxDeadOnResend(new ApiError(400, code, code))).toBe(true)
    },
  )

  it.each<ApiErrorCode>(['goal_conflict', 'chain_error', 'rate_limited', 'invalid_goal'])('keeps it after %s', (code) => {
    expect(goalTxDeadOnResend(new ApiError(400, code, code))).toBe(false)
  })

  it('keeps it after anything that is not a backend answer', () => {
    expect(goalTxDeadOnResend(new TypeError('Failed to fetch'))).toBe(false)
  })
})
