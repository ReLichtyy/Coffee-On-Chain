# backend

Backend de CoffeeOnChain en Rust: un monolito que indexa los eventos del contrato Soroban en SQLite y sirve una API para el frontend: lecturas, el perfil off-chain del creador, las metas con escrow de Trustless Work y la credencial "Supporter" de ACTA.

- **Nunca firma por un usuario.** Lo que hace una persona (registrarse, propinar, crear o aportar a una meta) lo firma su wallet en el navegador. El perfil off-chain (nombre, bio, foto por URL) solo se acepta con una firma SEP-53 de la wallet dueña del handle ([0010](../docs/decisiones/0010-perfil-off-chain.md)).
- **Metas ([0011](../docs/decisiones/0011-metas-trustless-work.md)):** el backend arma con la API de Trustless Work cada transacción de una meta (crear el escrow, aportar, marcar cumplida) y la devuelve sin firmar; la wallet la firma y la devuelve; el backend la envía, la confirma en el RPC y recién ahí la registra. Solo firma como plataforma: aprobar y liberar una meta cumplida, abrir la disputa y devolver los aportes de una vencida. El dinero va del aportante al escrow y del escrow al creador (o de vuelta a cada aportante); nunca pasa por el backend ni por nuestro contrato.
- **Credencial Supporter ([0012](../docs/decisiones/0012-credencial-supporter-acta.md)):** cuando una wallet le dio a un creador las propinas que pide (3 por defecto, cada una de al menos un cafecito), la reclama y la plataforma se la emite con ACTA: la cuenta emisora patrocina la bóveda ACTA de la wallet (si no tiene) y emite la credencial. ACTA arma las dos transacciones; el backend revisa cada campo, las firma con la clave emisora y las envía por su RPC. El supporter no firma nada para recibirla, solo para ver el contenido exclusivo (texto y link off-chain) que desbloquea.
- **Indexador:** cada 5 s pide `getEvents` al RPC de Stellar filtrando por el ID del contrato, decodifica los eventos `tip` y `register` (XDR en base64) y los guarda. Arranca en `START_LEDGER` y después sigue desde el cursor guardado. Cada página (eventos y cursor) se guarda en una sola transacción y los inserts son idempotentes por ID de evento, así que reiniciar o reintentar no duplica nada. Si algo falla, lo registra en el log y reintenta; no se cae. Una página es todo o nada: si un evento `tip` o `register` no se puede decodificar, o choca con un dato ya guardado (mismo handle u owner desde otro evento), no se guarda nada, el cursor no avanza y la página se reintenta en el próximo ciclo. Los eventos con otro nombre se saltan con un log. Si una página llega llena (500 eventos), pide la siguiente enseguida en vez de esperar `POLL_INTERVAL_SECS`.
- **API:** las respuestas JSON tienen los mismos campos que hoy devuelve `frontend/src/lib/contract.ts`, para que el frontend cambie la fuente sin tocar componentes. Los montos `i128` van como string decimal.

Stack: axum 0.8, tokio, sqlx 0.9 (SQLite embebido), stellar-rpc-client 30 y stellar-xdr 30. Necesita Rust 1.94 o más nuevo (lo pide sqlx 0.9).

## Cómo correrlo

```bash
cd backend
cp .env.example .env      # opcional: sin .env usa los valores de testnet
cargo run                 # API en http://localhost:8080
cargo test                # pruebas de decodificación, repositorios y API
```

La base (`coffee.db`) y sus migraciones (`migrations/`) se crean solas al arrancar.

**Una base por contrato.** La primera vez que arranca, el backend guarda en la base el `CONTRACT_ID` que indexa (tabla `indexed_contract`). Si después arranca con otro `CONTRACT_ID` sobre la misma base, se niega a arrancar con un error ("delete the database or use another DATABASE_URL"), para no mezclar eventos y cursor de dos contratos. Si el contrato se vuelve a desplegar: borrá `coffee.db` (se vuelve a indexar desde `START_LEDGER`) o apuntá `DATABASE_URL` a otro archivo.

## Variables

Todas son opcionales; vacía o ausente usa el valor por defecto. Los valores de testnet copian `frontend/src/config.ts`: si el contrato se vuelve a desplegar, hay que actualizar los dos.

