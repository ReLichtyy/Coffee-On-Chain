# Pura Vida Hackathon

Fuente: https://hackathon.oppialabs.com/ (revisada el 2026-12-04). Organiza Oppia Labs junto con BAF y Stellar. El premio es el referido de BAF para aplicar a **Instawards** (Stellar Community Fund).

Las reglas completas se explicaron en la sesión de apertura (1 de diciembre). Si ahí se dijo algo que no está acá, agregalo.

## Fechas

| Fecha | Qué pasa |
|---|---|
| 25 nov | Abren inscripciones |
| 1 dic | Sesión de apertura (virtual, Luma) |
| 1 al 8 dic | Días de hackathon |
| **8 dic, 11:59 p. m.** | **Cierre de entregas** (la web no indica zona horaria; asumimos hora de Costa Rica) |
| 9 y 10 dic | El jurado elige 6 ganadores |
| 16 dic | Reconocimiento en la Pura Vida Conference |

## Requisitos

- El producto tiene que estar **construido en Stellar** y resolver un problema real. Cualquier categoría.
- Equipos de 1 a 5 personas, **todas de Costa Rica**. Cada persona en un solo equipo.
- Se puede arrancar desde cero o seguir un proyecto que ya estaba en desarrollo (anuncio del 26 nov en el grupo).
- Para recibir el premio, nadie del equipo puede tener un Instawards activo ni otro proyecto en curso financiado por el Stellar Community Fund o Instawards.

## Premios extra por tracks (anuncio del 3 dic en el grupo de WhatsApp)

Además del referido a Instawards, hay **3 tracks con premios de $150 a $200 cada uno**. Un mismo proyecto puede competir por varios a la vez.

| Track | Qué es | Docs | Cómo encaja en CoffeeOnChain |
|---|---|---|---|
| **Cavos** | Wallets embebidas en la app, sin seed phrases ni extensiones | https://docs.cavos.xyz | Muy bien: resuelve el riesgo número 1 de la idea ("la gente no tiene wallet de Stellar"). El que propina paga sin instalar Freighter |
| **Trustless Work** | Escrows en Stellar: pagos que se liberan por hitos o aprobaciones | https://docs.trustlesswork.com | Posible: metas ("50 cafecitos para la cámara") que se liberan al creador cuando se cumple la meta |
| **ACTA** | Credenciales verificables e identidad descentralizada | https://docs.acta.build | Posible: credencial de "supporter" o "Top fan" para las recompensas por cafecitos acumulados |

Los 3 funcionan en Stellar testnet (verificado en sus docs el 2026-12-05):

| Track | Paquete | Notas |
|---|---|---|
| Cavos | `@cavos/kit` (React: `@cavos/kit/react`, `CavosProvider`) | Soporta Stellar, Solana y Starknet; usar `network: "testnet"` (resuelve a stellar-testnet). Cuentas clásicas `G...` |
| Trustless Work | `@trustless-work/escrow` (`TrustlessWorkConfig` con API key) | Testnet: `https://dev.api.trustlesswork.com`. Devuelve XDR sin firmar que firma la wallet del usuario. USDC de testnet: trustline + faucet de Circle |
| ACTA | `@acta-team/credentials` (`ActaConfig`) | Contratos en Soroban; la URL de testnet trae los IDs de contrato ya configurados. También devuelve XDR sin firmar |

Ojo: Trustless Work y ACTA devuelven transacciones para firmar. `@cavos/kit` 0.7.0 (la versión fijada en [0008](decisiones/0008-cavos-kit-para-propinas.md)) tiene `signXdr(unsignedXdr)`, que firma con la clave de control de la cuenta Cavos (revisado en `node_modules/@cavos/kit/dist` el 2026-12-08), pero no se probó contra el XDR de Trustless Work: las metas se siguen firmando con Freighter. La credencial de ACTA no necesita firma del supporter: la emite la plataforma desde el backend ([0012](decisiones/0012-credencial-supporter-acta.md)); el supporter solo firma un mensaje para ver el contenido exclusivo (`signMessage` de Freighter o de Cavos).

Recursos que pasaron los equipos de cada track:

- **Cavos:** docs para IA https://docs.cavos.xyz/llms-full.txt · backoffice https://cavos.xyz · demo https://demo.cavos.xyz
- **ACTA:** API (OpenAPI) https://sandbox-api.acta.build/docs/specs/openapi-public.json · contratos https://github.com/ACTA-Team/contracts-acta · skill para agentes en https://github.com/ACTA-Team/skills (referencia de la API y códigos de error).
- **Trustless Work:** API key en https://dapp.trustlesswork.com (Settings > API Keys) · Escrow Lab https://demo.trustlesswork.com · SDK de React https://docs.trustlesswork.com/trustless-work/escrow-react-sdk/getting-started · componentes https://blocks.trustlesswork.com · skill para agentes: `npx skills add trustless-work/trustlesswork-skill` · MCP https://docs.trustlesswork.com/trustless-work/ai/mcp. Todo en testnet.

## Qué se entrega

1. **Pitch:** problema, solución y por qué este equipo es el indicado.
2. **Demo:** el producto funcionando.
3. **Borrador del scope of work (SOW)** (obligatorio): el documento para aplicar a Instawards. Plantilla (hacer una copia): https://docs.google.com/document/d/1khVPKuIEKXWP5UiH_zcu1XJrvcbSDw4TxEeyfi3QWqw. Recomiendan revisarlo con Stellar Raven.

## Ayuda durante el hackathon

- **Office hours** por Discord (https://discord.gg/y4QgbmARx, canal General): miércoles, jueves, viernes y domingo de 4 a 6 p. m., más enfocadas en lo técnico.
- Canal "Hackathon" en la comunidad de WhatsApp.
- Wallet recomendada: Varial (https://varialwallet.com) o Lobstr.
- USDC de testnet: https://faucet.circle.com

La web no dice nada sobre el repositorio (nombre, visibilidad, archivos). Lo dejamos público para que el jurado pueda verlo.

## Links

- Hackathon: https://hackathon.oppialabs.com/
- Instawards: https://stellar.gitbook.io/scf-handbook/scf-awards/instawards
- Docs de Stellar: https://developers.stellar.org
- Smart contracts (Soroban): https://developers.stellar.org/docs/build/smart-contracts/overview

## Checklist de entrega

Vive en [plan-entrega-2026-12.md](plan-entrega-2026-12.md), con responsable y estado por cada punto.
