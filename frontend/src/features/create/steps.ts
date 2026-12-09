import type { Account } from '../../services/account'
import type { Wallet } from '../../wallet'
import type { StepState } from './components/Step'

/**
 * Where the "create your page" wizard stands. Any connected wallet can create a
 * page: a browser wallet signs `register` and pays its fee, a Cavos wallet has
 * the relayer submit it (docs/decisiones/0014).
 *
 * The account step asks for an activated account with the USDC trustline even
 * though `register` moves no USDC: the creator receives their tips as USDC
 * straight into this account, and a transfer to an account without the
 * trustline fails. Better to set it up now than to have the first tip bounce.
 */
export function createSteps(wallet: Pick<Wallet, 'sponsored'> | null, account: Pick<Account, 'exists' | 'hasUsdc'> | null) {
  const walletOk = !!wallet
  const accountOk = walletOk && !!account?.exists && account.hasUsdc
  const states: { wallet: StepState; account: StepState; page: StepState } = {
    wallet: walletOk ? 'done' : 'now',
    account: accountOk ? 'done' : walletOk ? 'now' : 'todo',
    page: accountOk ? 'now' : 'todo',
  }
  return {
    walletOk,
    accountOk,
    /** The wallet pays no network fee: its relayer does (Cavos). */
    sponsored: !!wallet?.sponsored,
    states,
  }
}