| Variable | Por defecto | Qué es |
|---|---|---|
| `RPC_URL` | `https://soroban-testnet.stellar.org` | RPC de Stellar |
| `CONTRACT_ID` | `CDSFQ3FB...NXDBG` (testnet) | Contrato a indexar. Queda fijo en la base al primer arranque (ver arriba) |
| `START_LEDGER` | `6086000` | Primer ledger si no hay cursor guardado (ledger del deploy) |
| `DATABASE_URL` | `sqlite://coffee.db` | Base SQLite |
| `PORT` | `8080` | Puerto de la API |
| `ALLOWED_ORIGIN` | `http://localhost:5173,http://localhost:4173` | Orígenes para CORS, separados por coma. Cada uno exacto, como lo manda el navegador: `http(s)://host[:puerto]`, sin barra final ni ruta. `*` no se acepta: el backend no arranca y dice cuál está mal |
| `POLL_INTERVAL_SECS` | `5` | Pausa entre consultas cuando el indexador está al día |
| `RUST_LOG` | `info` | Filtro de logs |
| `TW_API_URL` | `https://dev.api.trustlesswork.com` | API de Trustless Work (testnet). Tiene que ser `https://` |
| `TW_API_KEY` | vacío | API key de Trustless Work (dapp.trustlesswork.com, Settings > API Keys). Secreto: solo en `.env` o `fly secrets` |
| `PLATFORM_SECRET` | vacío | Clave `S...` de la cuenta de plataforma: aprueba, libera y abre disputas de las metas. Secreto |
| `DISPUTE_RESOLVER_SECRET` | vacío | Clave `S...` de una segunda cuenta de plataforma, distinta de la anterior: resuelve las disputas (devuelve los aportes). Secreto |
| `NETWORK_PASSPHRASE` | `Test SDF Network ; September 2015` | Red de las transacciones de metas |
| `USDC_ISSUER` | `GBBD47IF...LFLA5` (Circle, testnet) | Emisor del USDC que acepta el escrow; el mismo de `frontend/src/config.ts` |
| `ACTA_API_URL` | `https://sandbox-api.acta.build` | API de ACTA (testnet). Tiene que ser `https://` |
| `ACTA_API_KEY` | vacío | API key de ACTA (header `X-ACTA-Key`). Secreto |
| `ACTA_ISSUER_SECRET` | vacío | Clave `S...` de la cuenta emisora: patrocina bóvedas, emite credenciales y paga sus fees. Cuenta propia, distinta de las de metas. Secreto |
| `ACTA_ISSUER_DID` | vacío | `did:stellar:...` registrado con la cuenta emisora como controlador (hasta 256 bytes) |
| `ACTA_FACTORY_ID` | `CDRFQRIP...XEPQ` (testnet) | Factory de bóvedas de ACTA (el `factoryContractId` de `GET /config`) |

**Metas encendidas o apagadas.** Con `TW_API_KEY`, `PLATFORM_SECRET` y `DISPUTE_RESOLVER_SECRET` las metas se encienden y arranca su worker. Si faltan las tres, quedan apagadas (log `info`); si falta alguna o alguna está mal (clave inválida, las dos cuentas iguales, URL sin `https://`), quedan apagadas y el log lo dice como `error`, sin mostrar ningún secreto. Apagadas, los endpoints que escriben metas responden 503 `goals_unavailable` y todo lo demás (indexador, lecturas, perfil, `GET` de metas) sigue igual: una variable mal puesta no tira el backend.

**Credencial encendida o apagada.** Con `ACTA_API_KEY`, `ACTA_ISSUER_SECRET` y `ACTA_ISSUER_DID` se enciende. Igual que las metas: si faltan las tres queda apagada (log `info`); si falta alguna, alguna está mal o la cuenta emisora es una de las de metas, queda apagada con log `error`, sin mostrar secretos. Apagada, `POST /api/creators/{handle}/supporter` responde 503 `rewards_unavailable`; el estado del supporter, el contenido exclusivo y `PUT /rewards` siguen funcionando (sin revisar revocaciones en ACTA). `NETWORK_PASSPHRASE` vale también para la credencial: ACTA solo sirve testnet y mainnet.

