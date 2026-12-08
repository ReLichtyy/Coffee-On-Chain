# 0009: Backend en Fly.io y frontend en Vercel

- **Fecha:** 2026-12-07
- **Estado:** Aceptada
- **Afecta:** `backend/` (`fly.toml`, `Dockerfile`), `frontend/` (`vercel.json`)

## Contexto

[0007](0007-backend-monolito-rust.md) dejó pendiente la base y el hosting de producción del backend. El backend no es una API sin estado: el indexador corre en loop cada ~5 s y guarda en SQLite el cursor y los datos indexados. Si se apaga más que la retención del RPC (unos 7 días en testnet), los eventos de ese hueco se pierden. El frontend es estático (Vite + React, [0006](0006-stack-del-frontend.md)) y necesita una URL pública para la demo.

## Decisión

- **Backend en Fly.io:** app `coffeeonchain-api`, https://coffeeonchain-api.fly.dev, región `dfw` (la más cercana a Costa Rica). Imagen de `backend/Dockerfile`, configuración en `backend/fly.toml`.
  - **Una máquina siempre encendida:** `auto_stop_machines = 'off'` y `min_machines_running = 1`, para que el indexador no se detenga.
  - **SQLite en un volumen:** `coffee_data` montado en `/data` (`DATABASE_URL=sqlite:///data/coffee.db`). El cursor y los datos sobreviven a cada deploy.
- **Frontend en Vercel:** proyecto `coffee-on-chain`, https://coffee-on-chain.vercel.app, conectado a GitHub (cada push a `main` despliega).
  - **Root Directory `frontend/`**, pero install y build desde la raíz del repo por npm workspaces (`cd .. && npm ci`, `cd .. && npm run build`), todo en `frontend/vercel.json`.
  - **Variables públicas en el panel de Vercel, no en el repo:** `VITE_API_URL=https://coffeeonchain-api.fly.dev` y `VITE_CAVOS_APP_ID`. Vite las mete en el build, así que cambiarlas pide redesplegar.
- **CORS por `ALLOWED_ORIGIN`** en `[env]` de `backend/fly.toml`: solo `https://coffee-on-chain.vercel.app` (origen exacto, sin barra final; varios separados por coma). No es secreto.
- **Cavos:** el dominio de producción está registrado en el dashboard de Cavos, en orígenes permitidos y con `https://coffee-on-chain.vercel.app/auth/callback` como callback URL exacta (ver [0008](0008-cavos-kit-para-propinas.md)).

## Qué cuesta

- Los preview deploys de Vercel tienen otra URL por deploy y no pasan CORS (ni el login de Cavos): la demo se prueba en el dominio de producción.
- Una sola máquina: sin réplica. Si la máquina o la región caen, la API y el indexador caen con ellas.
- SQLite en un volumen único: un volumen se conecta a una sola máquina, así que la app no se puede escalar a más de 1. Sin backup automático más allá de los snapshots del volumen.
- Si el dominio de Vercel cambia, hay que actualizar `ALLOWED_ORIGIN` (y `fly deploy`) y el dashboard de Cavos.

## Qué no hacemos

- **Backend Rust en Vercel (functions/services):** una función serverless no sirve para el indexador en loop ni para SQLite persistente.
- **Render o Railway:** no se evaluaron a fondo; Fly ya tenía cuenta y volúmenes persistentes.
- **Postgres gestionado:** SQLite en el volumen alcanza para la demo y el trait de repositorio de [0007](0007-backend-monolito-rust.md) deja cambiarlo.
- **Permitir los preview deploys en CORS** (comodines o patrones): `check_origin` en `backend/src/config.rs` exige orígenes exactos.
