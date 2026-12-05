import { createContext, useCallback, useContext, useEffect, useMemo, useState } from 'react'
import type { ReactNode } from 'react'
import { connectWallet, disconnectWallet, initWallet, storedAddress } from './wallet'

interface WalletState {
  address: string | null
  connecting: boolean
  connect: () => Promise<string | null>
  disconnect: () => Promise<void>
}

const WalletContext = createContext<WalletState | null>(null)

export function WalletProvider({ children }: { children: ReactNode }) {
  const [address, setAddress] = useState<string | null>(null)
  const [connecting, setConnecting] = useState(false)

  useEffect(() => {
    initWallet()
    storedAddress().then(setAddress)
  }, [])

  const connect = useCallback(async () => {
    setConnecting(true)
    try {
      const a = await connectWallet()
      setAddress(a)
      return a
    } catch {
      return null
    } finally {
      setConnecting(false)
    }
  }, [])

  const disconnect = useCallback(async () => {
    await disconnectWallet()
    setAddress(null)
  }, [])

  const value = useMemo(() => ({ address, connecting, connect, disconnect }), [address, connecting, connect, disconnect])
  return <WalletContext.Provider value={value}>{children}</WalletContext.Provider>
}

export function useWallet(): WalletState {
  const ctx = useContext(WalletContext)
  if (!ctx) throw new Error('useWallet must be used inside WalletProvider')
  return ctx
}
