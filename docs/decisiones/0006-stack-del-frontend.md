# 0006: Stack del frontend y del contrato

- **Fecha:** 2026-12-05
- **Estado:** Aceptada
- **Afecta:** `frontend/`, `contracts/`, `packages/`

## Contexto

El stack del frontend estaba pendiente y bloqueaba todo `frontend/`. Los SDK de los tres tracks (Cavos, ACTA, Trustless Work) tienen bindings de React, y el equipo ya armó una app Soroban + React en el bootcamp (Pura Vida Arcade) con este mismo esquema.

## Decisión

- **Contrato:** Rust con `soroban-sdk` 28, en un workspace de Cargo en la raíz (`Cargo.toml`, `contracts/coffee`).
- **Cliente del contrato:** bindings de TypeScript generados con `stellar contract bindings typescript` en `packages/coffee`. Se regeneran en cada cambio de la interfaz del contrato.
- **Frontend:** Vite + React 19 + TypeScript, sin framework de rutas (tres rutas: `/`, `/crear`, `/:usuario`).
- **Wallets:** Stellar Wallets Kit (Freighter, xBull, Albedo, Lobstr). Cavos se suma como otro camino de firma.
- **Hosting:** Vercel (estático, con rewrite a `index.html`, ver `frontend/vercel.json`).

## Qué cuesta

- `packages/` es una carpeta nueva de primer nivel, solo para código generado.
- El muro lee eventos del RPC público, que guarda unos 7 días: sirve para la demo, no para un historial completo (ver costuras en [arquitectura](../arquitectura.md)).

## Qué no hacemos

- Next.js o SSR: no hace falta para una app que habla directo con la red.
- Backend propio para leer el contrato: el navegador lee el RPC directamente.
- Datos de perfil (nombre, foto, bio) en el contrato: siguen pendientes de un almacenamiento off-chain ([0003](0003-que-es-publico-y-que-no.md)).
