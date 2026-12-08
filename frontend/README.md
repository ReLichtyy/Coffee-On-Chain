# frontend

App web de CoffeeOnChain: Vite + React + TypeScript ([0006](../docs/decisiones/0006-stack-del-frontend.md)).

| Ruta | Qué es |
|---|---|
| `/` | Landing con demo interactiva (simulada, lo dice en pantalla) |
| `/create` | Conectar wallet, activar cuenta, agregar USDC y registrar el usuario (`?handle=` lo precarga) |
| `/:handle` | Página del creador: estadísticas, propina real en USDC y muro, leídos del backend |
| `/auth/callback` | Vuelta del login con Google de Cavos; devuelve a la página donde empezó (no es un usuario) |

Creador de prueba en testnet con propinas reales: `/cafecito_demo`.

## Correrlo

El repo usa npm workspaces (`frontend` y `packages/*`). Todo se instala desde la raíz:

```bash
npm install     # en la raíz; también compila los bindings del contrato (packages/coffee)
npm run dev     # levanta el frontend
```

Otros scripts de la raíz: `npm run build`, `npm run typecheck`, `npm run lint` y `npm run build:coffee` (recompilar los bindings después de regenerarlos).

Las lecturas (creadores, muro, estadísticas) vienen del backend (`backend/`), que tiene que estar corriendo. Su URL va en `VITE_API_URL`: en desarrollo, si está vacía, se usa `http://localhost:8080`; en un build de producción (por ejemplo, en Vercel) es obligatoria y la app no arranca sin ella. Las firmas (registrar, propinar, trustline de USDC, Friendbot) siguen en el navegador.

El ID del contrato está en `src/config.ts` (o `VITE_CONTRACT_ID` en `.env`).

### Cavos (opcional)

Con `VITE_CAVOS_APP_ID` (dashboard de Cavos) la app ofrece entrar con email y código o con Google y propinar sin pagar comisiones ([0008](../docs/decisiones/0008-cavos-kit-para-propinas.md)). Registrar una página sigue pidiendo Freighter u otra wallet de navegador. Sin la variable, solo hay wallets de navegador. En el dashboard de Cavos:

- Callback URL exacta, sin barra final: `http://localhost:5173/auth/callback` en desarrollo y `https://<dominio de producción>/auth/callback` en producción.
- Orígenes permitidos: `http://localhost:5173` y el dominio de producción.
- Social recovery activado (entrar de nuevo desde otro navegador recupera la misma wallet).

## Estructura de `src`

| Carpeta | Qué va |
|---|---|
| `api/` | Cliente HTTP tipado del backend (solo lecturas) |
| `services/` | Flujos que usan las páginas: cargar un creador y su muro, reclamar un usuario, propinar, preparar la cuenta |
| `lib/contract.ts` | Escrituras al contrato (bindings `coffee`) y `errorKey` |
| `wallet/` | Interfaz `Wallet` única y sus adaptadores: Stellar Wallets Kit (Freighter y otras) y Cavos (`cavos.ts`, cargado aparte por `CavosBridge.tsx`) |
| `pages/`, `components/` | UI; para leer o escribir, las páginas y componentes llaman a `services/` |

## Para probar una propina

1. Wallet en testnet (Freighter u otra). La página activa la cuenta con Friendbot y agrega la trustline de USDC.
2. USDC de prueba en https://faucet.circle.com (red Stellar).
3. Entrar a `/cafecito_demo` e invitar un cafecito.

## Idiomas

Todo el código, rutas e identificadores van en inglés. Los textos de la interfaz salen de `src/i18n`: `en.ts` es la fuente y `es.ts` tiene que cumplir el mismo tipo (`Messages`), así TypeScript avisa si falta una traducción. El idioma se elige con el selector EN/ES de la barra y se guarda en `localStorage` (`coc.lang`); la primera vez se toma del navegador.

## Diseño

Papel crema, tinta espresso y un solo acento (crema de café). Tipografía Bricolage Grotesque, Instrument Serif en itálica para los acentos y Geist Mono para datos. El motivo de la marca es el recibo de cafetería: cada propina es un tiquete con el hash de su transacción, con sello y bordes rasgados entre secciones. Las manchas de taza (`RingStain` en `src/components/Art.tsx`) se usan poco: una en el hero y una en el cierre.

- Una sola lista de elementos de la barra (`NAV_LINKS` en `src/components/Nav.tsx`) para escritorio, menú del teléfono y footer.
- La barra pasa a "Menú" midiendo si entra completa, no por un ancho fijo. Si se agrega o cambia algo en la barra, revisar de 320 a 1600 px.
- Hover solo cambia color, fondo, borde u opacidad. Nada de etiquetas chicas en mayúsculas arriba de los títulos ni bordes de color en un solo lado.
