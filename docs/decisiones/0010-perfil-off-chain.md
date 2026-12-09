# 0010: Perfil del creador off-chain, editado con una firma de la wallet

- **Fecha:** 2026-12-07
- **Estado:** Aceptada
- **Afecta:** `backend/` (`migrations/0003_profiles.sql`, `src/modules/creators/`, `src/stellar.rs`), `frontend/` (`src/services/profile.ts`, `src/components/ProfileEditor.tsx`, `src/wallet/`)

## Contexto

[0003](0003-que-es-publico-y-que-no.md) dice que nombre, foto y bio van off-chain, y el alcance del MVP dejaba pendiente dónde guardarlos. El backend de [0007](0007-backend-monolito-rust.md) ya tiene SQLite y la tabla de creadores (handle y wallet dueña, indexados del evento `register`). Faltaba cómo probar, sin cuentas ni contraseñas, que quien edita un perfil es el dueño del handle.

## Decisión

- **Dónde:** tabla `profiles` en el SQLite del backend (`handle` referencia a `creators`, `display_name`, `bio`, `avatar_url`, `updated_at`). Nada de esto va on-chain.
- **Qué:** nombre visible (hasta 50 caracteres, una línea), bio (hasta 280, admite saltos de línea) y foto por URL (solo `https://`, hasta 500). Se recortan espacios; un campo vacío se guarda como `null`. La foto es un link: no subimos ni guardamos imágenes.
- **Contra la suplantación:** el nombre es texto libre y la página lo muestra como título, así que no puede empezar con `@` (tampoco `＠` ni `﹫`), para no pasar por el handle de otro creador. Nombre y bio rechazan los caracteres invisibles de formato (categoría Unicode Cf: espacios de ancho cero, unión de ancho cero, marcas y overrides de dirección como U+202E, BOM, etiquetas). La página muestra siempre el `@handle` dentro del título, grande y con el color del texto, debajo del nombre; el nombre va en `<bdi>` para que un nombre de derecha a izquierda no lo reordene. El frontend revisa las mismas reglas antes de pedir la firma.
- **Lectura:** `GET /api/creators/{handle}` (y `/api/owners/{owner}`) suman `displayName`, `bio` y `avatarUrl`, en `null` si no hay perfil. Los campos de antes no cambian.
- **Escritura:** `PUT /api/creators/{handle}/profile` con `{ displayName, bio, avatarUrl, timestamp, signature }`. El backend:
  1. no lee cuerpos de más de 8 KB (413 `payload_too_large`; el perfil válido más grande, con cada carácter escapado como `\uXXXX`, ocupa menos de 5 KB);
  2. valida los campos (400 `invalid_profile`) y que el creador exista (404);
  3. exige que `timestamp` (segundos Unix) sea de hace 5 minutos o menos y no más de 60 segundos en el futuro según su reloj (401 `stale_signature`). Hacia adelante solo se tolera el desfase de reloj: una firma fechada más adelante seguiría vigente, y repetible en otro backend, por más tiempo;
  4. arma el mensaje desde los campos recibidos (nunca acepta el mensaje del cliente) y verifica la firma con la clave pública de la wallet dueña del handle (401 `invalid_signature`);
  5. guarda solo si `timestamp` es mayor que el `updated_at` guardado, en una sola sentencia (401 `stale_signature`). Así una petición capturada no se puede repetir.
- **Firma:** [SEP-53](https://github.com/stellar/stellar-protocol/blob/master/ecosystem/sep-0053.md), lo que hace `signMessage` de Freighter: ed25519 sobre `SHA256("Stellar Signed Message:\n" + mensaje en UTF-8)`. Freighter la devuelve en base64; el backend acepta base64 o hex (SEP-43 la describe en hex). Se verifica con `ring` y la clave sale de la dirección `G...` con `stellar-xdr`, los dos ya estaban en el árbol de dependencias.
- **Mensaje firmado**, líneas unidas con `\n`, sin salto final, con los campos ya recortados:

  ```
  CoffeeOnChain profile update
  handle:<handle>
  name:<nombre o vacío>
  avatar:<url o vacío>
  ts:<segundos Unix>
  bio:<bio o vacío, puede tener saltos de línea>
  ```

  La bio va última porque es el único campo con saltos de línea: así cada mensaje corresponde a un solo perfil. El formato vive en dos lugares que tienen que coincidir: `signed_message` en `backend/src/modules/creators/profile.rs` y `profileMessage` en `frontend/src/services/profile.ts`.
- **Wallets:** la interfaz `Wallet` del frontend suma `signMessage` como capacidad opcional (igual que `sponsored`). La tiene el adaptador de Stellar Wallets Kit (Freighter); Cavos no, y la página pide conectar Freighter para editar. El kit usa el código -3 tanto para "esta wallet no tiene el método" como para "no hay wallet elegida" o "la wallet no devolvió firma", así que el adaptador decide "no soportada" por el módulo elegido (Albedo) o por el texto del kit, y el resto queda como error genérico con el texto real en la consola. El botón "Editar perfil" solo aparece si la wallet conectada es la dueña de la página.

## Qué cuesta

- El servidor guarda el perfil: si se pierde la base, se pierden los perfiles (no se pueden reindexar desde la cadena como las propinas).
- La foto se carga desde la URL que puso el creador: ese servidor ve la IP de quien visita la página. Se pide con `referrerPolicy="no-referrer"` y, si falla, se muestra la inicial.
- Firmar depende del reloj del dispositivo: con la hora atrasada más de 5 minutos o adelantada más de 60 segundos, el guardado falla con `stale_signature` y la UI pide revisar la fecha y la hora.
- Rechazar toda la categoría Cf deja afuera algunos emoji compuestos que usan la unión de ancho cero (U+200D, por ejemplo familias o profesiones con tono) y las banderas de subdivisiones (etiquetas U+E0020 a U+E007F). Los emoji simples sí se aceptan.
- Albedo no implementa `signMessage` y Lobstr ignora qué cuenta firma; la UI lo explica, pero el camino probado es Freighter.
- El mensaje no incluye la red ni el contrato: una firma podría repetirse en otro backend con el mismo handle y la misma wallet dentro de los 5 minutos. Es el mismo dueño y el mismo contenido, así que lo aceptamos para la demo.

## Qué no hacemos

- **Perfil on-chain** (en el contrato o en eventos): datos personales permanentes y públicos, contra [0003](0003-que-es-publico-y-que-no.md).
- **Cuentas con email y contraseña o sesiones:** la wallet ya identifica al dueño; una firma por guardado alcanza.
- **Subir imágenes:** pide almacenamiento, moderación y límites de tamaño. Por ahora, URL.
- **Editar con Cavos:** su wallet embebida no firma mensajes, y quien registra una página lo hace con Freighter ([0008](0008-cavos-kit-para-propinas.md)).
