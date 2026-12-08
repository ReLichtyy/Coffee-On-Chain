import { describe, expect, it } from 'vitest'
import type { TipAccent } from './tipLook'
import { accentOf, cardSvgUrl, DEFAULT_LOOK, pageAddress, readmeEmbedSnippet, TIP_ACCENTS, TIP_BANNERS, widgetSnippet } from './tipLook'

describe('tip look', () => {
  it('defaults to the leaf accent, the farm banner, the message on and the wall off', () => {
    expect(DEFAULT_LOOK).toEqual({ accent: 'leaf', banner: 'farm', showMessage: true, showWall: false })
    expect(accentOf(DEFAULT_LOOK.accent).color).toBe('#1f7a55')
  })

  it('offers each accent and banner once', () => {
    expect(new Set(TIP_ACCENTS.map((a) => a.id)).size).toBe(TIP_ACCENTS.length)
    expect(new Set(TIP_BANNERS).size).toBe(TIP_BANNERS.length)
  })

  it('uses dark text on the light caramel accent', () => {
    expect(accentOf('caramel').ink).toBe('#15171a')
  })

  it('fails loudly on an accent it does not know', () => {
    expect(() => accentOf('neon' as TipAccent)).toThrow('unknown tip accent: neon')
  })
})

describe('page address and widget snippet', () => {
  it('reads as host/handle', () => {
    expect(pageAddress('coffeeonchain.app', 'ana_draws')).toBe('coffeeonchain.app/ana_draws')
  })

  it('embeds the handle in the one-line script', () => {
    expect(widgetSnippet('coffeeonchain.app', 'ana_draws')).toBe('<script src="coffeeonchain.app/w.js" data-user="ana_draws"></script>')
  })

  it('builds the live SVG card URL and clickable Markdown embed with look params', () => {
    const svg = cardSvgUrl('https://api.example/', 'cafecito_demo', { accent: 'roast', banner: 'afternoon', showWall: true }, 'en')
    expect(svg).toBe('https://api.example/api/creators/cafecito_demo/card.svg?accent=roast&banner=afternoon&wall=1&lang=en')

    const md = readmeEmbedSnippet(
      'https://coffee-on-chain.vercel.app/',
      'https://api.example',
      'cafecito_demo',
      { accent: 'leaf', banner: 'farm', showWall: false },
      'es',
    )
    expect(md).toBe(
      '[![CoffeeOnChain · @cafecito_demo](https://api.example/api/creators/cafecito_demo/card.svg?accent=leaf&banner=farm)](https://coffee-on-chain.vercel.app/cafecito_demo)',
    )
  })
})
