# 0014: Cavos también crea la página del creador y edita su perfil y recompensas

- **Fecha:** 2026-12-08
- **Estado:** Propuesta (implementada; falta la prueba manual en testnet con una cuenta Cavos real)
- **Afecta:** `backend/` (`src/stellar.rs`, `src/modules/creators/`, `src/modules/rewards/model.rs`), `frontend/` (`src/lib/contract.ts`, `src/features/create/`, `src/services/profile.ts`, `src/services/supporter.ts`, `src/wallet/types.ts`, los editores de perfil y recompensas)
- **Reemplaza en un punto:** [0008](0008-cavos-kit-para-propinas.md) (alcance "solo propinar") y [0010](0010-perfil-off-chain.md) (solo SEP-53, "Editar con Cavos" fuera)

## Contexto

[0008](0008-cavos-kit-para-propinas.md) dejó a Cavos solo para propinar y mandó crear la página con Freighter "hasta que se pruebe ese camino". [0010](0010-perfil-off-chain.md) dijo que la wallet embebida no firmaba mensajes y dejó fuera editar con Cavos. Las dos cosas ya no son ciertas:

- `signMessage` de `@cavos/kit` 0.7.0 existe y el frontend lo usa (`messageSigner` con scheme `cavos`, `frontend/src/wallet/cavos.ts`). El backend ya verifica ese esquema para ver el contenido exclusivo ([0012](0012-credencial-supporter-acta.md), `verify_cavos_message`).
- `register(owner, handle, price)` solo hace `owner.require_auth()` y no mueve USDC, igual que `tip` desde el punto de vista de la autorización. `sendTip` ya lo manda por el relayer de Cavos (`wallet.sponsored.invokeContract`), así que `register` puede ir por el mismo camino.

Quedaba un creador que entra con email o Google y no puede crear su página ni editarla sin instalar una extensión.

## Decisión

- **Crear página con Cavos.** `registerCreator` (`frontend/src/lib/contract.ts`) usa la misma rama que `sendTip`: si la wallet es patrocinada, el relayer envía `register` y la persona no firma ni paga comisión; si no, firma la wallet de navegador como antes. El contrato no cambia. La página `/crear` ya no bloquea a Cavos: quien no tiene wallet ve primero las opciones de Cavos (email, Google) y la wallet de navegador como alternativa.
- **Se sigue pidiendo la cuenta con trustline de USDC.** Aunque `register` no use USDC, el creador recibe sus propinas como USDC en esa cuenta y una transferencia a una cuenta sin trustline falla. Para Cavos el paso es automático (el relayer crea la cuenta y la trustline); para una wallet de navegador es el de siempre.
- **Editar perfil y recompensas con cualquier firmante de mensajes.** `PUT /api/creators/{handle}/profile` y `PUT /api/creators/{handle}/rewards` aceptan un campo `scheme` (`sep53` o `cavos`). Si falta, vale `sep53`, así los clientes anteriores siguen funcionando. El backend verifica con `verify_message(scheme, ...)` en `backend/src/stellar.rs`, la misma función que usa la lectura del contenido exclusivo; el tipo `MessageScheme` vive ahí y `rewards::model` lo reexporta. Los mensajes firmados no cambian.
- **El frontend usa el `messageSigner` de la wallet** y manda su `scheme` junto con la firma (`updateProfile`, `updateRewards`, `readOwnExclusive`). Se quita `sep53Signer`: ya nada exige SEP-53 en particular.
- **Errores de firma de Cavos con mensaje propio.** Una cuenta cuya clave de control rotó (`CavosKeyRotatedError`) o un navegador sin la llave (`CAVOS_DEVICE_ERROR`) muestran `cavosKeyRotated` o `cavosDevice` en el editor de perfil y de recompensas, en vez de un error genérico.

## Qué cuesta

- **Probado solo con pruebas automáticas.** Los tests cubren la rama patrocinada de `registerCreator`, el flujo de pasos de `/crear`, el envío del `scheme` y la verificación del backend con firmas Cavos válidas, inválidas, de otro handle, de otra wallet, con el scheme cruzado y repetidas. Nada se corrió contra el relayer ni el login reales de Cavos.
- **Una cuenta Cavos con la clave rotada no puede editar su página** (su dirección ya no coincide con la clave que firma) y no hay forma de transferir la página a otra dirección. La interfaz lo dice; no se arregla acá.
- **Los errores del contrato que pasan por el relayer** (por ejemplo `HandleTaken`) pueden llegar con otro texto que el de una simulación normal. `claimHandle` revisa antes con la API que el handle esté libre y que la wallet no tenga página, pero una carrera entre dos registros caería en el mensaje genérico de Cavos.
- **Mismo riesgo de repetición que [0010](0010-perfil-off-chain.md).** El mensaje no incluye la red ni el esquema; en este backend una firma Cavos capturada no se puede repetir, porque el guardado exige un `ts` estrictamente mayor que el último guardado (lo prueba un test de repetición). Solo sería repetible en otro backend con el mismo handle y la misma wallet, dentro de la ventana de 5 minutos, y guardaría el mismo contenido del mismo dueño. Una firma SEP-53 y una Cavos del mismo texto son bytes distintos, así que no valen una por la otra.
- **El prefijo de Cavos se copia de `@cavos/kit` 0.7.0** (`cavos_message_bytes`). Si el SDK lo cambia, las firmas fallan con `invalid_signature` (ya anotado en `docs/arquitectura.md`).

## Qué no hacemos

- **Metas con Cavos.** Siguen con wallet de navegador: firmar el XDR de Trustless Work con Cavos sigue sin confirmarse ([0011](0011-metas-trustless-work.md)).
- **Cambiar el contrato o `set_price`.** No hace falta, y `set_price` no se usa en el frontend.
- **Transferir una página a otra wallet** o recuperar una cuenta Cavos con la clave rotada.
- **Editar los registros 0008 y 0010.** Quedan como se escribieron; este registro los reemplaza en los puntos de arriba y el índice lo anota.
