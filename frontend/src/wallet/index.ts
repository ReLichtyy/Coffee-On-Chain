import { stellarWalletsKit } from './stellarWalletsKit'
import type { Wallet } from './types'

export type { Wallet } from './types'

/** The wallet the app signs with. Swap the adapter here (Cavos later, see types.ts). */
export const wallet: Wallet = stellarWalletsKit
