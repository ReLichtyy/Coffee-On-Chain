import { memo, useCallback, useEffect, useMemo } from 'react'
import { CavosProvider, useCavos } from '@cavos/kit/react'
import type { CavosConfig } from '@cavos/kit/react'
import { CAVOS_APP_SALT } from '../config'
import { cavosWallet } from './cavos'
import type { CavosControls } from './cavos'

// Loaded lazily by WalletProvider, only when VITE_CAVOS_APP_ID is set, so the
// Cavos SDK (and the chains it bundles) stays out of the main chunk.
// It renders nothing: it mounts the Cavos provider and reports its state up.
// Docs: https://docs.cavos.xyz/docs/react and https://docs.cavos.xyz/docs/stellar

/** Built once per App ID: a new config object on every render would make the provider start over. */
function cavosConfig(appId: string): CavosConfig {
  return {
    appId,
    chains: ['stellar'],
    network: 'testnet',
    appSalt: CAVOS_APP_SALT,
    // Signing in again with the same email or Google account restores the
    // wallet on a new device (needs social recovery on in the Cavos dashboard).
    socialRecovery: true,
    deviceApproval: 'enclave',
  }
}

function CavosBridge({ appId, onChange }: { appId: string; onChange: (controls: CavosControls) => void }) {
  const config = useMemo(() => cavosConfig(appId), [appId])
  return (
    <CavosProvider config={config}>
      <Reporter onChange={onChange} />
    </CavosProvider>
  )
}

// The WalletProvider re-renders on every report; memo keeps that from re-rendering the SDK provider.
export default memo(CavosBridge)

function Reporter({ onChange }: { onChange: (controls: CavosControls) => void }) {
  const { isAuthenticated, isLoading, authError, wallet, walletStatus, login, sendOtp, verifyOtp, logout } = useCavos()

  const stellar = isAuthenticated && wallet?.chain === 'stellar' ? wallet : null
  const adapter = useMemo(() => (stellar ? cavosWallet(stellar) : null), [stellar])
  const loginWithGoogle = useCallback(() => login('google'), [login])

  useEffect(() => {
    onChange({
      wallet: adapter,
      loading: isLoading,
      error: authError,
      needsDeviceApproval: walletStatus.needsDeviceApproval,
      loginWithGoogle,
      sendEmailCode: sendOtp,
      verifyEmailCode: verifyOtp,
      logout,
    })
  }, [onChange, adapter, isLoading, authError, walletStatus.needsDeviceApproval, loginWithGoogle, sendOtp, verifyOtp, logout])

  return null
}
