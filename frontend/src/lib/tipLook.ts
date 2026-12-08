/**
 * How a tip box looks: accent colour, banner and which optional parts it
 * shows. Customisation is visual only for now (never persisted, no backend):
 * the home demo and the create preview change it locally, and real creator
 * pages use DEFAULT_LOOK.
 */

export type TipAccent = 'leaf' | 'ink' | 'roast' | 'caramel'
export type TipBanner = 'farm' | 'afternoon' | 'mist'

export interface TipLook {
  accent: TipAccent
  banner: TipBanner
  showMessage: boolean
  showWall: boolean
}

/** Accent colours offered by the toolbar, in order. `ink` is the text colour on the pay button. */
export const TIP_ACCENTS: { id: TipAccent; color: string; ink: string }[] = [
  { id: 'leaf', color: '#1f7a55', ink: '#fffdf8' },
  { id: 'ink', color: '#15171a', ink: '#fffdf8' },
  { id: 'roast', color: '#8a5636', ink: '#fffdf8' },
  { id: 'caramel', color: '#d49a68', ink: '#15171a' },
]

/** Banners offered by the toolbar, in order. All are the coffee-farm art with a different filter (see styles.css). */
export const TIP_BANNERS: TipBanner[] = ['farm', 'afternoon', 'mist']

export const DEFAULT_LOOK: TipLook = { accent: 'leaf', banner: 'farm', showMessage: true, showWall: false }

export function accentOf(id: TipAccent): { color: string; ink: string } {
  const found = TIP_ACCENTS.find((a) => a.id === id)
  if (!found) throw new Error(`unknown tip accent: ${id}`)
  return found
}

/** Address of a creator page as people read it, without the protocol: `host/handle`. */
export function pageAddress(host: string, handle: string): string {
  return `${host}/${handle}`
}

/**
 * The one-line embed for the widget (phase 2: widget.js does not exist yet,
 * so the UI marks it as coming soon and never copies it).
 */
export function widgetSnippet(host: string, handle: string): string {
  return `<script src="${host}/w.js" data-user="${handle}"></script>`
}

/** Live SVG creator card URL built from the chosen visual look. */
export function cardSvgUrl(
  apiBase: string,
  handle: string,
  look: Pick<TipLook, 'accent' | 'banner' | 'showWall'>,
  lang: 'es' | 'en' = 'es',
): string {
  const base = apiBase.replace(/\/+$/, '')
  const params = new URLSearchParams({ accent: look.accent, banner: look.banner })
  if (look.showWall) params.set('wall', '1')
  if (lang !== 'es') params.set('lang', lang)
  return `${base}/api/creators/${encodeURIComponent(handle)}/card.svg?${params.toString()}`
}

/** Clickable Markdown embed for a GitHub README or blog post. */
export function readmeEmbedSnippet(
  origin: string,
  apiBase: string,
  handle: string,
  look: Pick<TipLook, 'accent' | 'banner' | 'showWall'>,
  lang: 'es' | 'en' = 'es',
): string {
  const page = `${origin.replace(/\/+$/, '')}/${encodeURIComponent(handle)}`
  const svg = cardSvgUrl(apiBase, handle, look, lang)
  return `[![CoffeeOnChain · @${handle}](${svg})](${page})`
}
