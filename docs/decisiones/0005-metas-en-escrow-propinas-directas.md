# 0005: Las metas usan escrow; las propinas siguen directas

- **Fecha:** 2026-12-05
- **Estado:** Aceptada
- **Afecta:** `contracts/`, `frontend/`

## Contexto

Una meta ("50 cafecitos para la cámara; a cambio subo el review") le pide a quien aporta que confíe en que el creador va a cumplir. Con propinas directas no hay garantía: el dinero ya es del creador. A la vez, [0002](0002-el-contrato-no-custodia-fondos.md) promete que el dinero va directo.

## Decisión

- **Propina normal:** directa, como dice 0002.
- **Aporte a una meta:** va a un escrow de Trustless Work. Se libera al creador cuando el hito se aprueba; si no se cumple, vuelve a quienes aportaron.

El escrow es de Trustless Work, no de nuestro contrato: seguimos sin custodiar fondos.

## Qué cuesta

- Dos caminos de pago en la UI. Quien aporta tiene que entender cuál está usando ("propina" frente a "aporte a la meta").
- Hay que definir quién aprueba el hito. _Pendiente_: se decide al integrar Trustless Work, con su propio registro.

## Qué no hacemos

- Escrow propio en nuestro contrato.
- Usar escrow para las propinas normales.
