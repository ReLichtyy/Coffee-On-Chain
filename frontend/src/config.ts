/** CoffeeOnChain contract deployed on testnet (see docs/arquitectura.md). */
const fallbackContractId = 'CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG'
const envContractId = import.meta.env.VITE_CONTRACT_ID as string | undefined
export const CONTRACT_ID = envContractId && envContractId.length > 0 ? envContractId : fallbackContractId

/**
 * Ledger the wall starts reading events from: the contract's deploy ledger.
 * If the contract is redeployed, update it together with CONTRACT_ID.
 */
export const CONTRACT_START_LEDGER = 6_086_000

export const RPC_URL = 'https://soroban-testnet.stellar.org'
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
export const contractUrl = () => `${EXPLORER}/contract/${CONTRACT_ID}`

export const MESSAGE_MAX = 140
export const GITHUB_URL = 'https://github.com/ReLichtyy/Coffee-On-Chain'
