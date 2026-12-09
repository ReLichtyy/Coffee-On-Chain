# frontend

App web de CoffeeOnChain: Vite + React + TypeScript ([0006](../docs/decisiones/0006-stack-del-frontend.md)).

| Ruta | Qué es |
|---|---|
| `/` | Landing con caja interactiva en testnet (propinas reales al creador de prueba) |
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

Con `VITE_CAVOS_APP_ID` (dashboard de Cavos) la app ofrece entrar con email y código o con Google y propinar, crear la página y editar perfil y recompensas sin pagar comisiones ([0008](../docs/decisiones/0008-cavos-kit-para-propinas.md), [0014](../docs/decisiones/0014-cavos-crea-y-edita-paginas.md)). Las metas siguen pidiendo Freighter u otra wallet de navegador. Sin la variable, solo hay wallets de navegador. En el dashboard de Cavos:

- Callback URL exacta, sin barra final: `http://localhost:5173/auth/callback` en desarrollo y `https://<dominio de producción>/auth/callback` en producción.
- Orígenes permitidos: `http://localhost:5173` y el dominio de producción.
- Social recovery activado (entrar de nuevo desde otro navegador recupera la misma wallet).

## Despliegue (Vercel)

El frontend se despliega en Vercel desde GitHub. `vercel.json` (en esta carpeta) ya trae los comandos: como el repo usa npm workspaces, instala y construye desde la raíz del repo, y manda toda ruta a `index.html` (el router es propio, incluida `/auth/callback`).

Al importar el repo en Vercel (**Create New > Project**):

| Ajuste | Valor |
|---|---|
| Root Directory | `frontend` |
| Framework Preset | Vite (lo fija `vercel.json`) |
| Install Command | `cd .. && npm ci` (de `vercel.json`, no hace falta tocarlo) |
| Build Command | `cd .. && npm run build` (de `vercel.json`) |
| Output Directory | `dist` (de `vercel.json`) |
| Include files outside the root directory in the Build Step | Activado (viene así por defecto; sin eso no ve `packages/coffee` ni el lock de la raíz) |

Variables de entorno (Production y Preview). Vite las mete en el build, así que después de cambiarlas hay que volver a desplegar:

- `VITE_API_URL`: URL del backend en Fly, por ejemplo `https://coffeeonchain-api.fly.dev` (sin barra final). Obligatoria: sin ella la app no arranca.
- `VITE_CAVOS_APP_ID`: App ID de Cavos (es público). Opcional; sin ella solo hay wallets de navegador.
- `VITE_CONTRACT_ID`: solo si se usa otro contrato que el de `src/config.ts`.

Producción: https://coffee-on-chain.vercel.app (backend en https://coffeeonchain-api.fly.dev, ver [0009](../docs/decisiones/0009-hosting-fly-vercel.md)). Con el dominio de Vercel ya asignado:

1. Backend: poner ese origen en `ALLOWED_ORIGIN` de `backend/fly.toml` y `fly deploy` (ver "Despliegue" en `backend/README.md`). Sin eso, el navegador bloquea las lecturas por CORS.
2. Cavos: agregar el dominio a los orígenes permitidos y `https://<dominio>/auth/callback` como callback URL exacta (ver arriba).

Las previews de Vercel tienen otra URL por deploy: el backend y Cavos solo aceptan los orígenes que tengan listados, así que la demo se prueba en el dominio de producción.

## Estructura de `src`

| Carpeta | Qué va |
|---|---|
| `api/` | Cliente HTTP tipado del backend (solo lecturas) |
| `services/` | Flujos que usan las páginas: cargar un creador y su muro, reclamar un usuario, propinar, preparar la cuenta |
| `lib/contract.ts` | Escrituras al contrato (bindings `coffee`) y `errorKey` |
| `wallet/` | Interfaz `Wallet` única y sus adaptadores: Stellar Wallets Kit (Freighter y otras) y Cavos (`cavos.ts`, cargado aparte por `CavosBridge.tsx`) |
| `routes/` | `AppRouter.tsx`: tabla central de rutas (qué página y qué título tiene cada una). `RootLayout.tsx`: providers que comparten todas las pantallas (idioma y wallet). El motor de navegación sigue en `lib/router.ts` |
| `features/<área>/` | Una carpeta por área de la app, con `pages/` (la pantalla, con sus secciones) y `components/` (lo que se repite o tiene lógica). Hoy: `home`, `create` y `creator` |
| `components/layout/` | El marco de toda página: `AppLayout` (skip link, `Nav`, `<main>`, `Footer`) |
| `components/ui/` | Piezas base reutilizables sin lógica de negocio, como `Card` (la superficie `.card`) |
| `components/` | Componentes compartidos entre áreas |

Las páginas y componentes llaman a `services/` para leer o escribir. Para sumar una página: su ruta en `parse` (`lib/router.ts`), su entrada en `routes/AppRouter.tsx` y su carpeta en `features/`. Decisión: [0013](../docs/decisiones/0013-frontend-por-features.md).

## Para probar una propina

1. Wallet en testnet (Freighter u otra). La página activa la cuenta con Friendbot y agrega la trustline de USDC.
2. USDC de prueba en https://faucet.circle.com (red Stellar).
3. Entrar a `/cafecito_demo` e invitar un cafecito.

## Idiomas

Todo el código, rutas e identificadores van en inglés. Los textos de la interfaz salen de `src/i18n`: `en.ts` es la fuente y `es.ts` tiene que cumplir el mismo tipo (`Messages`), así TypeScript avisa si falta una traducción. El idioma se elige con el selector EN/ES de la barra y se guarda en `localStorage` (`coc.lang`); la primera vez se toma del navegador.

## Diseño

Papel cálido, tinta casi negra y los colores de un cafetal: verde hoja como acento (y en los fondos oscuros), amarillo mantequilla, celeste pálido y café tostado. Tipografía Bricolage Grotesque, Instrument Serif en itálica para los acentos y Geist Mono para datos. Los motivos de la marca son el banner del cafetal (`public/img/banner-cafetal.svg`), las hojas y granos que flotan detrás de la página (`src/components/Backdrop.tsx`) y el pase de recibo con talón desprendible que deja cada propina, con el hash de su transacción (`src/features/creator/components/TipPass.tsx`).

- Una sola lista de elementos de la barra (`NAV_LINKS` en `src/components/layout/Nav.tsx`) para escritorio, menú del teléfono y footer.
- La barra pasa a "Menú" midiendo si entra completa, no por un ancho fijo. Si se agrega o cambia algo en la barra, revisar de 320 a 1600 px.
- Hover solo cambia color, fondo, borde u opacidad. Nada de etiquetas chicas en mayúsculas arriba de los títulos ni bordes de color en un solo lado.
