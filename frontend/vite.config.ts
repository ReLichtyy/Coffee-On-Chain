/// <reference types="vitest/config" />
import react from '@vitejs/plugin-react'
import { defineConfig, loadEnv } from 'vite'
import type { Plugin } from 'vite'
import { parseConfigHandle } from './src/lib/handle.ts'

/**
 * @cavos/kit 0.7.0 pulls in @freedomofpress/crypto-browser 0.1.8, which
 * imports `@noble/curves/nist.js` (the @noble/curves 2 API) but declares
 * `^1.6.0`, so npm hands it the hoisted 1.8.1 and the build fails. Its later
 * releases declare `^2.4.0`. Resolve its @noble/curves imports the way its
 * parent @freedomofpress/sigstore-browser does, which gets its own 2.x copy.
 * Drop this once @cavos/kit depends on a crypto-browser that declares v2.
 */
function cryptoBrowserNobleCurves(): Plugin {
  const importerRe = /[\\/]@freedomofpress[\\/]crypto-browser[\\/]/
  return {
    name: 'crypto-browser-noble-curves-v2',
    enforce: 'pre',
    async resolveId(source, importer, options) {
      if (!importer || !source.startsWith('@noble/curves/') || !importerRe.test(importer)) return null
      const parent = await this.resolve('@freedomofpress/sigstore-browser', importer, { ...options, skipSelf: true })
      if (!parent) throw new Error(`[crypto-browser-noble-curves-v2] cannot resolve @freedomofpress/sigstore-browser from ${importer}`)
      return this.resolve(source, parent.id, { ...options, skipSelf: true })
    },
  }
}

export default defineConfig(({ mode }) => {
  // src/config.ts parses VITE_DEMO_HANDLE at module load and throws on a typo,
  // which would blank the whole site. Checking it here with the same rule makes
  // a bad value stop `vite build` and `vite` (dev) instead of ever shipping.
  parseConfigHandle('VITE_DEMO_HANDLE', loadEnv(mode, process.cwd(), 'VITE_').VITE_DEMO_HANDLE)

  return {
    plugins: [cryptoBrowserNobleCurves(), react()],
    optimizeDeps: {
      // The dev server pre-bundles dependencies with Rolldown, outside the plugin pipeline above.
      rolldownOptions: { plugins: [cryptoBrowserNobleCurves()] },
    },
    test: {
      // Unit tests of pure logic, next to the code (src/**/*.test.ts). Node is
      // enough: nothing they import touches the DOM.
      include: ['src/**/*.test.ts'],
      environment: 'node',
    },
  }
})
