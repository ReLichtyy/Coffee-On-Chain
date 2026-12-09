# CoffeeOnChain

Invitale un cafecito a cualquier creador, pagado en USDC sobre Stellar, con un recibo público y verificable.

Proyecto para el [Pura Vida Hackathon](https://hackathon.oppialabs.com/) (Oppia Labs, BAF y Stellar). Construido sobre **Stellar y Soroban**, con los tres tracks integrados: **Cavos**, **Trustless Work** y **ACTA**. Corre en **Stellar testnet**: los USDC de la demo no tienen valor real.

## Entrega

| Entregable | Link |
|---|---|
| Video del pitch y la demo | https://youtu.be/psYQC-0xCxI |
| Pitch | [docs/entrega/pitch.html](docs/entrega/pitch.html) |
| Scope of Work (Instawards) | [docs/entrega/sow.docx](docs/entrega/sow.docx) |
| App en vivo (testnet) | https://coffee-on-chain.vercel.app |
| Equipo | [abajo](#equipo) |

## Probalo

| Qué | Dónde |
|---|---|
| App web | https://coffee-on-chain.vercel.app |
| Creador de demo (propinas reales en testnet) | https://coffee-on-chain.vercel.app/cafecito_demo |
| API (backend) | https://coffeeonchain-api.fly.dev (estado en [`/health`](https://coffeeonchain-api.fly.dev/health)) |
| Contrato en el explorador | [stellar.expert (testnet)](https://stellar.expert/explorer/testnet/contract/CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG) |
| Código | https://github.com/ReLichtyy/Coffee-On-Chain |

Para propinar en testnet en 3 pasos:

1. Abrí https://coffee-on-chain.vercel.app/cafecito_demo y entrá con tu email o Google (Cavos te crea la wallet) o conectá Freighter.
2. Copiá tu dirección y pedí USDC de prueba en https://faucet.circle.com (red Stellar).
3. Elegí cuántos cafecitos, escribí un mensaje y firmá. La propina aparece en el muro con el link a su transacción.

### Tarjeta viva para README (embed accionable)

Cualquier creador puede personalizar color, banner y muro desde su página en CoffeeOnChain y pegar su tarjeta viva en un `README.md` de GitHub. Los datos se leen directo del indexador on-chain y hacer clic abre la página para invitar un cafecito:

[![CoffeeOnChain · @cafecito_demo](https://coffeeonchain-api.fly.dev/api/creators/cafecito_demo/card.svg?accent=leaf&banner=farm&wall=1)](https://coffee-on-chain.vercel.app/cafecito_demo)

[![1 cafecito](https://coffeeonchain-api.fly.dev/api/creators/cafecito_demo/button.svg?coffees=1&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=1) [![3 cafecitos](https://coffeeonchain-api.fly.dev/api/creators/cafecito_demo/button.svg?coffees=3&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=3) [![5 cafecitos](https://coffeeonchain-api.fly.dev/api/creators/cafecito_demo/button.svg?coffees=5&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=5)

```markdown
[![CoffeeOnChain · @cafecito_demo](https://coffeeonchain-api.fly.dev/api/creators/cafecito_demo/card.svg?accent=leaf&banner=farm&wall=1)](https://coffee-on-chain.vercel.app/cafecito_demo)

[![1 cafecito](https://coffeeonchain-api.fly.dev/api/creators/cafecito_demo/button.svg?coffees=1&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=1) [![3 cafecitos](https://coffeeonchain-api.fly.dev/api/creators/cafecito_demo/button.svg?coffees=3&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=3) [![5 cafecitos](https://coffeeonchain-api.fly.dev/api/creators/cafecito_demo/button.svg?coffees=5&accent=leaf)](https://coffee-on-chain.vercel.app/cafecito_demo?coffees=5)
```

Parámetros opcionales del SVG: `accent` (`leaf`, `ink`, `roast`, `caramel`), `banner` (`farm`, `afternoon`, `mist`), `wall` (`0` o `1`), `coffees` (`1` a `5` en `/button.svg` y en `?coffees=` de la página) y `lang` (`es` o `en`).

## El problema

- Las plataformas de propinas con tarjeta se quedan con una comisión (la de la plataforma más la del procesador de pagos) y retienen el dinero hasta pagarle al creador.
- En Latinoamérica muchas personas no tienen una tarjeta aceptada internacionalmente, y muchos creadores no pueden cobrar con esas plataformas.
- El apoyo no se puede comprobar: "500 cafés" es un número que muestra la plataforma, no algo que cualquiera pueda verificar.
- Las propinas cripto que existen suelen estar en redes donde la comisión de red se come una propina de 3 USD, o pasan por una plataforma que custodia los fondos.
- Y el obstáculo más grande: casi nadie tiene una wallet de Stellar.

## La solución

CoffeeOnChain es un "Buy Me a Coffee" nativo de Stellar:

- Cada creador tiene su página (`/tu_usuario`) con su precio del cafecito y un muro de propinas.
- Quien apoya paga en USDC y **el dinero va directo de su wallet a la del creador, en la misma transacción**. Nuestro contrato nunca guarda saldo.
- Cada propina emite un evento on-chain: el muro es un recibo público, con el link a la transacción de cada cafecito.
- Quien no tiene wallet entra con email o Google y paga sin instalar nada y sin pagar comisión de red.
- El creador puede abrir metas con garantía (el dinero espera en un escrow) y premiar a quienes más lo apoyan con una credencial verificable que desbloquea contenido exclusivo.

Lema: **propinas verificables, personas privadas.**

## Cómo funciona una propina

1. El creador se registra en el contrato (`register`): usuario único y precio del cafecito, firmado con su wallet.
2. Quien apoya elige cuántos cafecitos y un mensaje público opcional, y firma la llamada a `tip`.
3. El contrato transfiere el USDC de quien paga al creador en esa misma transacción y emite un evento `tip`.
4. El backend indexa los eventos del contrato y sirve el muro; cada recibo enlaza a su transacción en el explorador.

`require_auth` en toda función que mueve dinero o cambia un perfil: nadie propina en nombre de otro ni edita un perfil ajeno.

## Los tres tracks

Cada integración tiene una función real en el producto ([decisión 0004](docs/decisiones/0004-integrar-los-tres-tracks.md)). Resumen para el jurado de cada track:

| Track | Qué resuelve | Dónde probarlo | Código principal |
|---|---|---|---|
| Stellar / Soroban | Propina directa en USDC y muro verificable | `/cafecito_demo`: invitar un cafecito y abrir el recibo en stellar.expert | [contracts/coffee/src/lib.rs](contracts/coffee/src/lib.rs), [backend/src/indexer/](backend/src/indexer/) |
| Cavos | Entrar sin wallet y propinar sin pagar gas | `/cafecito_demo` > conectar > "Entrar con Google" o con email | [frontend/src/wallet/cavos.ts](frontend/src/wallet/cavos.ts), [frontend/src/wallet/CavosBridge.tsx](frontend/src/wallet/CavosBridge.tsx) |
| Trustless Work | Metas del creador con el dinero en escrow, liberación o devolución | Página de un creador > sección de metas (crear y aportar con Freighter) | [backend/src/modules/goals/](backend/src/modules/goals/), [frontend/src/components/GoalSection.tsx](frontend/src/components/GoalSection.tsx) |
| ACTA | Credencial Supporter que desbloquea contenido exclusivo | Página de un creador > "Recompensas para supporters", después de 3 propinas | [backend/src/modules/rewards/](backend/src/modules/rewards/), [frontend/src/components/SupporterSection.tsx](frontend/src/components/SupporterSection.tsx) |

### Cavos: login social y propina sin gas

- Quien apoya entra con su **email (código) o con Google** y Cavos le crea una wallet embebida de Stellar (cuenta clásica `G...`). Sin seed phrase ni extensión.
- El relayer de Cavos crea la cuenta, agrega la trustline de USDC y **paga la comisión de red de la propina y del registro de la página**: quien apoya solo necesita USDC.
- Quien crea su página de creador también puede hacerlo con Cavos: el relayer envía `register` y la edición de perfil y recompensas se firma con `signMessage` de Cavos. Las metas siguen con wallet de navegador.
- Freighter (vía Stellar Wallets Kit) sigue disponible para quien ya tiene wallet.
- Detalle: [decisión 0008](docs/decisiones/0008-cavos-kit-para-propinas.md) y [decisión 0014](docs/decisiones/0014-cavos-crea-y-edita-paginas.md) (aún sin probar a mano en testnet).

### Trustless Work: metas con escrow

- El creador abre una meta ("50 USDC para la tableta; a cambio subo el tutorial") con objetivo y fecha límite.
- Cada meta es un **escrow single-release** de Trustless Work con un hito. Los aportes van al escrow, no a nuestro contrato ni a la wallet del creador. Es la única excepción a "el dinero va directo".
- Si se junta el objetivo antes de la fecha límite, el creador la marca cumplida y **la plataforma aprueba el hito y libera** los fondos al creador.
- Si vence sin cumplirse, la plataforma abre una disputa y la resuelve **devolviendo a cada aportante** lo que puso, directo desde el escrow.
- Trustless Work cobra 0,3 % al liberar y al devolver. Las metas se firman con Freighter (no está probado que Cavos firme el XDR de Trustless Work).
- Detalle: [decisión 0011](docs/decisiones/0011-metas-trustless-work.md).

### ACTA: credencial de supporter

- Cada creador define un umbral (3 propinas por defecto, cada una de al menos un cafecito y mínimo 1 USDC) y un texto y link exclusivos, guardados **off-chain** con una firma de su wallet.
- Al llegar al umbral, quien apoya pulsa "Reclamar credencial": el backend cuenta sus propinas indexadas y la plataforma emite una **credencial verificable "Supporter" de ACTA** en su bóveda. El supporter no firma ni paga nada para recibirla.
- Para **ver el contenido exclusivo**, la wallet firma un mensaje (SEP-53 con Freighter, o `signMessage` con Cavos). No es una transacción y no cuesta nada; el backend entrega el contenido solo si esa wallet tiene la credencial.
- Detalle: [decisión 0012](docs/decisiones/0012-credencial-supporter-acta.md).

## Qué es público y qué no

| Dato | Dónde |
|---|---|
| Monto, wallets, fecha, mensaje público de la propina | On-chain (evento del contrato), permanente |
| Nombre, bio y foto del creador | Off-chain, en el backend; solo el dueño los edita, con una firma de su wallet |
| Contenido exclusivo para supporters | Off-chain, en el backend; solo con credencial |
| Credencial Supporter | On-chain en la bóveda ACTA del supporter, cifrada |
| Título, descripción y prueba de una meta | On-chain, en el escrow |

Regla completa: [decisión 0003](docs/decisiones/0003-que-es-publico-y-que-no.md).

## Arquitectura

```
Navegador (frontend/, Vite + React)
  · firma con Cavos (wallet embebida) o Freighter
  · propina ──────────────► Contrato CoffeeOnChain (Soroban) ──► USDC directo al creador
  · lee y pide XDR ───────► Backend (backend/, Rust + axum + SQLite, en Fly.io)
                              · indexa los eventos del contrato y sirve el muro
                              · habla con Trustless Work (metas) y ACTA (credenciales)
                              · firma solo como plataforma (liberar, devolver, emitir)
```

- Lo que hace una persona (registrarse, propinar, aportar) lo firma su wallet en el navegador. El backend nunca firma por un usuario.
- Las API keys de Trustless Work y ACTA, y las claves de plataforma, viven solo en los secretos del backend.

Detalle completo, flujos y costuras: [docs/arquitectura.md](docs/arquitectura.md).

## Contrato desplegado (testnet)

| Pieza | Dirección |
|---|---|
| Contrato CoffeeOnChain | `CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG` (desplegado cerca del ledger 6 086 000) |
| USDC (SAC de Circle) | `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA` |
| Emisor de USDC (Circle, testnet) | `GBBD47IF6LWK7P7MDEVSCWR7DPUWV3NY3DTQEVFL4NAT4AQH3ZLLFLA5` |
| Creador de demo | `/cafecito_demo` (`GDEDDZ3ELGQKIJISSB2GMLTDJIIQFWCZOV6KUMY5ZRJWDBRVEXFQE5RU`) |

Funciones del contrato: `register`, `set_price`, `tip` y lecturas (`creator`, `resolve`, `support`, `token`, `creators`). Ver [contracts/README.md](contracts/README.md).

## Correrlo local

Requisitos: Node.js `^20.19.0` o `>=22.12.0` (lo pide Vite 8), Rust 1.94 o más nuevo para el backend y, solo para compilar o desplegar el contrato, la [Stellar CLI](https://developers.stellar.org/docs/tools/cli).

**Frontend** (npm workspaces, desde la raíz):

```bash
npm install     # instala todo y compila los bindings del contrato (packages/coffee)
npm run dev     # http://localhost:5173
```

Otros scripts de la raíz: `npm run build`, `npm run typecheck`, `npm run lint`. Las pruebas del frontend: `npm test -w frontend`. Variables opcionales en `frontend/.env.example` (`VITE_API_URL`, `VITE_CAVOS_APP_ID`, `VITE_CONTRACT_ID`); ver [frontend/README.md](frontend/README.md).

**Backend:**

```bash
cd backend
cp .env.example .env      # opcional: sin .env usa los valores de testnet
cargo run                 # API en http://localhost:8080
cargo test
```

Sin las claves de Trustless Work y ACTA, el backend indexa y sirve el muro igual; las metas y la emisión de credenciales responden 503 hasta configurarlas. Ver [backend/README.md](backend/README.md).

**Contrato:**

```bash
cargo test                 # desde la raíz o contracts/coffee
stellar contract build     # genera target/wasm32v1-none/release/coffee.wasm
```

Cómo desplegarlo y regenerar los bindings: [contracts/README.md](contracts/README.md).

## Estado de la entrega

- [x] Contrato desplegado en testnet.
- [x] Frontend y backend publicados (URLs de arriba).
- [x] Propinas directas y muro leído del backend (`/cafecito_demo` tiene propinas reales).
- [x] Tarjeta SVG viva para incrustar en `README.md` (`GET /api/creators/{handle}/card.svg` y generador en la app).
- [x] Cavos: login con email o Google y propina sin gas integrados en producción (pendiente última verificación manual con cuenta activa).
- [x] Trustless Work: metas con escrow probadas de punta a punta en producción (`e2e_goals_a_lhmg` liberada en tx `c78c9626...`, `e2e_goals_b_lhmg` devuelta en tx `f9882783...`).
- [x] ACTA: credencial Supporter y contenido exclusivo probados de punta a punta en producción (`e2e_acta_exf5kj`, emisión en tx `322696a3...`, verificación `valid` y acceso firmado SEP-53/Cavos).

## Entregables del hackathon

- [Scope of Work de Instawards, listo para entregar](docs/entrega/sow.docx)
- [Presentación del pitch](docs/entrega/pitch.html)

## Estructura

| Carpeta | Qué tiene |
|---|---|
| [contracts/](contracts/) | Contrato Soroban (Rust) |
| [frontend/](frontend/) | App web: página del creador, muro, metas y credencial |
| [backend/](backend/) | Backend en Rust: indexa los eventos del contrato, sirve la API y opera Trustless Work y ACTA |
| [packages/](packages/) | Bindings TypeScript generados del contrato |
| [widget/](widget/) | Widget incrustable de una línea (después del MVP) |
| [scripts/](scripts/) | Deploy y utilidades de testnet |
| [docs/](docs/) | Idea, hackathon, alcance, arquitectura, decisiones, plan y entregables |

## Documentación

- [La idea completa](docs/idea.md)
- [Reglas y fechas del hackathon](docs/hackathon.md)
- [Alcance del MVP](docs/alcance-mvp.md)
- [Arquitectura](docs/arquitectura.md)
- [Decisiones](docs/decisiones/README.md)
- [Plan de entrega y checklist](docs/plan-entrega-2026-12.md)
- [Entregables: SOW y pitch](docs/entrega/)
- [Cómo trabajamos](CONTRIBUTING.md)
- [Guía para agentes de IA](AGENTS.md)

## Equipo

Equipo **Coffee on chain**, de Costa Rica, para el Pura Vida Hackathon.

| Nombre | Rol | GitHub |
|---|---|---|
| Joshua Calero | Backend, deploy e integración de Cavos, Trustless Work y ACTA | [@ReLichtyy](https://github.com/ReLichtyy) |
| Frederic Jasmin | Contrato Soroban, primera versión de la web y logo | [@fredericjasmin](https://github.com/fredericjasmin) |
| Elías Castro Soto | Frontend, reestructuración y QA | [@Relict17-NotABot](https://github.com/Relict17-NotABot) |
