# 0003: Qué es público y qué no

- **Fecha:** 2026-12-05
- **Estado:** Aceptada
- **Afecta:** `contracts/`, `frontend/`, copy

## Contexto

Stellar es una blockchain pública: lo que entra en cadena es visible y permanente. El muro verificable es el diferencial del producto, pero quien propina no tiene por qué exponer su identidad civil. Detalle completo en la sección 6 de [idea.md](../idea.md).

## Decisión

| Dato | Dónde | Por qué |
|---|---|---|
| Monto, wallet de quien paga y del creador, fecha | On-chain (evento) | Es lo que hace verificable al muro |
| Mensaje público | On-chain (evento) | Que el muro sea verificable de verdad |
| Mensaje privado | Off-chain | Nadie más debe poder leerlo |
| Nombre, foto, bio, email, redes | Off-chain | Nunca se necesita en cadena |
| Contenido exclusivo | Off-chain, detrás de la credencial de ACTA | Se desbloquea, no se publica |

Promesa del producto: **"Propinas verificables, personas privadas."**

## Qué cuesta

- Si alguien sabe que una wallet es tuya, ve todo su historial de propinas. Hay que decirlo en la UI antes de pagar, no esconderlo.
- Un mensaje público no se borra nunca. El campo tiene que avisarlo.
- Necesitamos un almacenamiento off-chain (todavía sin decidir).

## Qué no hacemos

- Guardar en cadena nombre, email ni ningún dato que identifique a una persona.
- Prometer anonimato. Lo que ofrecemos es que la identidad civil no va en cadena; la wallet sí.
