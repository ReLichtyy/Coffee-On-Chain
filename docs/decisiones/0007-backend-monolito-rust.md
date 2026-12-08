# 0007: Backend monolito en Rust

- **Fecha:** 2026-12-07
- **Estado:** Aceptada
- **Afecta:** `backend/`, `frontend/`, raíz (`package.json`)

## Contexto

Con [0006](0006-stack-del-frontend.md) el navegador leía los eventos directo del RPC público. Ese RPC solo guarda unos 7 días de ledgers (120 960 en testnet), así que el muro perdía las propinas viejas. Además los datos off-chain de [0003](0003-que-es-publico-y-que-no.md) (perfil, email, mensajes privados) no tenían dónde vivir, y las integraciones de ACTA y Trustless Work necesitan API keys que no pueden ir al navegador.

Esta decisión reemplaza una parte de [0006](0006-stack-del-frontend.md): el punto "Backend propio para leer el contrato: el navegador lee el RPC directamente" de su "Qué no hacemos" y el costo de que el muro dependa de la retención del RPC. El resto de 0006 sigue vigente. También resuelve dónde viven los datos off-chain que [0003](0003-que-es-publico-y-que-no.md) dejaba sin decidir (no el proveedor de producción).

## Decisión

- **Backend monolito en `backend/`, en Rust:** axum 0.8, tokio, sqlx 0.9, stellar-rpc-client 30 y stellar-xdr 30. Mismo lenguaje que el contrato.
- **Workspace de Cargo propio**, fuera del workspace de la raíz: el `profile.release` de la raíz usa `panic = "abort"` (para el Wasm del contrato), que tumbaría el servidor ante cualquier panic.
- **Monolito modular por dominio:** `creators`, `tips`, `goals` (metas de Trustless Work, vacío por ahora) y `rewards` (credenciales de ACTA, vacío por ahora). Cada módulo con sus tablas, repositorio, servicio y rutas.
- **El backend hace las lecturas:** indexa los eventos `tip` y `register` del contrato en SQLite (loop cada ~5 s, con cursor guardado) y sirve una API de solo lectura. El historial ya no depende de la retención del RPC mientras el indexador siga corriendo.
- **Almacenamiento:** SQLite local detrás de un trait de repositorio. Los datos off-chain (perfil, email, mensajes privados) van a vivir en el backend. La base y el hosting de producción se deciden después.
- **Quién firma:**
  - Las escrituras de cada persona (registrarse, propinar, aportar a una meta) se firman en el navegador con su wallet. El backend nunca firma por un usuario.
  - Las acciones de plataforma futuras (emitir la credencial de ACTA, aprobar o liberar una meta de Trustless Work) las firma el backend con una secret de plataforma en `.env`, nunca commiteada.
  - Las API keys de ACTA y Trustless Work viven solo en el backend.
  - Cavos sigue en el navegador (SDK JS) como adaptador principal de la interfaz `Wallet` (`frontend/src/wallet/`), junto a Stellar Wallets Kit para Freighter.
- **Frontend:** sigue estático (Vite + React). Lee del backend con `frontend/src/api/` (URL en `VITE_API_URL`), los flujos van en `frontend/src/services/`. La raíz usa npm workspaces (`frontend`, `packages/*`).

## Qué cuesta

- Un servicio más que desplegar y mantener encendido. Si queda apagado más que la retención del RPC, los eventos de ese hueco se pierden (el indexador lo avisa en el log).
- El backend tiene que estar desplegado e indexando antes de que el deploy del contrato salga de la ventana del RPC; si no, las primeras propinas no se pueden recuperar.
- `set_price` no emite evento: el `price` que sirve el backend es el del registro y puede quedar viejo.
- El ID del contrato vive en dos lugares (`frontend/src/config.ts` y `backend/src/config.rs`); al redesplegar hay que actualizar los dos.

## Qué no hacemos

- **Node + Hono:** el equipo prefiere Rust, el mismo lenguaje que el contrato.
- **Meter el backend en el workspace de Cargo de la raíz:** heredaría `panic = "abort"`.
- **Postgres hoy:** todavía no hay cuentas ni secretos de un proveedor; SQLite alcanza para la demo y el trait de repositorio deja cambiarlo.
- **Indexadores externos (Mercury, Goldsky):** piden cuenta y configuración para solo dos eventos.
- **Que el backend custodie fondos o firme por un usuario:** sigue valiendo [0002](0002-el-contrato-no-custodia-fondos.md).
