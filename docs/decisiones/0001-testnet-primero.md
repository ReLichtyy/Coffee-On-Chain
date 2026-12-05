# 0001: Testnet primero

- **Fecha:** 2026-12-05
- **Estado:** Aceptada
- **Afecta:** `contracts/`, `frontend/`, `scripts/`

## Contexto

Tenemos hasta el 8 de diciembre para entregar una demo que funcione. Los tres tracks del hackathon (Cavos, ACTA, Trustless Work) funcionan en Stellar testnet, y el USDC de testnet se consigue gratis en el faucet de Circle. En mainnet cada prueba cuesta dinero real y un error en el contrato pierde fondos de verdad.

## Decisión

Todo se construye, despliega y demuestra en **testnet**. Pasar a mainnet es una decisión aparte del equipo, con su propio registro.

## Qué cuesta

- La demo usa USDC sin valor: hay que explicarlo en el pitch ("mismo flujo que en mainnet, con USDC de prueba").
- Al pasar a mainnet cambian el ID del contrato, el emisor del USDC y las URLs de los servicios. Por eso van por configuración desde el día uno (ver [arquitectura](../arquitectura.md), costuras).

## Qué no hacemos

- Ningún despliegue a mainnet durante el hackathon sin decisión explícita del equipo.
- Ninguna dirección de red o de activo escrita a mano en el código.
