import type { xdr } from '@stellar/stellar-sdk'

/**
 * What the app needs from a connected wallet. Every on-chain write goes
 * through this interface, so pages, services and the contract client never
 * depend on a specific wallet SDK.
 *
 * Adapters:
 * - `stellarWalletsKit.ts`: browser wallets (Freighter, xBull, Albedo, Lobstr)
 *   via Stellar Wallets Kit. The person signs and their account pays the fees.
 * - `cavos.ts`: Cavos embedded wallet (docs/decisiones/0004), signed in with
 *   email or Google. The Cavos relayer pays fees and reserves, so it exposes
 *   `sponsored` and the services use that path instead of signing XDR.
 *
 * Signing in and out is each adapter's own business (see `useWallet.tsx`).
 */
export interface Wallet {
  readonly kind: WalletKind
  readonly address: string
  /** Signs a transaction envelope (base64 XDR) and returns the signed XDR. The account pays the fee. */
  signTransaction(xdr: string): Promise<string>
  /**
   * Present when a relayer pays the fees and reserves for this wallet: the
   * wallet builds and submits the transaction itself and the person needs no XLM.
   */
  readonly sponsored?: SponsoredActions
}

export type WalletKind = 'cavos' | 'extension'

export interface ClassicAsset {
  code: string
  issuer: string
}

export interface ContractInvocation {
  contractId: string
  method: string
  args: xdr.ScVal[]
}

/** On-chain actions a sponsoring relayer submits for the wallet. */
export interface SponsoredActions {
  /** Creates the account on-chain if it doesn't exist yet. Does nothing once it exists. */
  createAccount(): Promise<void>
  /** Adds a trustline to `asset` and returns the confirmed transaction hash. */
  addTrustline(asset: ClassicAsset): Promise<string>
  /** Calls a contract method authorized by this account and returns the submitted transaction hash. */
  invokeContract(call: ContractInvocation): Promise<string>
}
