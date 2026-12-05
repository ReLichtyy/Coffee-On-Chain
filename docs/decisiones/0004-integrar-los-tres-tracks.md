# 0004: Integrar los tres tracks, cada uno con una función real

- **Fecha:** 2026-12-05
- **Estado:** Aceptada
- **Afecta:** `frontend/`, alcance del MVP

## Contexto

El 3 de diciembre se anunciaron tres tracks con premio extra de $150 a $200 cada uno, y un proyecto puede competir en varios ([hackathon.md](../hackathon.md)). Los tres funcionan en testnet. Un jurado distingue una integración que resuelve algo de una puesta de adorno.

## Decisión

Integramos los tres, cada uno resolviendo un problema que el producto ya tenía:

| Track | Problema que resuelve | Rol en el producto |
|---|---|---|
| **Cavos** | Riesgo número 1 de la idea: la gente no tiene wallet de Stellar | Quien propina entra con email o passkey y paga con wallet embebida. Freighter queda como opción |
| **ACTA** | Las recompensas necesitaban un "token de acceso" propio | Credencial verificable de supporter al juntar X cafecitos; desbloquea el contenido exclusivo |
| **Trustless Work** | Una meta pide confianza en que el creador cumple | Los aportes a la meta quedan en escrow hasta que se aprueba el hito ([0005](0005-metas-en-escrow-propinas-directas.md)) |

Orden de construcción: núcleo + Cavos, después ACTA, después Trustless Work. Si algo se traba, se recorta desde el final; el núcleo nunca. Detalle en [alcance-mvp.md](../alcance-mvp.md).

## Qué cuesta

- Tres SDKs externos en cinco días. Antes de usar cada uno hay que leer su documentación actual, no usarlo de memoria.
- Riesgo abierto: no está confirmado que la wallet de Cavos firme el XDR que devuelven ACTA y Trustless Work. Si no puede, esas acciones van con Freighter. Seguimiento en el [plan de entrega](../plan-entrega-2026-12.md).

## Qué no hacemos

- Integrar un track solo para postular, sin función en el flujo de la demo.
- Construir nuestro propio sistema de credenciales o de escrow.
