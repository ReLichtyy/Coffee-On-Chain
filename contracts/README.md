# contracts

Contrato Soroban (Rust) de CoffeeOnChain: `contracts/coffee`.

| Función | Qué hace |
|---|---|
| `__constructor(token)` | Fija el token de pago (USDC). Va por parámetro porque USDC de testnet y mainnet son distintos |
| `register(owner, handle, price)` | Crea el perfil: usuario único (3 a 24 caracteres, `a-z0-9_`) y precio del cafecito |
| `set_price(owner, price)` | Cambia el precio. Solo el dueño |
| `tip(from, creator, amount, message)` | Transfiere el USDC de `from` directo a `creator` y emite el evento `tip` para el muro |
| `creator`, `resolve`, `support`, `token`, `creators` | Lecturas |

`require_auth` en todo lo que mueve dinero o cambia un perfil, y el contrato nunca guarda saldo ([0002](../docs/decisiones/0002-el-contrato-no-custodia-fondos.md)). `support(creator, supporter)` cuenta los cafecitos de cada supporter: es el número que va a usar la credencial de ACTA.

## Comandos

```bash
cargo test                 # 8 pruebas
stellar contract build     # genera target/wasm32v1-none/release/coffee.wasm
```

Desplegar en testnet (cambia el ID: después actualizar `frontend/src/config.ts`, regenerar los bindings y la tabla de [arquitectura](../docs/arquitectura.md#dónde-está-desplegado)):

```bash
stellar contract deploy --wasm target/wasm32v1-none/release/coffee.wasm \
  --source <tu-identidad> --network testnet --alias coffee \
  -- --token CBIELTK6YBZJU5UP2WWQEUCYKLPU6AUNZ2BQ4WWFEIE3USCIHMXQDAMA

stellar contract bindings typescript --network testnet \
  --contract-id <ID> --output-dir packages/coffee --overwrite
cd packages/coffee && npm install && npm run build
```
