import { describe, expect, it } from 'vitest'
import { normalizeProfile, profileFieldProblem, profileMessage } from './profile'

describe('profileMessage', () => {
  it('builds the exact text the backend verifies', () => {
    const profile = { displayName: 'Ana', bio: 'Hola\nmundo', avatarUrl: 'https://x.example/a.png' }
    expect(profileMessage('ana', profile, 1765000000)).toBe(
      'CoffeeOnChain profile update\nhandle:ana\nname:Ana\navatar:https://x.example/a.png\nts:1765000000\nbio:Hola\nmundo',
    )
  })

  it('leaves empty fields empty after the colon, with no trailing newline', () => {
    const profile = { displayName: null, bio: null, avatarUrl: null }
    expect(profileMessage('ana', profile, 7)).toBe('CoffeeOnChain profile update\nhandle:ana\nname:\navatar:\nts:7\nbio:')
  })
})

describe('normalizeProfile', () => {
  it('trims every field and turns blank into null', () => {
    expect(normalizeProfile({ displayName: '  Ana ', bio: ' \n ', avatarUrl: '' })).toEqual({
      displayName: 'Ana',
      bio: null,
      avatarUrl: null,
    })
  })
})

describe('profileFieldProblem', () => {
  const ok = { displayName: 'Ana', bio: 'Line one\nLine two', avatarUrl: null }

  it('passes a plain profile with line breaks in the bio', () => {
    expect(profileFieldProblem(ok)).toBeNull()
  })

  it('rejects a name that looks like a handle or hides characters', () => {
    expect(profileFieldProblem({ ...ok, displayName: '@ana' })).toBe('nameAt')
    expect(profileFieldProblem({ ...ok, displayName: 'A​na' })).toBe('nameHidden')
  })

  it('rejects control and formatting characters in the bio, other than line breaks', () => {
    expect(profileFieldProblem({ ...ok, bio: 'tab\there' })).toBe('bioHidden')
    expect(profileFieldProblem({ ...ok, bio: 'bidi‮override' })).toBe('bioHidden')
  })
})
