# Decisiones

Decisiones de producto y técnicas del equipo, escritas para que sobrevivan a la conversación (o al chat de WhatsApp) donde se tomaron.

Cada archivo es un registro con fecha: el contexto que teníamos, qué decidimos, qué cuesta y qué elegimos explícitamente **no** hacer. Si una decisión se revierte, no se edita la vieja: se agrega un archivo nuevo y la vieja se marca `Reemplazada por NNNN`.

## Cómo agregar una

1. Copiá la estructura de cualquier registro existente.
2. Número siguiente de cuatro dígitos y un nombre corto: `0006-stack-del-frontend.md`.
3. Campos de arriba: **Fecha**, **Estado** (`Aceptada`, `Propuesta`, `Reemplazada por NNNN`) y, si aplica, **Afecta** (qué carpetas toca).
4. Secciones: Contexto, Decisión, Qué cuesta, Qué no hacemos. Corto: una decisión que no entra en una pantalla probablemente son dos.
5. Agregá la fila en la tabla de abajo, en el mismo PR.

Qué merece un registro: elegir una librería o un servicio, la forma de los datos del contrato, la red, qué va on-chain, qué entra o sale del alcance. Qué no: nombres de variables, estilos, cosas que se deshacen en cinco minutos.

## Registro

| # | Decisión | Estado |
|---|---|---|
| [0001](0001-testnet-primero.md) | Testnet primero; mainnet solo si el equipo lo decide | Aceptada |
| [0002](0002-el-contrato-no-custodia-fondos.md) | El contrato no custodia fondos: la propina va directo al creador | Aceptada |
| [0003](0003-que-es-publico-y-que-no.md) | On-chain solo monto, wallets, fecha y mensaje público | Aceptada |
| [0004](0004-integrar-los-tres-tracks.md) | Integrar Cavos, ACTA y Trustless Work, cada uno con una función real | Aceptada |
| [0005](0005-metas-en-escrow-propinas-directas.md) | Las metas usan escrow de Trustless Work; las propinas siguen directas | Aceptada |
| [0006](0006-stack-del-frontend.md) | Contrato en Rust/Soroban, bindings TS generados, frontend Vite + React en Vercel | Aceptada (el punto "sin backend propio", reemplazado por 0007) |
| [0007](0007-backend-monolito-rust.md) | Backend monolito en Rust (axum + SQLite) que indexa el contrato y guarda lo off-chain; las firmas de usuarios siguen en el navegador | Aceptada |
| [0008](0008-cavos-kit-para-propinas.md) | Cavos con `@cavos/kit` 0.7.0 fijado, solo para propinar (email o Google); registrar sigue con Freighter | Aceptada (2026-12-07; el alcance "solo propinar" y "registrar sigue con Freighter", reemplazado por 0014) |
| [0009](0009-hosting-fly-vercel.md) | Backend en Fly.io (una máquina, SQLite en volumen) y frontend en Vercel desde GitHub; CORS por `ALLOWED_ORIGIN` | Aceptada (2026-12-07) |
| [0010](0010-perfil-off-chain.md) | Perfil del creador (nombre, bio, foto por URL) en el SQLite del backend; solo el dueño lo edita, con una firma SEP-53 de su wallet | Aceptada (2026-12-07; "solo SEP-53" y "editar con Cavos fuera", reemplazados por 0014) |
| [0011](0011-metas-trustless-work.md) | Metas con escrow single-release de Trustless Work: el creador crea y marca cumplida con Freighter; el backend aprueba y libera, o abre la disputa y devuelve a cada aportante | Aceptada (2026-12-08) |
| [0012](0012-credencial-supporter-acta.md) | Credencial "Supporter" de ACTA: umbral de propinas por creador; la emite la plataforma desde el backend, revisando cada transacción antes de firmar; la base es la fuente de verdad; desbloquea texto y link exclusivos off-chain | Aceptada (2026-12-08) |
| [0013](0013-frontend-por-features.md) | Frontend organizado por features (`routes/`, `features/<área>/`, `components/{layout,ui}`) con tabla central de rutas; sigue el router propio | Aceptada (2026-12-08) |
| [0014](0014-cavos-crea-y-edita-paginas.md) | Cavos también crea la página del creador (`register` por el relayer) y edita perfil y recompensas con su firma de mensajes (`scheme` en los PUT) | Propuesta (2026-12-08) |

Todas se tomaron el 2026-12-05 salvo que el archivo diga otra cosa.

## Pendientes de decidir

Cuando se decidan, cada una pasa a ser un registro nuevo:

- Quién hace cada parte.
