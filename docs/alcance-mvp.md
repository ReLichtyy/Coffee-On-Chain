# Alcance del MVP (entrega del hackathon)

Demo de punta a punta en testnet, integrando los 3 tracks del hackathon (Cavos, Trustless Work, ACTA). Cada integración tiene una función real en el producto; ninguna está de adorno.

## Las 4 piezas

### 1. Núcleo: propinas directas (contrato propio, `contracts/`)
- Registrar creador (wallet destino, precio del cafecito).
- Propinar en USDC: el dinero va directo al creador en la misma transacción.
- Evento por cada propina (monto, mensaje público opcional, quien paga) para armar el muro.
- Página pública del creador (`frontend/`): foto, bio, botones de monto, muro de cafecitos.

### 2. Cavos: cómo se paga
- Quien propina entra con email o passkey y paga con una wallet embebida, sin seed phrase ni extensión.
- Freighter (Stellar Wallets Kit) queda como opción para quien ya tiene wallet.
- Resuelve el riesgo número 1 de la idea: "la gente no tiene wallet de Stellar".

### 3. ACTA: recompensas para supporters
- Al juntar X cafecitos con un creador, quien apoya recibe una credencial verificable de "Supporter" (o "Top fan").
- La credencial desbloquea el contenido exclusivo del creador. Reemplaza el "token de acceso" de `idea.md`.

### 4. Trustless Work: metas con garantía
- El creador crea una meta con un hito ("50 cafecitos para la cámara; a cambio subo el review").
- Los aportes a la meta quedan en un escrow de Trustless Work y se liberan al creador cuando el hito se aprueba. Si no se cumple, vuelven a quienes aportaron.
- Las propinas normales siguen siendo directas; solo las metas usan escrow.

## Orden de construcción

1. Núcleo + Cavos (la demo base tiene que funcionar sola).
2. ACTA.
3. Trustless Work.

Si algo se traba, se recorta desde el final de esta lista; el núcleo nunca.

## Queda fuera (por ahora)

- Widget incrustable (`widget/`), badge de GitHub, overlay de streams.
- Propinas recurrentes, anchors, mainnet, plan Pro.

## Pendiente de decidir en equipo

- Stack del frontend (framework, hosting).
- Dónde guardar los datos off-chain del perfil (nombre, foto, bio).
- Quién hace cada parte.

Antes de integrar cada track, leer su documentación actual (links en [hackathon.md](hackathon.md)) y confirmar que funciona en Stellar testnet. Lo que se decida va como registro nuevo en [decisiones/](decisiones/README.md). Orden y checklist de entrega: [plan-entrega-2026-12.md](plan-entrega-2026-12.md).
