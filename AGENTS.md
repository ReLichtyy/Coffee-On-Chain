# Guía para agentes de IA (Claude, Codex, Copilot, etc.)

Leé este archivo entero antes de tocar el repo. Es la fuente de verdad para cualquier IA que trabaje en CoffeeOnChain.

## Qué es el proyecto

CoffeeOnChain: propinas ("invitale un cafecito") a creadores, pagadas en USDC sobre Stellar, con un muro público y verificable on-chain. Estilo Buy Me a Coffee, pero el dinero va directo de quien paga a la wallet del creador; nunca pasa por nosotros.

- Idea completa, features, privacidad, negocio y roadmap: [docs/idea.md](docs/idea.md)
- Reglas y fechas del hackathon: [docs/hackathon.md](docs/hackathon.md)
- Alcance del MVP para la entrega: [docs/alcance-mvp.md](docs/alcance-mvp.md)
- Cómo encajan las piezas (contrato, frontend, tracks): [docs/arquitectura.md](docs/arquitectura.md)
- Decisiones tomadas, una por archivo: [docs/decisiones/](docs/decisiones/README.md)
- Orden de construcción y checklist de entrega: [docs/plan-entrega-2026-12.md](docs/plan-entrega-2026-12.md)

## Contexto clave

- Lo construye un equipo para el **Pura Vida Hackathon** (Oppia Labs + BAF + Stellar). Entrega: **martes 8 de diciembre de 2026, 11:59 p. m.**
- Requisito del hackathon: el producto tiene que estar **construido en Stellar** y resolver un problema real.
- Integramos los 3 tracks con premio extra: **Cavos** (cómo se paga), **ACTA** (credencial de supporter que desbloquea recompensas) y **Trustless Work** (metas en escrow). Qué hace cada uno y en qué orden se construye: `docs/alcance-mvp.md`. Antes de usar sus SDK, leé su documentación actual (links en `docs/hackathon.md`); no los uses de memoria.
- Hay poco tiempo: priorizá que la demo funcione de punta a punta en **testnet** antes que agregar features. Lo que no está en `docs/alcance-mvp.md` no se hace sin que el equipo lo pida.

## Estructura del repo

```
contracts/   Contrato Soroban (Rust): registrar creador, propinar, eventos del muro
frontend/    App web: página del creador, muro, metas, conexión de wallet
backend/     Backend Rust (axum + SQLite): indexa eventos del contrato, API de lectura, datos off-chain
widget/      widget.js incrustable de una línea (fase 2, después del MVP)
packages/    Código generado: bindings TS del contrato (stellar contract bindings typescript)
scripts/     Scripts de deploy, inicialización y utilidades de testnet
docs/        Idea, hackathon, alcance, arquitectura, decisiones y plan de entrega
```

Cada carpeta tiene su propio `README.md` con lo que va adentro. Si creás algo nuevo, va en la carpeta que corresponde; no inventes carpetas de primer nivel sin avisar.

## Reglas de trabajo en equipo

- Trabajamos varias personas a la vez. **No reescribas ni borres trabajo de otro** sin que te lo pidan. Cambios chicos y enfocados en lo que se pidió.
- Nunca hagas `git push --force` a `main` ni reescribas historial compartido.
- Ramas: `feat/...`, `fix/...`, `docs/...`. Se integra a `main` con Pull Request. Ver [CONTRIBUTING.md](CONTRIBUTING.md).
- No hagas commit ni push si la persona no lo pidió.
- Los commits **no** mencionan a la IA (sin `Co-Authored-By` de IA ni "Generated with ...").
- Si tomás una decisión técnica importante (librería, estructura de datos del contrato, red, etc.), escribila como registro nuevo en `docs/decisiones/` (formato en su README). Si contradice una existente, no la edites: agregá una nueva que la reemplace. Si cambia cómo encajan las piezas, actualizá `docs/arquitectura.md`.

## Reglas técnicas

- **Red:** testnet primero. Mainnet solo cuando el equipo lo decida.
- **Seguridad del contrato:** `require_auth` en toda función que mueva dinero o cambie un perfil. Nadie puede propinar en nombre de otro ni editar un perfil ajeno.
- **El contrato no custodia fondos:** la propina viaja al creador en la misma transacción. Única excepción: los aportes a metas, que van al escrow de Trustless Work (no a nuestro contrato).
- **Privacidad:** on-chain solo monto, wallets, fecha y mensaje público. Nombre, email, mensajes privados y contenido exclusivo van off-chain. Ver sección 6 de `docs/idea.md`.
- **Secretos:** nunca subas claves privadas, seeds ni `.env`. Usá `.env.example` con valores vacíos.
- Stellar y Soroban cambian seguido: verificá APIs y versiones contra la documentación oficial (https://developers.stellar.org) antes de usar algo de memoria.

## Idioma del código

- Código, rutas, funciones, variables y comentarios: en **inglés**.
- Textos de la interfaz: nunca escritos a mano en los componentes; van en `frontend/src/i18n` (`en.ts` y `es.ts`).
- Documentación del equipo (`docs/`, README): en español.

## Estilo de textos (UI, docs, README, pitch)

- Español neutro latinoamericano (voseo de Costa Rica está bien en el copy).
- No uses la raya larga (—) ni la media (–) como puntuación; usá coma, dos puntos o paréntesis.
- UI: sin etiquetas chicas en mayúsculas arriba de los títulos ("eyebrows"), sin bordes de color en un solo lado como decoración y sin efectos hover que muevan o agranden elementos (solo color, fondo, borde u opacidad).
