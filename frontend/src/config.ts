import { parseConfigHandle } from './lib/handle'

/** CoffeeOnChain contract deployed on testnet (see docs/arquitectura.md). */
const fallbackContractId = 'CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG'
const envContractId = import.meta.env.VITE_CONTRACT_ID as string | undefined
export const CONTRACT_ID = envContractId && envContractId.length > 0 ? envContractId : fallbackContractId

/**
 * Read API (backend/): creators, wall and stats come from its index of the
 * contract events. In dev the default matches the backend's default PORT; a
 * production build must set VITE_API_URL, or every read would silently go to
 * the visitor's own localhost.
 */
function apiUrl(): string {
  const env = (import.meta.env.VITE_API_URL as string | undefined)?.trim()
  if (env) return env.replace(/\/+$/, '')
  if (import.meta.env.PROD) {
    throw new Error('VITE_API_URL is not set: production builds need the backend URL (see frontend/README.md)')
  }
  return 'http://localhost:8080'
}
export const API_URL = apiUrl()

/**
 * Cavos embedded wallet (docs/decisiones/0004): App ID from the Cavos
 * dashboard. It is public. Without it the app offers browser wallets only.
 */
export const CAVOS_APP_ID: string | null = (import.meta.env.VITE_CAVOS_APP_ID as string | undefined)?.trim() || null
/**
 * Salt Cavos derives every account key from. Never change it: every Cavos user
 * would land on a new, empty wallet (https://docs.cavos.xyz/docs/environments).
 */
export const CAVOS_APP_SALT = 'coffeeonchain'

/**
 * A registered creator the home page links to as a real example. Optional:
 * without it the home page shows no such link (there is no fallback handle,
 * since an unregistered one would land on "doesn't exist").
 */
export const DEMO_HANDLE: string | null = parseConfigHandle(
  'VITE_DEMO_HANDLE',
  import.meta.env.VITE_DEMO_HANDLE as string | undefined,
)

/**
 * Registered testnet creator targeted by the interactive hero tip box on `/`.
 * Uses `VITE_DEMO_HANDLE` when configured, or falls back to the seeded
 * `@cafecito_demo` creator on the default testnet contract so local dev and
 * deploys without `VITE_DEMO_HANDLE` still support live testnet tips.
 */
export const HERO_HANDLE: string | null =
  DEMO_HANDLE ?? (envContractId && envContractId.length > 0 ? null : 'cafecito_demo')

export const RPC_URL ='https://soroban-testnet.stellar.org'
export const HORIZON_URL = 'https://horizon-testnet.stellar.org'
export const NETWORK_PASSPHRASE = 'Test SDF Network ; September 2015'
export const FRIENDBOT_URL = 'https://friendbot.stellar.org'

/** Circle's USDC on testnet. Mainnet uses another issuer: keep it in config. */
export const USDC_CODE = 'USDC'
export const USDC_ISSUER = 'GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5'
export const USDC_FAUCET = 'https://faucet.circle.com'
/** USDC has 7 decimals on Stellar. */
export const USDC_UNIT = 10_000_000n

export const EXPLORER = 'https://stellar.expert/explorer/testnet'
export const txUrl = (hash: string) => `${EXPLORER}/tx/${hash}`
export const accountUrl = (address: string) => `${EXPLORER}/account/${address}`
/** A contract in the explorer: ours by default, or another one (a goal's escrow). */
export const contractUrl = (id: string = CONTRACT_ID) => `${EXPLORER}/contract/${id}`

export const MESSAGE_MAX = 140
export const GITHUB_URL = 'https://github.com/ReLichtyy/Coffee-On-Chain'
