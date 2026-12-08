# backend

Backend de CoffeeOnChain en Rust: un monolito que indexa los eventos del contrato Soroban en SQLite y sirve una API de solo lectura para el frontend.

- **Solo lee.** Firmar y enviar transacciones sigue pasando en el navegador, con la wallet de cada persona. El backend no guarda ni mueve fondos.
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

Cuando el frontend tenga dominio en Vercel, descomentá `ALLOWED_ORIGIN` en `[env]` de `fly.toml` con ese origen exacto (por ejemplo `https://<proyecto>.vercel.app`, sin barra final; varios separados por coma) y corré `fly deploy` otra vez. No es secreto. Sin eso, el navegador bloquea las lecturas por CORS.

Después:

```bash
fly deploy                                  # cada cambio del backend
fly logs                                    # logs en vivo (indexador y API)
fly ssh console                             # shell en la máquina (la base está en /data/coffee.db)
fly secrets set PLATFORM_SECRET=S...        # cuando se use (ACTA). Nunca en fly.toml ni en el repo
```

**Contrato nuevo:** el backend se niega a arrancar si `CONTRACT_ID` cambia sobre la misma base (ver arriba). Después de redesplegar el contrato, cambiá `DATABASE_URL` en `fly.toml` a otro archivo (por ejemplo `sqlite:///data/coffee-v2.db`) o borrá `/data/coffee.db` con `fly ssh console`.

## Endpoints

Errores: `{ "error": "<código>", "message": "<texto>" }` con `creator_not_found` (404), `invalid_address`, `invalid_cursor`, `invalid_query` (400) o `internal` (500).

| Endpoint | Equivale a | Respuesta |
|---|---|---|
| `GET /health` | | `{ "status": "ok", "indexedLedger": 6090000 }` (`null` antes de la primera sincronización) |
| `GET /api/creators/{handle}` | `resolveHandle` + `loadCreator` | `{ "owner", "handle", "price", "tips", "coffees", "total" }` o 404 |
| `GET /api/creators/{handle}/tips?cursor=&limit=` | `loadTips` | `{ "tips": [{ "id", "from", "amount", "coffees", "message", "at", "txHash" }], "nextCursor" }`, del más nuevo al más viejo. `limit` de 1 a 100 (20 por defecto). `nextCursor` es `null` en la última página |
| `GET /api/handles/{handle}` | `resolveHandle` | `{ "owner": "G..." }` o 404 |
| `GET /api/owners/{owner}` | `loadCreator` | Igual que `/api/creators/{handle}`, o 404 |
| `GET /api/support/{creator}/{supporter}` | `loadSupport` | `{ "tips", "coffees", "total" }` (ceros si no hubo propinas, como el contrato) |
| `GET /api/stats` | `loadCreatorCount` | `{ "creators": 3 }` |

`price` y `total` (y `amount` en cada propina) son strings con unidades del token (USDC tiene 7 decimales). `at` es la hora de cierre del ledger en ISO 8601.

## Estructura

```
src/
  main.rs        arranca indexador y API, apagado ordenado (Ctrl+C / SIGTERM)
  app.rs         estado compartido, router, CORS, /health
  config.rs      variables de entorno
  db.rs          pool SQLite y migraciones
  error.rs       errores tipados y su respuesta HTTP
  stellar.rs     direcciones, IDs de evento y cursores
  indexer/       loop de getEvents, decodificación XDR, cursor
  modules/
    creators/    perfiles (evento register), handle, muro por handle
    tips/        propinas (evento tip), totales por supporter
    goals/       metas en escrow de Trustless Work (todavía vacío)
    rewards/     credenciales de supporter con ACTA (todavía vacío)
```

Cada módulo tiene sus tablas, repositorio (trait más implementación SQLite), servicio y rutas. `creators` lee totales de `tips`; `tips` no depende de nadie.

## Límites conocidos

- **El precio puede quedar viejo.** `set_price` no emite evento, así que `price` es el del registro. Arreglo posible: que el contrato emita un evento al cambiar el precio, o leer `creator(owner)` del contrato.
- **Retención del RPC.** El RPC guarda unos 7 días de ledgers en testnet. Si el backend arranca por primera vez más tarde que eso desde el deploy, o queda apagado más de eso, los eventos fuera de la ventana no se pueden leer y el log lo avisa como hueco. Para historia completa hace falta otra fuente (por ejemplo, un data lake de Stellar).
- Los totales se suman en Rust leyendo las propinas del creador en cada pedido: alcanza para la demo; si crece, conviene guardar agregados.
