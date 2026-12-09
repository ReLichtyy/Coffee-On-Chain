import type { Messages } from '../i18n/en'

export type ConnectError = keyof Messages['connect']['errors']

/**
 * Maps a Cavos sign-in error (English text from the SDK) to a translatable key.
 *
 * Texts matched (@cavos/kit 0.7.0):
 * - "kit/vault: add <origin> to this app's allowed web origins in the Cavos
 *   dashboard": the vault refuses a page whose origin the app does not list
 *   (startVaultHost). Every sign-in step starts there, Google and email alike.
 * - "redirect_uri is not registered": the Cavos backend's answer to a Google
 *   sign-in from a URL the app does not list; the SDK puts the response body
 *   in its error ("kit/auth: <path> -> <status> <body>").
 *   Retrying cannot fix either one, so they get their own message.
 * - The rest come from ENCLAVE_LOGIN_ERRORS in the SDK.
 */
export function connectErrorKey(text: string): ConnectError {
  if (/allowed web origins|redirect_uri is not registered/i.test(text)) return 'originNotAllowed'
  if (/wrong or has expired/i.test(text)) return 'codeRejected'
  if (/not supported yet/i.test(text)) return 'emailUnsupported'
  if (/wait a minute|too many attempts/i.test(text)) return 'cooldown'
  return 'generic'
}
