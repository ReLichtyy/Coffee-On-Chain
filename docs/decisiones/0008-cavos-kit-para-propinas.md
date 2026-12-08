# 0008: Cavos con `@cavos/kit` 0.7.0, solo para propinar

- **Fecha:** 2026-12-07
- **Estado:** Aceptada
- **Afecta:** `frontend/`

## Contexto

[0004](0004-integrar-los-tres-tracks.md) pone a Cavos como el camino principal para pagar: quien no tiene wallet de Stellar entra con su email y Cavos le crea una wallet embebida (cuenta clásica `G...`), con el relayer de Cavos pagando comisiones y reservas. Faltaba elegir cómo integrarlo en el frontend y hasta dónde llegar antes de la entrega.

## Decisión

- **Librería:** `@cavos/kit` **0.7.0, fijada exacta** en `frontend/package.json` (sin `^`). Cambia seguido y cada versión se prueba antes de subirla.
- **Alcance:** solo propinar va por Cavos (cuenta, trustline de USDC y llamada a `tip`, todo pagado por el relayer). Registrar una página de creador sigue con Freighter u otra wallet de navegador.
- **Login:** email con código de 9 caracteres y Google. Sin passkey.
- **Carga perezosa:** el SDK se carga aparte (`frontend/src/wallet/CavosBridge.tsx`) y solo si está `VITE_CAVOS_APP_ID`. Sin esa variable, o si el SDK falla al cargar, la app ofrece solo wallets de navegador.
- **Salt fijo:** `CAVOS_APP_SALT = 'coffeeonchain'` en `frontend/src/config.ts`. No se cambia nunca: Cavos deriva de él la dirección de cada usuario, y cambiarlo deja a todos en una wallet nueva y vacía.
- **Callback de Google:** el SDK manda como `redirect_uri` el origen más la ruta de la página donde empieza el login, y Cavos exige coincidencia exacta. Por eso todo login con Google sale de `/auth/callback` y, al volver, la app regresa a la página de origen (reemplazando la entrada del historial). URL a registrar en el dashboard de Cavos, sin barra final: `http://localhost:5173/auth/callback` y `https://<dominio de producción>/auth/callback`.
- **Parche de build:** `frontend/vite.config.ts` tiene un plugin (`crypto-browser-noble-curves-v2`). `@cavos/kit` 0.7.0 trae `@freedomofpress/crypto-browser` 0.1.8, que importa la API de `@noble/curves` 2 pero declara `^1.6.0`; npm le da la 1.8.1 y el build falla. El plugin resuelve sus imports de `@noble/curves` desde `@freedomofpress/sigstore-browser`, que tiene su propia copia 2.x. Se quita cuando `@cavos/kit` dependa de una versión de `crypto-browser` que declare `^2.4.0` (sus versiones nuevas ya lo hacen).

## Qué cuesta

- El chunk de Cavos pesa unos 788 kB (233 kB gzip), aparte del bundle principal. Solo se descarga con `VITE_CAVOS_APP_ID`.
- `npm audit` marca vulnerabilidades moderadas que entran por `@solana/web3.js` (vía `jayson`), que `@cavos/kit` trae aunque usemos solo Stellar.
- El paquete tiene un solo mantenedor en npm. Si se abandona, el camino de Freighter sigue funcionando.
- Hay que configurar el dashboard de Cavos (callback, orígenes, social recovery) en cada entorno; está en `frontend/README.md` y `frontend/.env.example`.

## Qué no hacemos

- Passkeys: el login es email o Google.
- Registrar páginas de creador con Cavos: queda con Freighter hasta que se pruebe ese camino.
- Usar `config.redirectUri` del SDK: en web no se aplica al login con Google.
- Subir `@cavos/kit` sin probar login, propina y build.
