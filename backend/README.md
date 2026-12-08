# backend

Backend de CoffeeOnChain en Rust: un monolito que indexa los eventos del contrato Soroban en SQLite y sirve una API para el frontend: lecturas y el perfil off-chain del creador.

- **No firma ni mueve fondos.** Firmar y enviar transacciones sigue pasando en el navegador, con la wallet de cada persona. La única escritura es el perfil off-chain (nombre, bio, foto por URL), y solo se acepta con una firma SEP-53 de la wallet dueña del handle ([0010](../docs/decisiones/0010-perfil-off-chain.md)).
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
| `PLATFORM_SECRET` | vacío | Reservada para el futuro (ACTA). Hoy no se usa. Nunca la subas |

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
fly secrets set PLATFORM_SECRET=S...        # cuando se use (ACTA). Nunca en fly.toml ni en el repo
```

**Contrato nuevo:** el backend se niega a arrancar si `CONTRACT_ID` cambia sobre la misma base (ver arriba). Después de redesplegar el contrato, cambiá `DATABASE_URL` en `fly.toml` a otro archivo (por ejemplo `sqlite:///data/coffee-v2.db`) o borrá `/data/coffee.db` con `fly ssh console`.

## Endpoints

Errores: `{ "error": "<código>", "message": "<texto>" }` con `creator_not_found` (404), `invalid_address`, `invalid_cursor`, `invalid_query`, `invalid_profile` (400), `invalid_signature`, `stale_signature` (401) o `internal` (500).

| Endpoint | Equivale a | Respuesta |
|---|---|---|
| `GET /health` | | `{ "status": "ok", "indexedLedger": 6090000 }` (`null` antes de la primera sincronización) |
| `GET /api/creators/{handle}` | `resolveHandle` + `loadCreator` | `{ "owner", "handle", "price", "tips", "coffees", "total", "displayName", "bio", "avatarUrl" }` o 404. Los tres últimos son el perfil off-chain, `null` si está vacío |
| `PUT /api/creators/{handle}/profile` | | Body `{ "displayName", "bio", "avatarUrl", "timestamp", "signature" }`. Responde igual que `GET /api/creators/{handle}`. Ver "Perfil firmado" abajo |
| `GET /api/creators/{handle}/tips?cursor=&limit=` | `loadTips` | `{ "tips": [{ "id", "from", "amount", "coffees", "message", "at", "txHash" }], "nextCursor" }`, del más nuevo al más viejo. `limit` de 1 a 100 (20 por defecto). `nextCursor` es `null` en la última página |
| `GET /api/handles/{handle}` | `resolveHandle` | `{ "owner": "G..." }` o 404 |
| `GET /api/owners/{owner}` | `loadCreator` | Igual que `/api/creators/{handle}`, o 404 |
| `GET /api/support/{creator}/{supporter}` | `loadSupport` | `{ "tips", "coffees", "total" }` (ceros si no hubo propinas, como el contrato) |
| `GET /api/stats` | `loadCreatorCount` | `{ "creators": 3 }` |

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

## Estructura

```
src/
  main.rs        arranca indexador y API, apagado ordenado (Ctrl+C / SIGTERM)
  app.rs         estado compartido, router, CORS, /health
  config.rs      variables de entorno
  db.rs          pool SQLite y migraciones
  error.rs       errores tipados y su respuesta HTTP
  stellar.rs     direcciones, IDs de evento, cursores y firmas SEP-53
  indexer/       loop de getEvents, decodificación XDR, cursor
  modules/
    creators/    creadores (evento register), perfil off-chain firmado, handle, muro por handle
    tips/        propinas (evento tip), totales por supporter
    goals/       metas en escrow de Trustless Work (todavía vacío)
    rewards/     credenciales de supporter con ACTA (todavía vacío)
```

Cada módulo tiene sus tablas, repositorio (trait más implementación SQLite), servicio y rutas. `creators` lee totales de `tips`; `tips` no depende de nadie.

## Límites conocidos

- **El precio puede quedar viejo.** `set_price` no emite evento, así que `price` es el del registro. Arreglo posible: que el contrato emita un evento al cambiar el precio, o leer `creator(owner)` del contrato.
- **Retención del RPC.** El RPC guarda unos 7 días de ledgers en testnet. Si el backend arranca por primera vez más tarde que eso desde el deploy, o queda apagado más de eso, los eventos fuera de la ventana no se pueden leer y el log lo avisa como hueco. Para historia completa hace falta otra fuente (por ejemplo, un data lake de Stellar).
- Los totales se suman en Rust leyendo las propinas del creador en cada pedido: alcanza para la demo; si crece, conviene guardar agregados.
