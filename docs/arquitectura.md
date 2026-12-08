# Arquitectura

Cómo encajan las piezas de CoffeeOnChain cuando corre: qué vive dónde, quién le habla a quién y qué costuras se rompen en silencio si cambiás un lado sin el otro.

Estado: **MVP del hackathon en construcción**. Hoy existen:

- El contrato, desplegado en testnet (ver [Dónde está desplegado](#dónde-está-desplegado)).
- El frontend (`/`, `/crear`, `/:usuario`), que firma con Stellar Wallets Kit o propina con Cavos, y lee del backend. Todavía sin publicar.
- El backend (`backend/`): indexador y API de lectura escritos, todavía sin compilar ni probar.

Cavos está integrado solo para propinar ([0008](decisiones/0008-cavos-kit-para-propinas.md)); ACTA y Trustless Work todavía no. Lo marcado como _pendiente_ no está decidido; cuando se decida, va como un registro nuevo en [decisiones/](decisiones/README.md) y se actualiza acá.

## Topología

```
┌──────────────────────── Navegador ──────────────────────────┐
│  frontend/  (Vite + React, estático)                        │
│   · página pública del creador: perfil, monto, muro         │
│   · metas con barra de progreso                             │
│   · interfaz Wallet (frontend/src/wallet/):                 │
│       Cavos (wallet embebida)  ← propinas, si hay App ID    │
│       Stellar Wallets Kit (Freighter...)  ← propinas y alta │
└──────┬──────────────────────────────────────┬───────────────┘
       │ firma y envía                        │ lee (GET /api/...)
       │ (tip, register)                      │ edita perfil (PUT, mensaje firmado)
       │                                      │ pide XDR sin firmar
       ▼                                      ▼
┌────────────────┐  getEvents cada ~5 s  ┌──────────────────────────┐
│ Contrato       │ ─────────────────────►│ backend/ (Rust, axum)    │
│ CoffeeOnChain  │   eventos tip y       │  · indexador ► SQLite    │
│ (Soroban,      │   register (vía RPC)  │  · API de lectura        │
│  contracts/)   │                       │  · datos off-chain       │
└───────┬────────┘                       │  · keys de ACTA y TW     │
        │ USDC directo, misma tx         └─────┬──────────────┬─────┘
        ▼                                      ▼              ▼
  Wallet del creador ◄──────┐       ┌──────────────┐ ┌──────────────────┐
                            │       │ ACTA         │ │ Trustless Work   │
                            │       │ credencial   │ │ escrow por meta  │
                            │       │ de supporter │ │                  │
                            │       └──────────────┘ └────────┬─────────┘
                            └──── USDC al escrow; se libera ──┘
                                  al aprobar el hito
```

Quién firma ([0007](decisiones/0007-backend-monolito-rust.md)): lo que hace una persona (registrarse, propinar, aportar a una meta) lo firma su wallet en el navegador; el backend nunca firma por un usuario. Las acciones de plataforma (emitir la credencial, aprobar o liberar una meta) las firmará el backend con una secret de plataforma en `.env`. ACTA, Trustless Work y la secret de plataforma todavía no están integrados.

## Los cuatro flujos

### 1. Propina directa (núcleo)

Quien propina elige monto y mensaje público opcional, firma una llamada a `tip` en nuestro contrato y el USDC va **de su wallet a la del creador en la misma transacción**. El contrato no guarda saldo ([0002](decisiones/0002-el-contrato-no-custodia-fondos.md)). Cada propina emite un evento `tip` con creador, quien paga, monto, cafecitos y mensaje. El backend indexa esos eventos (y los `register`) en SQLite y el frontend arma el muro con su API; la base es un índice de lo que está en cadena, no la fuente de verdad.

`require_auth` en toda función que mueva dinero o cambie un perfil: nadie propina en nombre de otro ni edita un perfil ajeno.

El perfil off-chain (nombre, bio y foto por URL) no pasa por el contrato: el dueño firma un mensaje con su wallet (SEP-53, `signMessage` de Freighter) y lo manda a `PUT /api/creators/{handle}/profile`. El backend arma el mismo mensaje con los campos recibidos y verifica la firma contra la wallet dueña del handle que indexó del evento `register`. No es una transacción y no cuesta nada ([0010](decisiones/0010-perfil-off-chain.md)).

### 2. Cavos: cómo se paga

El camino principal para quien no tiene wallet de Stellar: entra con email (código) o Google y Cavos le crea una wallet embebida (cuenta clásica `G...`); el relayer de Cavos crea la cuenta, agrega la trustline de USDC y paga la llamada a `tip`. Por ahora solo propinar va por Cavos; registrar una página sigue con Freighter, que también queda para quien ya tiene wallet. Ver [0004](decisiones/0004-integrar-los-tres-tracks.md) y [0008](decisiones/0008-cavos-kit-para-propinas.md).

### 3. ACTA: credencial de supporter

Al juntar X cafecitos con un creador, quien apoya recibe una credencial verificable. El contenido exclusivo del creador se muestra solo si la wallet tiene esa credencial. Reemplaza el "token de acceso" que proponía `idea.md`. Emitir la credencial es una acción de plataforma: la pide y la firma el backend (módulo `rewards`, todavía vacío), con la API key de ACTA guardada solo ahí.

### 4. Trustless Work: metas con garantía

El creador crea una meta con un hito. Los aportes a esa meta van a un escrow de Trustless Work (no a nuestro contrato) y se liberan al creador cuando el hito se aprueba; si no se cumple, vuelven a quienes aportaron. Es la única excepción a "el dinero va directo" ([0005](decisiones/0005-metas-en-escrow-propinas-directas.md)). El backend (módulo `goals`, todavía vacío) habla con la API de Trustless Work: el aporte de una persona vuelve como XDR sin firmar que firma su wallet; aprobar o liberar la meta lo firma el backend.

## Qué va on-chain y qué no

Regla completa en [0003](decisiones/0003-que-es-publico-y-que-no.md). Resumen:

| Dato | Dónde |
|---|---|
| Monto, wallets, fecha | On-chain (evento) |
| Mensaje público | On-chain (evento), permanente |
| Nombre, foto (URL), bio | Off-chain, en el backend (tabla `profiles`); solo el dueño lo edita, con una firma de su wallet ([0010](decisiones/0010-perfil-off-chain.md)) |
| Email | Off-chain, en el backend |
| Mensaje privado, contenido exclusivo | Off-chain, en el backend |

## Costuras que se rompen en silencio

Cosas que un lado asume del otro sin que nada lo verifique. Si tocás una, revisá el otro lado en el mismo cambio.

- **Forma de los eventos `tip` y `register`.** El contrato los emite y el indexador del backend (`backend/src/indexer/`) los decodifica. Cambiar un campo, su tipo o los topics deja el muro sin propinas nuevas; el error queda solo en el log del backend.
- **API del backend.** Los endpoints y la forma de sus respuestas están en [backend/README.md](../backend/README.md); el frontend los consume en `frontend/src/api/`. Cambiar un lado sin el otro rompe la página del creador. La URL va en `VITE_API_URL` (`frontend/src/config.ts`, por defecto `http://localhost:8080`) y el backend solo acepta los orígenes de `ALLOWED_ORIGIN` (CORS).
- **Mensaje firmado del perfil.** El texto que firma el dueño se arma en dos lados: `profileMessage` en `frontend/src/services/profile.ts` y `signed_message` en `backend/src/modules/creators/profile.rs`. Si difieren en un carácter, toda edición falla con `invalid_signature`.
- **ID del contrato y red.** El ID vive en dos lugares: `CONTRACT_ID` en `frontend/src/config.ts` (para firmar) y en `backend/src/config.rs` (para indexar), cada uno sobreescribible por variable de entorno. Un redeploy cambia el ID; si uno de los dos sigue apuntando al viejo, las propinas van a un contrato que nadie lee o el muro no las ve. Al redesplegar: actualizar los dos, `START_LEDGER` en `backend/src/config.rs`, regenerar `packages/coffee` y la tabla de abajo.
- **Retención del RPC.** El RPC de testnet guarda unos 7 días de ledgers. El indexador arranca en `START_LEDGER` (ledger del deploy, en `backend/src/config.rs`) y después sigue desde su cursor guardado. Si el backend arranca por primera vez, o queda apagado, más tiempo que esa ventana, los eventos del hueco se pierden (el log lo avisa).
- **Precio del creador.** `set_price` no emite evento: el `price` que sirve el backend es el del registro y puede quedar viejo.
- **Contrato del USDC.** USDC de testnet y de mainnet son activos distintos (emisores distintos). Va por configuración, nunca escrito en el código.
- **Quién firma el XDR de Trustless Work.** El aporte a una meta llega como XDR sin firmar que firma la wallet de la persona. Está sin confirmar que la wallet embebida de Cavos pueda firmar XDR de terceros. Si no puede, esos aportes se firman con Freighter y la demo tiene que mostrar ese camino. Ver [plan de entrega](plan-entrega-2026-12.md).
- **Umbral de la credencial.** "X cafecitos" se cuenta desde los eventos del contrato; el módulo `rewards` del backend (que emite la credencial de ACTA) y el muro tienen que contar igual (mismo creador, mismo activo, misma red).

## Dónde está desplegado

| Pieza | Red | Dirección / URL |
|---|---|---|
| Contrato CoffeeOnChain | testnet | `CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG` (desplegado en el ledger ~6 086 000) |
| USDC (SAC de Circle) | testnet | `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA` |
| Creador de prueba | testnet | `/cafecito_demo` (`GDED…E5RU`) |
| Frontend | | Vercel: https://coffee-on-chain.vercel.app (config en `frontend/vercel.json`) |
| Backend | | Fly.io: https://coffeeonchain-api.fly.dev (config en `backend/fly.toml`, ver [0009](decisiones/0009-hosting-fly-vercel.md)) |

Al desplegar, actualizá esta tabla en el mismo PR.
