# contracts

Contrato Soroban (Rust) de CoffeeOnChain.

Funciones del MVP: registrar creador, propinar en USDC (directo a la wallet del creador) y emitir un evento por propina para el muro. Ver [docs/alcance-mvp.md](../docs/alcance-mvp.md).

Reglas: `require_auth` en todo lo que mueva dinero o cambie un perfil; el contrato no custodia fondos.