**Preparar la cuenta emisora (testnet), una vez:** crear una cuenta aparte y fondearla con friendbot (paga la red y la comisión de emisión de ACTA, hoy 5 XLM por credencial); crear la API key de ACTA atada a esa cuenta y registrar su `did:stellar` (ver https://docs.acta.build); poner las tres variables en `backend/.env` o con `fly secrets set`. El log de arranque muestra la dirección emisora, el DID y la factory.

**Preparar las cuentas de plataforma (testnet), una vez:**

1. Crear dos cuentas (por ejemplo con `stellar keys generate plataforma` y `stellar keys generate resolver`, o en Stellar Lab) y fondearlas con XLM de friendbot (`https://friendbot.stellar.org?addr=G...`). Pagan las comisiones de red de sus transacciones.
2. A la cuenta de plataforma, agregarle la trustline de USDC de Circle (por las dudas: con `platformFee` 0 no recibe comisión, pero la documentación de Trustless Work la recomienda).
3. Crear la API key en https://dapp.trustlesswork.com (Settings > API Keys).
4. Poner las tres en `backend/.env` (local) o con `fly secrets set` (producción). El log de arranque muestra las direcciones públicas de las dos cuentas.

## Despliegue (Fly.io)

El backend corre en Fly.io con la imagen de `Dockerfile` y la configuración de `fly.toml` (los dos en esta carpeta). La base SQLite vive en un volumen (`coffee_data`, montado en `/data`), así que sobrevive a cada deploy.

- **Una sola máquina.** Un volumen se conecta a una sola máquina y SQLite no se replica: no escales la app a más de 1 (`fly scale count 1` si alguna vez quedaron más). Fly crea una sola máquina en el primer deploy cuando la app tiene volumen.
- **Siempre prendida.** `auto_stop_machines = "off"`: el indexador consulta el RPC en segundo plano y no puede apagarse por falta de tráfico. Si queda apagado más de unos 7 días, se pierden eventos (ver "Límites conocidos").
- **Región `dfw` (Dallas):** la más cercana a Costa Rica entre las de Fly. `fly platform regions` lista las actuales.
- **Variables:** `fly.toml` fija `DATABASE_URL=sqlite:///data/coffee.db` (tres barras: ruta absoluta) y `PORT=8080`. `RPC_URL`, `CONTRACT_ID` y `START_LEDGER` toman los valores de testnet de `src/config.rs`; agregalas en `[env]` solo para cambiarlos.

Primera vez, con [flyctl](https://fly.io/docs/flyctl/install/) instalado y `fly auth login` hecho, desde `backend/`:

```bash
fly launch --no-deploy --copy-config        # crea la app con el fly.toml de acá (podés cambiar el nombre con --name)
fly volumes create coffee_data --size 1 --region dfw
fly deploy
fly status                                  # una máquina, check de /health en verde
curl https://coffeeonchain-api.fly.dev/health
```

Si `fly launch` cambia el nombre de la app, la URL pasa a ser `https://<nombre>.fly.dev`.

`ALLOWED_ORIGIN` en `[env]` de `fly.toml` tiene el origen exacto del frontend en Vercel, `https://coffee-on-chain.vercel.app` (sin barra final; varios separados por coma). Si el dominio cambia, actualizalo y corré `fly deploy` otra vez. No es secreto. Sin eso, el navegador bloquea las lecturas por CORS.

Después:

```bash
fly deploy                                  # cada cambio del backend
fly logs                                    # logs en vivo (indexador y API)
fly ssh console                             # shell en la máquina (la base está en /data/coffee.db)
fly secrets set TW_API_KEY=... PLATFORM_SECRET=S... DISPUTE_RESOLVER_SECRET=S...   # metas; nunca en fly.toml ni en el repo
```

**Contrato nuevo:** el backend se niega a arrancar si `CONTRACT_ID` cambia sobre la misma base (ver arriba). Después de redesplegar el contrato, cambiá `DATABASE_URL` en `fly.toml` a otro archivo (por ejemplo `sqlite:///data/coffee-v2.db`) o borrá `/data/coffee.db` con `fly ssh console`.

## Endpoints

Errores: `{ "error": "<código>", "message": "<texto>" }` con `creator_not_found`, `goal_not_found`, `transaction_not_found` (404), `invalid_address`, `invalid_cursor`, `invalid_query`, `invalid_profile`, `invalid_goal`, `invalid_transaction`, `invalid_rewards`, `invalid_wallet` (400), `invalid_signature`, `stale_signature` (401), `not_eligible`, `no_credential` (403), `goal_conflict` (409), `payload_too_large` (413), `transaction_failed` (422), `rate_limited` (429, con `Retry-After`), `trustless_work_error`, `acta_error`, `chain_error` (502), `goals_unavailable`, `rewards_unavailable`, `rewards_paused` (503) o `internal` (500).

| Endpoint | Equivale a | Respuesta |
|---|---|---|
| `GET /health` | | `{ "status": "ok", "indexedLedger": 6090000 }` (`null` antes de la primera sincronización) |
| `GET /api/creators/{handle}` | `resolveHandle` + `loadCreator` | `{ "owner", "handle", "price", "tips", "coffees", "total", "displayName", "bio", "avatarUrl", "supporterThreshold", "hasExclusive" }` o 404. `displayName`, `bio` y `avatarUrl` son el perfil off-chain, `null` si está vacío; `supporterThreshold` (3 por defecto) y `hasExclusive` vienen de las recompensas, nunca el contenido exclusivo |
| `GET /api/creators/{handle}/card.svg` | | Tarjeta SVG viva para incrustar en un `README.md` (`image/svg+xml`). Parámetros opcionales: `accent` (`leaf`, `ink`, `roast`, `caramel`), `banner` (`farm`, `afternoon`, `mist`), `wall` (`0`/`1`), `lang` (`es`/`en`). 404 si el creador no existe |
| `GET /api/creators/{handle}/button.svg` | | Botón rápido SVG por monto para `README.md` (`image/svg+xml`). Parámetros opcionales: `coffees` (`1` a `5`), `accent`, `lang`. Calcula el total en USDC según el precio del creador |
| `PUT /api/creators/{handle}/profile` | | Body `{ "displayName", "bio", "avatarUrl", "timestamp", "signature" }`. Responde igual que `GET /api/creators/{handle}`. Ver "Perfil firmado" abajo |
| `GET /api/creators/{handle}/tips?cursor=&limit=` | `loadTips` | `{ "tips": [{ "id", "from", "amount", "coffees", "message", "at", "txHash" }], "nextCursor" }`, del más nuevo al más viejo. `limit` de 1 a 100 (20 por defecto). `nextCursor` es `null` en la última página |
| `GET /api/handles/{handle}` | `resolveHandle` | `{ "owner": "G..." }` o 404 |
| `GET /api/owners/{owner}` | `loadCreator` | Igual que `/api/creators/{handle}`, o 404 |
| `GET /api/support/{creator}/{supporter}` | `loadSupport` | `{ "tips", "coffees", "total" }` (ceros si no hubo propinas, como el contrato) |
| `GET /api/stats` | `loadCreatorCount` | `{ "creators": 3 }` |
| `GET /api/creators/{handle}/goal` | | La meta más reciente del creador (cualquier estado menos borrador), o 404 `goal_not_found`. Ver "Metas" abajo |
| `POST /api/creators/{handle}/goal` | | Prepara el escrow de una meta nueva para que el creador firme |
| `GET /api/goals/{id}` | | Una meta por id |
| `POST /api/goals/{id}/contribute` | | Prepara un aporte para que quien aporta firme |
| `POST /api/goals/{id}/complete` | | Prepara "meta cumplida" para que el creador firme |
| `POST /api/goal-transactions/{id}` | | Recibe la transacción preparada, ya firmada; la envía, la confirma y devuelve la meta |
| `PUT /api/creators/{handle}/rewards` | | Body `{ "threshold", "exclusiveText", "exclusiveUrl", "ts", "signature" }`. Responde `{ "supporterThreshold", "hasExclusive" }`. Ver "Credencial Supporter" abajo |
| `GET /api/creators/{handle}/supporter?wallet=G...` | | `{ "threshold", "tips", "eligible", "credential" }` de esa wallet con ese creador |
| `POST /api/creators/{handle}/supporter` | | Body `{ "wallet" }`. Emite la credencial si corresponde; responde igual que el `GET` |
| `POST /api/creators/{handle}/exclusive` | | Body `{ "wallet", "ts", "scheme", "signature" }`. Responde `{ "text", "url" }` con `Cache-Control: no-store` |

`price` y `total` (y `amount` en cada propina) son strings con unidades del token (USDC tiene 7 decimales). `at` es la hora de cierre del ledger en ISO 8601.

### Perfil firmado

`PUT /api/creators/{handle}/profile` guarda nombre, bio y foto del creador en la tabla `profiles`. Decisión completa en [0010](../docs/decisiones/0010-perfil-off-chain.md).

- **Cuerpo:** hasta 8 KB (`PROFILE_BODY_MAX`); más grande, 413 `payload_too_large` sin leerlo.
- **Campos:** `displayName` hasta 50 caracteres, una línea, sin empezar con `@` (ni `＠` ni `﹫`, para que no pase por un handle); `bio` hasta 280, admite saltos de línea; `avatarUrl` solo `https://`, hasta 500. Nombre y bio rechazan caracteres invisibles de formato (Unicode Cf, por ejemplo U+200B o U+202E). Se recortan espacios y vacío (o `null`, o ausente) se guarda como `null`. Campos de más: 400.
- **`timestamp`:** segundos Unix del momento de firmar. Tiene que ser de hace 5 minutos o menos, no más de 60 segundos en el futuro según el reloj del servidor, y mayor que el del último guardado (si no, 401 `stale_signature`).
- **`signature`:** firma [SEP-53](https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0053.md) de la wallet dueña del handle (lo que devuelve `signMessage` de Freighter), en base64 o hex. Si no coincide, 401 `invalid_signature`.
- **Mensaje que se firma**, armado por el backend con los campos ya recortados (nunca se acepta del cliente), líneas unidas con `\n` y sin salto final:

  ```
  CoffeeOnChain profile update
  handle:<handle>
  name:<displayName o vacío>
  avatar:<avatarUrl o vacío>
  ts:<timestamp>
  bio:<bio o vacío>
  ```

  Lo arman `signed_message` (`src/modules/creators/profile.rs`) y `profileMessage` (`frontend/src/services/profile.ts`): cambiar uno sin el otro rompe toda edición.

### Metas

Decisión completa en [0011](../docs/decisiones/0011-metas-trustless-work.md). Escrow single-release de Trustless Work, un hito, una meta viva (`active` o `completed`) por creador. Montos en unidades del token (string decimal, 7 decimales) y siempre en centavos enteros (múltiplos de `100000`). Tiempos en segundos Unix. Cuerpos de hasta 64 KB.

**Preparar y firmar.** Los tres `POST` que preparan (crear, aportar, cumplir) responden 201 con lo de abajo. Tienen un límite de 10 pedidos por minuto por cliente (IP del header `Fly-Client-IP` solo si corre en Fly, es decir, si existe `FLY_APP_NAME`; si no, la del socket): al pasarlo, 429 `rate_limited`. Una wallet puede tener hasta 5 transacciones sin aplicar por meta en 15 minutos (409 si pide más). Toda transacción preparada vence (`maxTime`) 10 minutos después de prepararla; las de aportar y cumplir, además, a más tardar un segundo antes de la fecha límite. Si no llegó a la red para entonces, ya no puede llegar, y el backend la olvida 2 minutos después de su `maxTime` si el RPC no la muestra.

```json
{ "goalId": 1, "transactionId": "<hash hex>", "unsignedXdr": "AAAA...", "networkPassphrase": "Test SDF Network ; September 2015" }
```

La wallet firma `unsignedXdr` (Freighter: `signTransaction(unsignedXdr, { networkPassphrase, address })`) y el frontend manda `POST /api/goal-transactions/{transactionId}` con `{ "signedXdr": "<xdr firmado>" }` (límite aparte de 20 por minuto por cliente, 429 `rate_limited`). El backend exige que sea exactamente la transacción preparada y que lleve una firma válida de la wallet que tiene que firmarla (si no, 400 `invalid_transaction`, sin enviar nada); si ya pasó su `maxTime` y no está en la red, también 400 `invalid_transaction`. Vuelve a revisar el estado de la meta (409 `goal_conflict` si cambió), la envía por Trustless Work, espera hasta 30 s a que el RPC la confirme y responde la meta actualizada. Si la red la rechaza: 422 `transaction_failed`. Si no se confirmó a tiempo: 502 `chain_error`, y se puede mandar el mismo XDR firmado otra vez (si ya se aplicó, devuelve la meta sin reenviar nada). `transactionId` es el hash de la transacción (sirve para el explorador).

**Crear:** `POST /api/creators/{handle}/goal` con

```json
{ "title": "Cámara nueva", "description": "Subo el review en video", "target": "500000000", "deadline": 1765400000 }
```

`title` hasta 80 caracteres, una línea; `description` (el hito: qué entrega el creador) hasta 280, admite saltos de línea; los dos sin caracteres invisibles de formato. `target` de 1 a 100 000 USDC. `deadline` entre 2 minutos y 90 días desde ahora. Título y descripción quedan públicos en el escrow, on-chain. La firma el creador (la wallet dueña del handle). 409 si ya tiene una meta viva. El borrador se guarda recién cuando Trustless Work arma el deploy; el mismo pedido repetido devuelve la misma transacción mientras le queden al menos 2 minutos antes de su `maxTime` (si no, arma otra), y un creador puede tener hasta 5 borradores en 15 minutos (409 si pide más). Antes de activar la meta, el backend lee el escrow desplegado en la red y exige que sea el pedido (roles, monto, token, comisión 0); si no lo es, la meta no se crea (502 `trustless_work_error`).

**Aportar:** `POST /api/goals/{id}/contribute` con `{ "contributor": "G...", "amount": "25000000" }`. Solo metas `active` antes de su `deadline`, sin pasarse del objetivo (409 con lo que falta) y con hasta 49 wallets distintas por meta (la resolución paga hasta 50 direcciones y una queda para el creador). La firma `contributor`, que necesita trustline y saldo de USDC.

**Marcar cumplida:** `POST /api/goals/{id}/complete` con `{ "evidence": "https://..." }` (opcional, una línea, hasta 500; queda on-chain). Solo con la meta completa (aportes iguales al objetivo) y antes de la fecha límite. La firma el creador. Al confirmarse, el backend aprueba el hito y libera los fondos al creador en el mismo pedido; si un paso falla, la meta queda `completed` y el worker lo reintenta con espera creciente (20 s, 40 s, 80 s... hasta 10 minutos).

**Meta** (respuesta de los `GET` y de `POST /api/goal-transactions/{id}`):

```json
{
  "id": 1, "handle": "ana", "creator": "G...",
  "title": "Cámara nueva", "description": "Subo el review en video",
  "target": "500000000", "raised": "250000000",
  "contributors": 2, "contributionCount": 3,
  "deadline": 1765400000, "status": "active",
  "escrowId": "C...", "evidence": null, "createdAt": 1765000000,
  "releaseTxHash": null, "refundTxHash": null,
  "contributions": [{ "contributor": "G...", "amount": "100000000", "txHash": "...", "createdAt": 1765000100 }]
}
```

`status`: `active` (recibe aportes), `completed` (cumplida, liberando), `released` (fondos al creador), `refunding` (venció, devolviendo), `refunded` (aportes devueltos) o `expired` (venció sin aportes). `contributions` va del más nuevo al más viejo, hasta 50; los totales cuentan todos. Solo datos públicos: wallet, monto, fecha y hash, lo mismo que ya está on-chain.

`refundTxHash` solo aparece en metas `refunding` o `refunded`.

**Worker.** Cada 20 s:

1. Borra los borradores de más de 1 hora cuyo deploy nunca llegó a la red.
2. Pregunta al RPC por cada aporte o "cumplida" preparado y sin aplicar (la wallet pudo enviarlo a la red sin volver): si llegó, lo registra; si falló o venció hace más de 2 minutos, lo olvida.
3. Pasa a `refunding` las metas activas con la fecha límite vencida hace más de 30 s y con algo en el escrow (aportes registrados o saldo en la red), o a `expired` si no hay nada. Un aporte que llega a una meta `expired` la pasa a `refunding`.
4. Corre los pasos de plataforma pendientes: aprobar y liberar las `completed`, abrir la disputa (plataforma) y resolverla (segunda cuenta) en las `refunding`, devolviendo a cada wallet la suma de sus aportes y lo que sobre en el escrow al creador. Antes de cada paso lee el escrow en la red y saltea lo ya hecho; cada transacción de plataforma se guarda firmada antes de enviarla y, al reintentar, se busca por su hash antes de armar otra. Solo firma transacciones que hacen exactamente ese paso sobre ese escrow.

Si un paso falla, guarda el error en la meta, lo registra en el log y lo reintenta en el próximo ciclo.

### Credencial Supporter

Decisión completa en [0012](../docs/decisiones/0012-credencial-supporter-acta.md).

**Recompensas del creador.** `PUT /api/creators/{handle}/rewards` guarda en `creator_rewards` cuántas propinas pide (`threshold`, de 1 a 1000; cuenta propinas de al menos el precio de un cafecito del creador, no cafés ni monto total) y el contenido exclusivo: `exclusiveText` (hasta 1000 caracteres, admite saltos de línea, sin caracteres invisibles de formato) y `exclusiveUrl` (`https://`, hasta 300). Vacío o `null` se guarda como vacío. Mismas reglas que el perfil: cuerpo de hasta 16 KB, `ts` fresco y mayor que el del último guardado, firma SEP-53 de la wallet dueña del handle sobre:

```
CoffeeOnChain rewards update
handle:<handle>
threshold:<threshold>
url:<exclusiveUrl o vacío>
ts:<ts>
text:<exclusiveText o vacío>
```

Lo arman `signed_message` (`src/modules/creators/rewards.rs`) y `rewardsMessage` (`frontend/src/services/supporter.ts`).

**Estado del supporter.** `GET /api/creators/{handle}/supporter?wallet=G...` (60 por minuto por cliente, 429 `rate_limited`; 400 `invalid_wallet` sin una cuenta `G...`). Nunca consulta ACTA:

```json
{ "threshold": 3, "tips": 2, "eligible": false,
  "credential": { "status": "issued", "vcId": "sup-G...", "vault": "C...", "txHash": "<hash hex>", "issuedAt": 1765000000 } }
```

`tips` son las propinas de esa wallet al creador según el indexador, solo las de al menos el precio de un cafecito (`price` del creador, el del evento `register`) y nunca menos de 1 USDC (`MIN_COUNTED_TIP`); las más chicas no cuentan, para que wallets que se propinan 1 stroop (o un creador con un precio mínimo) no saquen credenciales que paga la plataforma. `eligible` es `tips >= threshold` con el umbral de hoy. `credential` es `null` si nunca la reclamó. `status`: `pending` (emitiendo, o enviada y sin confirmar), `issued`, `failed` (el último intento falló; reclamar otra vez reintenta) o `revoked` (el titular la revocó en su bóveda). `txHash` es `null` hasta que hay una transacción de emisión firmada (o si la bóveda ya tenía la credencial); `issuedAt` en segundos Unix, `null` hasta emitirla. La lectura resuelve una `pending` que ningún reclamo está atendiendo, así nunca queda `pending` para siempre: pasa a `issued` si su emisión llegó a la red, y a `failed` si falló on-chain, si venció sin verse hace más de 2 minutos o si quedó huérfana (sin emisión firmada y sin moverse en 10 minutos: el reclamo que la empezó se cortó). Solo lee el RPC, nunca envía nada.

**Reclamar.** `POST /api/creators/{handle}/supporter` con `{ "wallet": "G..." }` (5 por minuto por cliente, 429 `rate_limited`). Si la wallet no llega al umbral: 403 `not_eligible`. Con la credencial apagada por configuración: 503 `rewards_unavailable`. Un intento nuevo (no el reenvío de uno `pending`) se niega con 503 `rewards_paused` y log `error` si ya hubo 15 intentos para ese creador o 200 en total en las últimas 24 horas, o si la cuenta emisora tiene menos de 50 XLM; si su saldo no se puede leer, 502 `chain_error`. Si no, la cuenta emisora:

1. Consulta primero en el RPC de Soroban si la bóveda derivada de la wallet ya existe en la red (`LedgerKeyContractInstance`). Si no existe, pide a ACTA el deploy patrocinado (`POST /contracts/sponsored-vault/create`, `didUri` `did:pkh:stellar:testnet:<wallet>`). Si ACTA responde 409 `vault_already_exists`, también lo saltea.
2. Pide la emisión (`POST /contracts/vc/issue`) con `vcId` `sup-<wallet del creador>` y este `vcData` (sin datos personales; ACTA lo cifra antes de guardarlo):

   ```json
   { "@context": ["https://www.w3.org/ns/credentials/v2"], "type": ["VerifiableCredential", "CoffeeOnChainSupporter"],
     "credentialSubject": { "id": "did:pkh:stellar:testnet:<wallet>", "creator": "<wallet del creador>", "handle": "<handle>", "minTips": 3 } }
   ```

   Si ACTA responde 409 `vc_already_exists`, la bóveda ya la tiene (por ejemplo, de antes de esta base) y se registra como emitida.
3. Antes de firmar cada transacción, el backend le pone un vencimiento de 5 minutos y exige: fuente y pagador la cuenta emisora, una sola operación, comisión de red de hasta 3 XLM; el deploy, exactamente `deploy_sponsored(emisora, wallet, didUri, salt cero)` sobre la factory, sin otra autorización; la emisión, exactamente `issue(vcId, <payload>, bóveda, emisora, DID emisor)` sobre la bóveda de la wallet (derivada de la factory), con una sola sub-autorización: el `transfer` de XLM de la comisión, de hasta 5 XLM. Si algo no coincide, no firma: 502 `acta_error`.
4. Firma, guarda la emisión firmada antes de enviarla, la envía por el RPC y espera hasta 30 s a que se confirme.

Idempotente y de a uno: todo lo que firma y envía la cuenta emisora (despliegue de bóveda y emisión) pasa por un mismo candado, porque comparte número de secuencia; un reclamo que espera más de 5 s su turno responde 429 `rate_limited` con `Retry-After`. El candado se suelta apenas se envía la emisión (confirmarla solo lee el RPC); el despliegue de la bóveda sí se confirma con el candado, porque la emisión que sigue usa la secuencia siguiente. Antes de firmar algo nuevo, el reclamo siguiente espera a que la última transacción enviada por la emisora (despliegue o emisión) llegue, falle o venza; si sigue sin verse, 429 `rate_limited` sin armar nada. Una transacción que el RPC no puso en cola (`TRY_AGAIN_LATER`) no cuenta como enviada. Además hay exclusión por fila (creador, wallet) desde que empieza el reclamo hasta que se confirma su emisión: otro reclamo de la misma wallet (otra pestaña) recibe la credencial `pending` si la emisión ya salió, la `issued` o `revoked` tal cual, y si no 429 `rate_limited`; nunca arma otra ni devuelve el `failed` de un intento anterior mientras el primero trabaja. Una credencial `issued` o `revoked` se devuelve tal cual; una `pending` con transacción guardada se revisa por su hash y se reenvía la misma mientras pueda llegar (nunca se arma otra); una `failed` se reintenta. Por eso "Reclamar de nuevo", que la página ofrece si una `pending` tarda, es seguro. Errores: 502 `acta_error` (ACTA rechazó o no respondió; su texto queda en el log, no en la respuesta), 422 `transaction_failed` (la red la rechazó o no la aceptó nunca, como `txBadSeq`; queda `failed` y el próximo reclamo arma otra), 502 `chain_error` (enviada y sin confirmar, o el RPC no la tomó; queda `pending` y se puede reclamar otra vez), 503 `rewards_paused` o `rewards_unavailable` (ver arriba). Los mensajes al navegador son textos fijos: direcciones y motivos van solo al log.

**Contenido exclusivo.** `POST /api/creators/{handle}/exclusive` (20 por minuto por cliente) con

```json
{ "wallet": "G...", "ts": 1765000000, "scheme": "sep53", "signature": "<base64>" }
```

`scheme` es `sep53` (Freighter y otras wallets SEP-43) o `cavos` (`signMessage` de Cavos: ed25519 directo sobre `"Cavos Signed Message:\n" + <largo en bytes> + "\n" + mensaje`). El mensaje firmado es:

```
CoffeeOnChain exclusive access
handle:<handle>
wallet:<wallet>
ts:<ts>
```

`ts` con la misma ventana que el perfil (si no, 401 `stale_signature`); firma que no coincide, 401 `invalid_signature`. Responde `{ "text", "url" }` (`null` lo vacío) con `Cache-Control: no-store` si la wallet es la dueña del creador (siempre puede leer lo suyo: el editor lo precarga) o tiene la credencial `issued`; si no, 403 `no_credential`.

**Revocación.** La base dice quién tiene la credencial; la red solo se consulta para respetar una revocación del titular. Una credencial `issued` revisada hace más de 5 minutos se consulta en ACTA (`POST /contracts/vault/verify-vc`) solo al pedir el contenido exclusivo (nunca en el `GET` del estado, que no tiene firma y gastaría la cuota de ACTA); si responde `revoked`, pasa a `revoked`. Si ACTA no responde, vale lo de la base.

## Estructura

```
src/
  main.rs        arranca indexador y API, apagado ordenado (Ctrl+C / SIGTERM)
  app.rs         estado compartido, router, CORS, /health
  config.rs      variables de entorno
  db.rs          pool SQLite y migraciones
  error.rs       errores tipados y su respuesta HTTP
  clock.rs       hora Unix compartida
  stellar.rs     direcciones, IDs de evento, cursores y mensajes firmados (SEP-53 y Cavos)
  stellar_tx.rs  transacciones: hash, comparar la firmada con la preparada, vencimiento, firmar con la clave de plataforma, IDs de contrato
  soroban_rpc.rs lo que se le pide al RPC al firmar: estado de una transacción, enviarla, leer storage de un contrato
  http_json.rs   cliente HTTPS de las APIs JSON con API key (Trustless Work y ACTA)
  keccak.rs      Keccak-256 (para derivar la dirección de la bóveda ACTA; no hay crate en el árbol)
  rate_limit.rs  límite de pedidos por cliente, en memoria
  indexer/       loop de getEvents, decodificación XDR, cursor
  modules/
    creators/    creadores (evento register), perfil y recompensas off-chain firmados, handle, muro por handle
    tips/        propinas (evento tip), totales por supporter
    goals/       metas en escrow de Trustless Work: cliente HTTP de su API, revisión de cada transacción antes de firmar, lectura del escrow y confirmación en el RPC, worker
    rewards/     credencial Supporter con ACTA: cliente de su API, revisión de cada transacción antes de firmar, emisión, contenido exclusivo
```

Cada módulo tiene sus tablas, repositorio (trait más implementación SQLite), servicio y rutas. `creators` lee totales de `tips`; `goals` y `rewards` leen creadores (y `rewards`, propinas); `tips` no depende de nadie.

## Límites conocidos

- **El precio puede quedar viejo.** `set_price` no emite evento, así que `price` es el del registro. Arreglo posible: que el contrato emita un evento al cambiar el precio, o leer `creator(owner)` del contrato.
- **Retención del RPC.** El RPC guarda unos 7 días de ledgers en testnet. Si el backend arranca por primera vez más tarde que eso desde el deploy, o queda apagado más de eso, los eventos fuera de la ventana no se pueden leer y el log lo avisa como hueco. Para historia completa hace falta otra fuente (por ejemplo, un data lake de Stellar).
- Los totales se suman en Rust leyendo las propinas del creador en cada pedido: alcanza para la demo; si crece, conviene guardar agregados.
- **Credencial Supporter:** cada reclamo puede tardar hasta un minuto (dos transacciones) y los reclamos de distintas wallets van en fila: esperan el candado de la emisora (hasta 5 s) y que se vea la última transacción que envió; si no, 429 `rate_limited` y la página reintenta. El precio que cuenta para el umbral es el del registro: `set_price` no emite evento, así que tras un cambio de precio se sigue usando el viejo. Si la comisión de emisión de ACTA sube de 5 XLM, la emisión se detiene (502 `acta_error`) hasta revisar el tope. Cualquiera puede emitir en una bóveda ACTA, así que la red no prueba quién emitió: vale la base. Más en [0012](../docs/decisiones/0012-credencial-supporter-acta.md).
- **Metas:** límites y riesgos en [0011](../docs/decisiones/0011-metas-trustless-work.md). Los más visibles: USDC que llega al escrow por fuera de un aporte preparado por el backend va al creador al devolver; si el escrow tiene menos que lo registrado, la devolución no se envía y la meta queda en `refunding` con el error; Trustless Work cobra 0,3 % al liberar y al devolver; la aprobación es automática al marcar cumplida.
