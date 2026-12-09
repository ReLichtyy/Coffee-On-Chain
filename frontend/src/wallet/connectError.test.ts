import { describe, expect, it } from 'vitest'
import { connectErrorKey } from './connectError'

describe('connectErrorKey', () => {
  it('reads a page origin the Cavos app does not allow as originNotAllowed, not as a retryable failure', () => {
    // Thrown by the vault (@cavos/kit 0.7.0, startVaultHost) before any sign-in step.
    expect(
      connectErrorKey("kit/vault: add http://localhost:5317 to this app's allowed web origins in the Cavos dashboard"),
    ).toBe('originNotAllowed')
    // The backend's refusal of a Google sign-in, wrapped by the SDK as "kit/auth: <path> -> <status> <body>".
    expect(
      connectErrorKey('kit/auth: /api/oauth/v2/google?nonce=abc -> 400 {"error":"redirect_uri is not registered for this app"}'),
    ).toBe('originNotAllowed')
  })

  it('keeps mapping the enclave sign-in errors', () => {
    expect(connectErrorKey('That code is wrong or has expired. Request a new one.')).toBe('codeRejected')
    expect(connectErrorKey('This email provider is not supported yet.')).toBe('emailUnsupported')
    expect(connectErrorKey('A code was just sent to this address. Wait a minute before requesting another.')).toBe('cooldown')
    expect(connectErrorKey('Too many attempts. Try again in a few minutes.')).toBe('cooldown')
  })

  it('falls back to generic for anything else, including an app Cavos does not know', () => {
    expect(connectErrorKey('kit/auth: this app is not registered with Cavos.')).toBe('generic')
    expect(connectErrorKey('Sign-in is unavailable right now. Try again later.')).toBe('generic')
  })
})
