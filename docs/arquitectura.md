# Arquitectura

Cómo encajan las piezas de CoffeeOnChain cuando corre: qué vive dónde, quién le habla a quién y qué costuras se rompen en silencio si cambiás un lado sin el otro.

Estado: **diseño para el MVP del hackathon**. Nada de esto está construido todavía. Lo marcado como _pendiente_ no está decidido; cuando se decida, va como un registro nuevo en [decisiones/](decisiones/README.md) y se actualiza acá.

## Topología

```
┌──────────────────────────── Navegador ────────────────────────────┐
│  frontend/  (stack pendiente)                                      │
│   · página pública del creador: perfil, botones de monto, muro     │
│   · metas con barra de progreso                                    │
│   · cómo se firma:                                                 │
│       Cavos (wallet embebida, email o passkey)  ← camino principal │
│       Freighter vía Stellar Wallets Kit         ← quien ya tiene   │
└───────┬───────────────────┬────────────────────┬──────────────────┘
        │ firma y envía     │ pide XDR sin firmar │ pide XDR sin firmar
        ▼                   ▼                    ▼
┌────────────────┐  ┌──────────────────┐  ┌──────────────────────┐
│ Contrato       │  │ ACTA             │  │ Trustless Work       │
│ CoffeeOnChain  │  │ credencial de    │  │ escrow por meta      │
│ (Soroban,      │  │ supporter        │  │ (API + contratos     │
│  contracts/)   │  │ (contratos       │  │  de Trustless Work)  │
│                │  │  Soroban de ACTA)│  │                      │
└───────┬────────┘  └──────────────────┘  └──────────┬───────────┘
        │ USDC directo, misma tx                     │ USDC al escrow;
        ▼                                            │ se libera al aprobar
  Wallet del creador ◄───────────────────────────────┘ el hito

        Eventos del contrato ──► el frontend los lee para armar el muro
        Datos off-chain (nombre, foto, bio) ──► almacenamiento _pendiente_
```

## Los cuatro flujos

### 1. Propina directa (núcleo)

Quien propina elige monto y mensaje público opcional, firma una llamada a `propinar` en nuestro contrato y el USDC va **de su wallet a la del creador en la misma transacción**. El contrato no guarda saldo ([0002](decisiones/0002-el-contrato-no-custodia-fondos.md)). Cada propina emite un evento con monto, quien paga, creador y mensaje; el muro se arma leyendo esos eventos, no una base de datos nuestra.

`require_auth` en toda función que mueva dinero o cambie un perfil: nadie propina en nombre de otro ni edita un perfil ajeno.

### 2. Cavos: cómo se paga

El camino principal para quien no tiene wallet de Stellar: entra con email o passkey y Cavos le crea una wallet embebida (cuenta clásica `G...`). Freighter queda para quien ya tiene una. Ver [0004](decisiones/0004-integrar-los-tres-tracks.md).

### 3. ACTA: credencial de supporter

Al juntar X cafecitos con un creador, quien apoya recibe una credencial verificable. El contenido exclusivo del creador se muestra solo si la wallet tiene esa credencial. Reemplaza el "token de acceso" que proponía `idea.md`. ACTA devuelve XDR sin firmar que firma la wallet del usuario.

### 4. Trustless Work: metas con garantía

El creador crea una meta con un hito. Los aportes a esa meta van a un escrow de Trustless Work (no a nuestro contrato) y se liberan al creador cuando el hito se aprueba; si no se cumple, vuelven a quienes aportaron. Es la única excepción a "el dinero va directo" ([0005](decisiones/0005-metas-en-escrow-propinas-directas.md)). Trustless Work también devuelve XDR sin firmar.

## Qué va on-chain y qué no

Regla completa en [0003](decisiones/0003-que-es-publico-y-que-no.md). Resumen:

| Dato | Dónde |
|---|---|
| Monto, wallets, fecha | On-chain (evento) |
| Mensaje público | On-chain (evento), permanente |
| Nombre, foto, bio, email | Off-chain, almacenamiento _pendiente_ |
| Mensaje privado, contenido exclusivo | Off-chain |

## Costuras que se rompen en silencio

Cosas que un lado asume del otro sin que nada lo verifique. Si tocás una, revisá el otro lado en el mismo cambio.

- **Forma del evento de propina.** El contrato lo emite y el frontend lo decodifica para el muro. Cambiar un campo, su tipo o el orden de los topics deja el muro vacío sin ningún error a la vista.
- **ID del contrato y red.** El frontend necesita el ID del contrato desplegado y la red (testnet). Un redeploy cambia el ID; si el frontend sigue apuntando al viejo, las propinas van a un contrato que nadie lee. Al redesplegar: actualizar `CONTRACT_ID` y `CONTRACT_START_LEDGER` en `frontend/src/config.ts`, regenerar `packages/coffee` y esta tabla.
- **Lectura del muro.** El RPC de testnet revisa unos 10 000 ledgers por consulta y guarda unos 7 días de eventos. `loadTips` pagina con el cursor desde `CONTRACT_START_LEDGER`. Propinas más viejas que la retención no aparecen en el muro, aunque sí cuentan en los totales del contrato.
- **Contrato del USDC.** USDC de testnet y de mainnet son activos distintos (emisores distintos). Va por configuración, nunca escrito en el código.
- **Quién firma el XDR de ACTA y Trustless Work.** Está sin confirmar que la wallet embebida de Cavos pueda firmar XDR de terceros. Si no puede, esas acciones se firman con Freighter y la demo tiene que mostrar ese camino. Ver [plan de entrega](plan-entrega-2026-12.md).
- **Umbral de la credencial.** "X cafecitos" se cuenta desde los eventos del contrato; quien emite la credencial de ACTA y el muro tienen que contar igual (mismo creador, mismo activo, misma red).

## Dónde está desplegado

| Pieza | Red | Dirección / URL |
|---|---|---|
| Contrato CoffeeOnChain | testnet | `CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG` (desplegado en el ledger ~6 086 000) |
| USDC (SAC de Circle) | testnet | `CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA` |
| Creador de prueba | testnet | `/cafecito_demo` (`GDED…E5RU`) |
| Frontend | | _pendiente_ |

Al desplegar, actualizá esta tabla en el mismo PR.
