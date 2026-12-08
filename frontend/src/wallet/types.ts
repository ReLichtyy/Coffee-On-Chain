/**
 * What the app needs from a wallet: who is connected and a way to sign.
 * Every signing path goes through this interface, so pages, services and the
 * contract client never depend on a specific wallet SDK.
 *
 * Adapters:
 * - `stellarWalletsKit.ts`: browser wallets (Freighter, xBull, Albedo, Lobstr)
 *   via Stellar Wallets Kit. The only adapter today.
 * - Cavos (embedded wallet, docs/decisiones/0004) will become the main adapter
 *   once it's integrated. It implements this same interface; nothing above the
 *   adapter changes.
 */
export interface Wallet {
  /** The address of a session that survived a reload, or null if there is none. */
  restore(): Promise<string | null>
  /** Asks the person to pick and unlock a wallet. Rejects if they cancel. */
  connect(): Promise<string>
  disconnect(): Promise<void>
  /** Signs a transaction envelope (base64 XDR) as `address` and returns the signed XDR. */
  signTransaction(xdr: string, address: string): Promise<string>
}
