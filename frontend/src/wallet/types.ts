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
 *   `sponsored` and the services use that path instead of signing XDR. It
 *   signs messages with its own scheme (`cavos`), not SEP-53.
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
  /**
   * Present when the wallet can sign an arbitrary text. Used to prove who owns
   * a wallet for off-chain actions: editing a page (docs/decisiones/0010) or
   * reading a supporter's exclusive content.
   */
  readonly messageSigner?: MessageSigner
}

/**
 * How a signed message is built, which the backend needs to verify it:
 * - `sep53`: SEP-53 (Freighter and other browser wallets): ed25519 over
 *   sha256("Stellar Signed Message:\n" + message).
 * - `cavos`: the Cavos kit's own: ed25519 over
 *   "Cavos Signed Message:\n" + byte length + "\n" + message.
 */
export type MessageScheme = 'sep53' | 'cavos'

export interface MessageSigner {
  readonly scheme: MessageScheme
  /** Signs `message` with the wallet's address and resolves to the base64 ed25519 signature. Rejects with a `SignMessageError`. */
  sign(message: string): Promise<string>
}

/**
 * The wallet's signer when it signs SEP-53, the scheme the backend checks for
 * page owners (profile and rewards edits). Null otherwise.
 */
export function sep53Signer(wallet: Wallet): MessageSigner | null {
  return wallet.messageSigner?.scheme === 'sep53' ? wallet.messageSigner : null
}

/**
 * Why signing a message failed: the picked wallet does not implement it
 * (Albedo) or cannot sign for this address, the person cancelled, the wallet
 * signed with another account, or anything else. `cause` keeps the wallet's
 * own error.
 */
export class SignMessageError extends Error {
  readonly reason: 'unsupported' | 'rejected' | 'wrongAccount' | 'failed'

  constructor(reason: SignMessageError['reason'], message: string, options?: { cause?: unknown }) {
    super(message, options)
    this.name = 'SignMessageError'
    this.reason = reason
  }
}

/**
 * The text of a wallet failure. Stellar Wallets Kit rejects with plain
 * `{ code, message }` objects, not `Error`s, so `String(err)` would read
 * "[object Object]" and lose the wallet's own words.
 */
export function walletErrorText(err: unknown): string {
  if (err instanceof Error) return err.message
  if (typeof err === 'object' && err !== null && 'message' in err && typeof err.message === 'string') return err.message
  return String(err)
}

/**
 * Whether the person said no in their wallet (closed or declined the prompt).
 * The kit has no error code for it (it uses -1 and -3 for unrelated failures
 * too), so this reads the wallet's text. The one place that decides it.
 */
export function isWalletRejection(err: unknown): boolean {
  return /reject|declin|cancel|denied/i.test(walletErrorText(err))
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
