# Arquitectura

Cómo encajan las piezas de CoffeeOnChain cuando corre: qué vive dónde, quién le habla a quién y qué costuras se rompen en silencio si cambiás un lado sin el otro.

Estado: **MVP del hackathon en construcción**. Hoy existen:

- El contrato, desplegado en testnet (ver [Dónde está desplegado](#dónde-está-desplegado)).
- El frontend (`/`, `/crear`, `/:usuario`), que firma con Stellar Wallets Kit o con Cavos, y lee del backend. Todavía sin publicar.
- El backend (`backend/`): indexador y API de lectura escritos, todavía sin compilar ni probar.

Cavos está integrado para propinar ([0008](decisiones/0008-cavos-kit-para-propinas.md)) y, desde [0014](decisiones/0014-cavos-crea-y-edita-paginas.md), para crear la página y editar perfil y recompensas; las metas siguen con Freighter. Trustless Work tiene el backend listo (módulo `goals`, [0011](decisiones/0011-metas-trustless-work.md)). ACTA tiene backend (módulo `rewards`) y frontend ([0012](decisiones/0012-credencial-supporter-acta.md)). Lo marcado como _pendiente_ no está decidido; cuando se decida, va como un registro nuevo en [decisiones/](decisiones/README.md) y se actualiza acá.

## Topología

```
┌──────────────────────── Navegador ──────────────────────────┐
│  frontend/  (Vite + React, estático)                        │
│   · página pública del creador: perfil, monto, muro         │
│   · metas con barra de progreso                             │
│   · interfaz Wallet (frontend/src/wallet/):                 │
│       Cavos (wallet embebida)  ← propinas y alta, con App ID│
│       Stellar Wallets Kit (Freighter...)  ← todo, y metas   │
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

Quién firma ([0007](decisiones/0007-backend-monolito-rust.md)): lo que hace una persona (registrarse, propinar, aportar a una meta) lo firma su wallet en el navegador; el backend nunca firma por un usuario. Las acciones de plataforma las firma el backend con claves que viven solo en sus secretos: aprobar y liberar una meta, abrir su disputa (`PLATFORM_SECRET`) y resolverla devolviendo los aportes (`DISPUTE_RESOLVER_SECRET`), ver [0011](decisiones/0011-metas-trustless-work.md). Emitir la credencial de ACTA también es una acción de plataforma: la firma el backend con su cuenta emisora (`ACTA_ISSUER_SECRET`), aparte de las de metas ([0012](decisiones/0012-credencial-supporter-acta.md)).

## Los cuatro flujos

### 1. Propina directa (núcleo)

Quien propina elige monto y mensaje público opcional, firma una llamada a `tip` en nuestro contrato y el USDC va **de su wallet a la del creador en la misma transacción**. El contrato no guarda saldo ([0002](decisiones/0002-el-contrato-no-custodia-fondos.md)). Cada propina emite un evento `tip` con creador, quien paga, monto, cafecitos y mensaje. El backend indexa esos eventos (y los `register`) en SQLite y el frontend arma el muro con su API; la base es un índice de lo que está en cadena, no la fuente de verdad.

`require_auth` en toda función que mueva dinero o cambie un perfil: nadie propina en nombre de otro ni edita un perfil ajeno.

El perfil off-chain (nombre, bio y foto por URL) no pasa por el contrato: el dueño firma un mensaje con su wallet (SEP-53, `signMessage` de Freighter, o el `signMessage` de Cavos) y lo manda con su `scheme` a `PUT /api/creators/{handle}/profile`. El backend arma el mismo mensaje con los campos recibidos y verifica la firma, según el `scheme`, contra la wallet dueña del handle que indexó del evento `register`. No es una transacción y no cuesta nada ([0010](decisiones/0010-perfil-off-chain.md)).

### 2. Cavos: cómo se paga

El camino principal para quien no tiene wallet de Stellar: entra con email (código) o Google y Cavos le crea una wallet embebida (cuenta clásica `G...`); el relayer de Cavos crea la cuenta, agrega la trustline de USDC y paga las llamadas a `tip` y a `register`. Propinar, crear la página y editar perfil y recompensas (mensajes firmados con `signMessage` de Cavos) van por Cavos; las metas siguen con Freighter, que también queda para quien ya tiene wallet. Ver [0004](decisiones/0004-integrar-los-tres-tracks.md), [0008](decisiones/0008-cavos-kit-para-propinas.md) y [0014](decisiones/0014-cavos-crea-y-edita-paginas.md).

### 3. ACTA: credencial de supporter

Al darle a un creador las propinas que pide (su umbral, 3 por defecto), quien apoya reclama una credencial verificable "Supporter". Reemplaza el "token de acceso" que proponía `idea.md`. Detalle en [0012](decisiones/0012-credencial-supporter-acta.md):

- El creador guarda umbral, texto y link exclusivos con una firma SEP-53 o Cavos (`PUT /api/creators/{handle}/rewards`, tabla `creator_rewards`). Off-chain; la lectura pública solo dice el umbral y si hay contenido.
- Reclamar (`POST /api/creators/{handle}/supporter`): el backend (módulo `rewards`) cuenta las propinas indexadas de esa wallet y, si llega, pide a ACTA el deploy patrocinado de la bóveda de la wallet (si falta) y la emisión. Revisa cada transacción campo por campo, la firma con la cuenta emisora y la envía por su RPC. El supporter no firma nada. La API key de ACTA y la clave emisora viven solo en el backend.
- La base (`supporter_credentials`) dice quién tiene la credencial: cuenta solo la emisión que el backend vio llegar. ACTA se consulta solo para respetar una revocación del titular.
- Ver el contenido (`POST /api/creators/{handle}/exclusive`): la wallet firma un mensaje (SEP-53, o `signMessage` de Cavos) y el backend lo entrega si tiene la credencial o es el dueño del creador.

### 4. Trustless Work: metas con garantía

El creador crea una meta con un hito. Los aportes a esa meta van a un escrow de Trustless Work (no a nuestro contrato) y se liberan al creador cuando el hito se aprueba; si no se cumple, vuelven a quienes aportaron. Es la única excepción a "el dinero va directo" ([0005](decisiones/0005-metas-en-escrow-propinas-directas.md)). Detalle en [0011](decisiones/0011-metas-trustless-work.md):

- Un escrow **single-release** por meta, con un hito. Roles: el creador es `serviceProvider` y `receiver`; la cuenta de plataforma es `approver`, `releaseSigner` y `platformAddress`; una segunda cuenta de plataforma es `disputeResolver` (el contrato no deja que quien resuelve abra la disputa).
- El backend (módulo `goals`) es el único que habla con la API de Trustless Work (la API key nunca llega al navegador). Para crear la meta, aportar o marcarla cumplida, arma la transacción y la devuelve sin firmar; la wallet de la persona (Freighter) la firma; el backend comprueba que sea la misma transacción, la envía con `/helper/send-transaction` y la confirma en el RPC de Stellar antes de registrarla en SQLite.
- Meta cumplida: el backend aprueba el hito y libera los fondos al creador. Meta vencida con aportes: su worker abre la disputa y la resuelve con una distribución por aportante, y el escrow devuelve el USDC directo a cada wallet.
- La base guarda qué escrow es de qué creador, los aportes (wallet, monto, hash) y qué pasos de plataforma ya corrieron; el dinero está en el escrow, on-chain.

## Qué va on-chain y qué no

Regla completa en [0003](decisiones/0003-que-es-publico-y-que-no.md). Resumen:

| Dato | Dónde |
|---|---|
| Monto, wallets, fecha | On-chain (evento) |
| Mensaje público | On-chain (evento), permanente |
| Nombre, foto (URL), bio | Off-chain, en el backend (tabla `profiles`); solo el dueño lo edita, con una firma de su wallet ([0010](decisiones/0010-perfil-off-chain.md)) |
| Email | Off-chain, en el backend |
| Mensaje privado | Off-chain, en el backend |
| Contenido exclusivo (texto y link) | Off-chain, en el backend (tabla `creator_rewards`); solo con la credencial o siendo el dueño ([0012](decisiones/0012-credencial-supporter-acta.md)) |
| Credencial Supporter | On-chain en la bóveda ACTA del supporter, cifrada: DID de la wallet, wallet del creador, handle y umbral. Quién la tiene, según la base del backend |

## Costuras que se rompen en silencio

Cosas que un lado asume del otro sin que nada lo verifique. Si tocás una, revisá el otro lado en el mismo cambio.

- **Forma de los eventos `tip` y `register`.** El contrato los emite y el indexador del backend (`backend/src/indexer/`) los decodifica. Cambiar un campo, su tipo o los topics deja el muro sin propinas nuevas; el error queda solo en el log del backend.
- **API del backend.** Los endpoints y la forma de sus respuestas están en [backend/README.md](../backend/README.md); el frontend los consume en `frontend/src/api/`. Cambiar un lado sin el otro rompe la página del creador. La URL va en `VITE_API_URL` (`frontend/src/config.ts`, por defecto `http://localhost:8080`) y el backend solo acepta los orígenes de `ALLOWED_ORIGIN` (CORS).
- **Mensaje firmado del perfil.** El texto que firma el dueño se arma en dos lados: `profileMessage` en `frontend/src/services/profile.ts` y `signed_message` en `backend/src/modules/creators/profile.rs`. Si difieren en un carácter, toda edición falla con `invalid_signature`.
- **ID del contrato y red.** El ID vive en dos lugares: `CONTRACT_ID` en `frontend/src/config.ts` (para firmar) y en `backend/src/config.rs` (para indexar), cada uno sobreescribible por variable de entorno. Un redeploy cambia el ID; si uno de los dos sigue apuntando al viejo, las propinas van a un contrato que nadie lee o el muro no las ve. Al redesplegar: actualizar los dos, `START_LEDGER` en `backend/src/config.rs`, regenerar `packages/coffee` y la tabla de abajo.
- **Retención del RPC.** El RPC de testnet guarda unos 7 días de ledgers. El indexador arranca en `START_LEDGER` (ledger del deploy, en `backend/src/config.rs`) y después sigue desde su cursor guardado. Si el backend arranca por primera vez, o queda apagado, más tiempo que esa ventana, los eventos del hueco se pierden (el log lo avisa).
- **Precio del creador.** `set_price` no emite evento: el `price` que sirve el backend es el del registro y puede quedar viejo.
- **Contrato del USDC.** USDC de testnet y de mainnet son activos distintos (emisores distintos). Va por configuración, nunca escrito en el código.
- **Quién firma el XDR de Trustless Work.** Crear la meta, aportar y marcarla cumplida llegan como XDR sin firmar que firma la wallet de la persona y vuelve a `POST /api/goal-transactions/{id}`. Está sin confirmar que la wallet embebida de Cavos pueda firmar XDR de terceros, así que las metas se firman con Freighter ([0011](decisiones/0011-metas-trustless-work.md)).
- **Saldo del escrow frente a los aportes registrados.** Devolver los aportes exige que la distribución sume el saldo exacto del escrow. Si alguien manda su XDR firmado directo a la red, sin pasar por el backend, el aporte no queda registrado y la devolución falla (la meta queda en `refunding` con el error en el log).
- **USDC del escrow.** El emisor que el backend manda a Trustless Work (`USDC_ISSUER` en `backend/src/config.rs`) tiene que ser el mismo con el que pagan las wallets (`USDC_ISSUER` en `frontend/src/config.ts`).
- **Umbral de la credencial.** Cuenta propinas (eventos `tip` indexados de esa wallet a ese creador), no cafés ni monto. El frontend muestra el progreso con lo que devuelve `GET /api/creators/{handle}/supporter`; no lo recalcula.
- **Mensajes firmados de recompensas y de acceso.** `rewardsMessage` y `exclusiveMessage` en `frontend/src/services/supporter.ts` contra `signed_message` en `backend/src/modules/creators/rewards.rs` y `access_message` en `backend/src/modules/rewards/model.rs`. El prefijo de Cavos (`cavos_message_bytes` en `backend/src/stellar.rs`) copia `@cavos/kit` 0.7.0: si Cavos lo cambia, las firmas Cavos fallan con `invalid_signature`.
- **Contratos de ACTA.** El backend fija la factory (`ACTA_FACTORY_ID`), los nombres y argumentos de `deploy_sponsored` e `issue`, la derivación de la bóveda (keccak256) y el tope de la comisión (5 XLM) en `backend/src/modules/rewards/`. Si ACTA cambia algo de eso, la emisión falla cerrada (502 `acta_error`) hasta actualizarlo.

## Dónde está desplegado

| Pieza | Red | Dirección / URL |
|---|---|---|
| Contrato CoffeeOnChain | testnet | `CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG` (desplegado en el ledger ~6 086 000) |
| USDC (SAC de Circle) | testnet | `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA` |
| Creador de prueba | testnet | `/cafecito_demo` (`GDED…E5RU`) |
| Frontend | | Vercel: https://coffee-on-chain.vercel.app (config en `frontend/vercel.json`) |
| Backend | | Fly.io: https://coffeeonchain-api.fly.dev (config en `backend/fly.toml`, ver [0009](decisiones/0009-hosting-fly-vercel.md)) |

Al desplegar, actualizá esta tabla en el mismo PR.
