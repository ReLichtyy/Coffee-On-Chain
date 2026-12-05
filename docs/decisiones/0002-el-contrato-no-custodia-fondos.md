# 0002: El contrato no custodia fondos

- **Fecha:** 2026-12-05
- **Estado:** Aceptada
- **Afecta:** `contracts/`, pitch

## Contexto

Buy Me a Coffee y Ko-fi cobran y después le pagan al creador: el dinero pasa por su caja. Para CoffeeOnChain la promesa central es la contraria, "el dinero va directo a tu wallet". Además, un contrato que guarda saldo es un blanco: cualquier bug se vuelve una pérdida de fondos ajenos.

## Decisión

La propina viaja **de quien paga a la wallet del creador en la misma transacción**. Nuestro contrato registra al creador, mueve el USDC y emite el evento para el muro, pero nunca termina una transacción con saldo propio.

Única excepción: los aportes a metas, que van al escrow de Trustless Work, no a nuestro contrato ([0005](0005-metas-en-escrow-propinas-directas.md)).

## Qué cuesta

- No podemos cobrar comisión reteniendo saldo. Si algún día se cobra el 1% de `idea.md`, tiene que salir en la misma transacción, partido entre creador y nosotros, y va en un registro nuevo.
- No hay reembolsos desde nuestro lado: una propina enviada es del creador.

## Qué no hacemos

- Saldos internos, retiros, "balance del creador" dentro del contrato.
- Ninguna función de administrador que pueda mover dinero de otros.

## Qué podemos decir en el pitch

"El dinero nunca pasa por nosotros": verdadero para las propinas. Para las metas, lo honesto es "queda en un escrow verificable hasta que se cumple el hito".
