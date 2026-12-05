# Cómo trabajamos

## Ramas

- `main` siempre tiene que funcionar. No se sube directo a `main`.
- Una rama por tarea: `feat/contrato-propinar`, `fix/muro-vacio`, `docs/pitch`.
- Se integra con Pull Request; otra persona del equipo lo revisa si hay tiempo.

## Commits

- Mensajes cortos en español que digan qué cambió: `contrato: agrega evento de propina`.
- Commits chicos y frecuentes.

## Antes de abrir un PR

- Que compile y corra en tu máquina.
- Sin claves, seeds ni `.env` en el commit.
- Si tomaste una decisión técnica, escribila como registro nuevo en `docs/decisiones/` (ver su README).

## Usando IA

Cualquier agente de IA tiene que leer [AGENTS.md](AGENTS.md) primero. Ahí están las reglas del proyecto y del hackathon.
