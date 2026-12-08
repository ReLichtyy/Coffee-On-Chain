import { describe, expect, it } from 'vitest'
import type { TipAccent } from './tipLook'
import {
  accentOf,
  buttonSvgUrl,
  cardSvgUrl,
  DEFAULT_LOOK,
  pageAddress,
  parseInitialCoffees,
  readmeEmbedSnippet,
  TIP_ACCENTS,
  TIP_BANNERS,
  widgetSnippet,
} from './tipLook'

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

    expect(buttonSvgUrl('https://api.example/', 'cafecito_demo', 3, 'roast', 'en')).toBe(
      'https://api.example/api/creators/cafecito_demo/button.svg?coffees=3&accent=roast&lang=en',
    )

    const md = readmeEmbedSnippet(
      'https://coffee-on-chain.vercel.app/',
      'https://api.example',
      'cafecito_demo',
      { accent: 'leaf', banner: 'farm', showWall: false },
      'es',
    )
    expect(md).toBe(
      [
        '[![CoffeeOnChain · @cafecito_demo](https://api.example/api/creators/cafecito_demo/card.svg?accent=leaf&banner=farm)](https://coffee-on-chain.vercel.app/cafecito_demo)',
        '',
        '[![1 cafecito](https://api.example/api/creators/cafecito_demo/button.svg?coffees=1&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=1) [![3 cafecitos](https://api.example/api/creators/cafecito_demo/button.svg?coffees=3&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=3) [![5 cafecitos](https://api.example/api/creators/cafecito_demo/button.svg?coffees=5&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=5)',
      ].join('\n'),
    )
  })

  it('parses ?coffees=N safely into 1..5', () => {
    expect(parseInitialCoffees('')).toBe(1)
    expect(parseInitialCoffees('?coffees=3')).toBe(3)
    expect(parseInitialCoffees('?coffees=5')).toBe(5)
    expect(parseInitialCoffees('?coffees=0')).toBe(1)
    expect(parseInitialCoffees('?coffees=99')).toBe(5)
    expect(parseInitialCoffees('?coffees=abc')).toBe(1)
    expect(parseInitialCoffees('?coffees=-2')).toBe(1)
  })
})
