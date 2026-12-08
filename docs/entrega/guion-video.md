# Guion del video de la demo: CoffeeOnChain

Video de la demo para la entrega del Pura Vida Hackathon. El hackathon no fija la duración ([hackathon.md](../hackathon.md)); este guion apunta a **5 minutos o menos** (TODO: confirmar si hay un límite). Todo pasa en **Stellar testnet**, en el dominio de producción https://coffee-on-chain.vercel.app (las previews de Vercel no pasan CORS ni el login de Cavos, ver [0009](../decisiones/0009-hosting-fly-vercel.md)).

Cada escena dice qué cuenta o wallet está activa. Lo marcado como **TODO** lo resuelve el equipo antes de grabar.

## Cuentas que se usan

| Cuenta | Qué es | Wallet | Para qué escenas |
|---|---|---|---|
| **A: Supporter** | Una persona sin wallet de Stellar | Cavos: entra con email (código) o Google en el navegador de grabación | 3, 4, 5, 7 |
| **B: Creador** | Dueño de `/cafecito_demo` (`GDED…E5RU`) | Freighter con esa cuenta. TODO: confirmar quién tiene su clave; si nadie, registrar un creador nuevo en `/create` y usar ese usuario en todo el guion | 6, preparación de 7 |
| **C: Aportante** | Alguien que ya tiene wallet | Freighter, otra cuenta distinta de B | 6 |
| **Sin wallet** | Visitante | Ninguna (ventana privada o sesión cerrada) | 1, 2, 5 |

Las metas se firman con Freighter: Cavos no firma el XDR de Trustless Work ([0011](../decisiones/0011-metas-trustless-work.md)). Por eso el aportante es C y no A.

## Preparación (no se graba)

1. **Backend en producción con todo encendido.** TODO: el 2026-12-08 la API de producción no tiene la credencial (`GET /api/creators/cafecito_demo/supporter` responde 404): desplegar el backend con el módulo `rewards` y configurar los secretos de ACTA. Confirmar también que las metas no respondan 503 `goals_unavailable` (secretos de Trustless Work configurados con `fly secrets`).
2. **Frontend publicado** con la versión que se va a mostrar y `VITE_CAVOS_APP_ID` configurado en Vercel (si no, no aparece "Entrar con email" ni "Entrar con Google"). TODO: confirmar.
3. **Cuenta A (Cavos):** entrar una vez con el email o Google que se va a usar, copiar la dirección de la wallet y pedir USDC de prueba en https://faucet.circle.com (red Stellar). Hacen falta al menos 9 USDC: el creador de demo cobra 3 USDC por cafecito.
4. **Dos propinas previas de A** a `/cafecito_demo`, de 1 cafecito cada una (cuentan propinas de al menos un cafecito, mínimo 1 USDC). Así la propina de la escena 4 es la tercera y A llega al umbral de 3 justo antes de la escena 7.
5. **Cuenta C (Freighter):** cuenta activa en testnet (Friendbot), trustline de USDC y unos 10 USDC del faucet de Circle.
6. **Cuenta B (Freighter):** con XLM para firmar. Sin meta viva (si hay una `active` o `completed`, esperar a que termine).
7. **Contenido exclusivo:** con B conectado en `/cafecito_demo`, abrir "Recompensas para supporters", dejar el umbral en 3, escribir un texto y un link `https://` de ejemplo y "Firmar y guardar" (firma un mensaje, no cuesta nada).
8. Navegador limpio, zoom al 110 % o más para que se lea, idioma ES (selector de la barra). Tener abierta una pestaña de https://stellar.expert/explorer/testnet.

## Escena 1: Landing (0:00 a 0:25)

**Cuenta:** sin wallet.

1. Abrir https://coffee-on-chain.vercel.app.
2. Mostrar el hero y bajar despacio por "Lo que cambia frente a una plataforma con tarjeta" y "Tres piezas del ecosistema Stellar" (Cavos, Trustless Work, ACTA).
3. Pasar por "Propinas verificables, personas privadas".

**Voz:** "CoffeeOnChain: invitale un cafecito a cualquier creador, pagado en USDC sobre Stellar. El dinero va directo a su wallet y cada propina queda como un recibo público."

## Escena 2: Página del creador (0:25 a 0:50)

**Cuenta:** sin wallet.

1. Ir a `/cafecito_demo`.
2. Señalar las estadísticas (cafecitos, propinas, recibido), el precio ("Un cafecito = 3 USDC") y el muro de cafecitos con sus recibos.

**Voz:** "Esta es la página de un creador. Su precio del cafecito y su muro, leído de la red: cada propina tiene el link a su transacción."

## Escena 3: Login con Cavos (0:50 a 1:15)

**Cuenta:** A (Cavos).

1. En `/cafecito_demo`, pulsar para conectar y elegir "Entrar con Google" (o "Entrar con email" y escribir el código de 9 caracteres que llega al correo).
2. Mostrar que la sesión queda abierta con una wallet de Stellar, sin extensión ni seed phrase.

**Voz:** "Quien apoya no necesita una wallet. Entra con su email o con Google y Cavos le crea una wallet de Stellar en el momento."

Nota: si el email o Google ya se usó en la preparación, Cavos recupera la misma wallet (ya tiene los USDC y las dos propinas previas).

## Escena 4: Propina sin gas (1:15 a 1:50)

**Cuenta:** A (Cavos).

1. Elegir 1 cafecito y escribir un mensaje público corto (por ejemplo "¡Gracias por el tutorial!"). Señalar el aviso de que el mensaje queda en la cadena para siempre.
2. Pulsar "Invitar 1 cafecito · 3 USDC". Mostrar los pasos (Preparar, Firmar, Enviar, Listo) sin ventana de extensión.
3. En el recibo, señalar "Comisión de la red Stellar: La cubre Cavos" y "CoffeeOnChain: 0.00 USDC".

**Voz:** "Un click. Cavos paga la comisión de red, así que quien apoya solo necesita los USDC. Y el USDC va de su wallet a la del creador en la misma transacción: CoffeeOnChain no lo toca."

## Escena 5: Muro verificable on-chain (1:50 a 2:20)

**Cuenta:** A (Cavos) o sin wallet.

1. Mostrar la propina nueva arriba del muro, con el mensaje.
2. Pulsar "Verificar en Stellar" (o el link de la transacción del recibo) y mostrar en stellar.expert la llamada a `tip` del contrato `CDSFQ3FB…NXDBG` y la transferencia de USDC de la wallet de A a la del creador.

**Voz:** "El muro no es un número que inventamos: cada cafecito es una transacción pública que cualquiera puede verificar."

## Escena 6: Meta con escrow de Trustless Work (2:20 a 3:40)

### 6a. El creador crea la meta

**Cuenta:** B (Freighter).

1. Conectar Freighter con la cuenta B en `/cafecito_demo`.
2. "Crear una meta": título (por ejemplo "Micrófono nuevo"), qué promete a cambio, meta de 5 USDC y fecha límite en unas horas. Señalar el aviso de que título y descripción quedan públicos en la cadena.
3. "Firmar y crear" y firmar en Freighter. Mostrar la meta "Abierta" con la barra en 0 y el link "Ver el escrow en el explorador".

**Voz:** "El creador abre una meta. Los aportes no van a su wallet ni a la nuestra: esperan en un escrow de Trustless Work."

### 6b. Aportar

**Cuenta:** C (Freighter).

1. Cambiar Freighter a la cuenta C (o usar otro perfil del navegador con C).
2. En "Aportá a la meta", poner 5 USDC, "Aportar 5 USDC" y firmar en Freighter.
3. Mostrar "¡Gracias! Tu aporte ya está en el escrow.", la barra completa y el aporte en la lista con su transacción.

**Voz:** "Cualquiera aporta. El dinero queda en el escrow, on-chain."

### 6c. Liberar al cumplirse

**Cuenta:** B (Freighter).

1. Volver a B. Aparece "Llegaste a la meta".
2. Escribir una prueba de entrega opcional (un link), "Firmar y marcar cumplida" y firmar.
3. Mostrar el estado "Cumplida: liberando los fondos" y después "Fondos liberados", con el aviso de que @cafecito_demo recibió el 99,7 % de lo juntado y el link "Ver la liberación".

**Voz:** "El creador marca la meta cumplida. La plataforma aprueba el hito y el escrow le libera los fondos. Trustless Work cobra 0,3 %."

### 6d. Devolución si vence

**Cuentas:** B (Freighter) para crear, C (Freighter) para aportar.

1. Con B, "Crear otra meta" con fecha límite a 3 minutos (el mínimo es 2) y meta de 5 USDC. Firmar.
2. Con C, aportar 1 USDC y firmar.
3. Cortar el video mientras pasa la fecha límite. El worker del backend vence la meta unos 30 segundos después y devuelve los aportes.
4. Mostrar "Vencida: devolviendo los aportes" y después "Aportes devueltos", con "Cada aportante recuperó su aporte menos el 0,3 % de Trustless Work" y el link "Ver la devolución".

**Voz:** "Si la meta vence sin cumplirse, el escrow le devuelve a cada aportante lo que puso, directo a su wallet."

## Escena 7: Credencial ACTA y contenido exclusivo (3:40 a 4:40)

**Cuenta:** A (Cavos).

1. Volver a la sesión de A en `/cafecito_demo` y bajar a "Credencial Supporter". Mostrar el progreso: 3 de 3 propinas.
2. Pulsar "Reclamar credencial". Señalar la nota: "No firmás ni pagás nada: CoffeeOnChain la emite". Esperar (puede tardar hasta un minuto; cortar el video si hace falta).
3. Mostrar "¡Listo! Tu credencial Supporter está en Stellar." y "Supporter verificado", con "Ver la transacción de la credencial".
4. Pulsar "Ver contenido exclusivo". Cavos firma un mensaje (no es una transacción y no cuesta nada).
5. Mostrar el texto y "Abrir el link exclusivo".

Alternativa con Freighter: una cuenta Freighter que cumpla el umbral reclama igual y firma el mensaje SEP-53 en la ventana de Freighter. Se puede mencionar en voz sin grabarla.

**Voz:** "Después de tres propinas, quien apoya reclama una credencial verificable de ACTA, emitida en Stellar. Para ver el contenido exclusivo, su wallet firma un mensaje y listo. El contenido vive fuera de la cadena: solo lo ve quien tiene la credencial."

## Escena 8: Cierre (4:40 a 5:00)

**Cuenta:** sin wallet.

1. Volver a la landing o a `/cafecito_demo`.
2. Placa final: "CoffeeOnChain · Invitale un cafecito. On-chain.", URL de la app y del repo (https://github.com/ReLichtyy/Coffee-On-Chain), y "Construido en Stellar con Cavos, Trustless Work y ACTA".

**Voz:** "Propinas verificables, personas privadas. CoffeeOnChain, en Stellar."

## Si algo falla durante la grabación

| Síntoma | Qué hacer |
|---|---|
| No aparecen "Entrar con email" ni "Entrar con Google" | Falta `VITE_CAVOS_APP_ID` en Vercel o se está en una preview: usar el dominio de producción |
| "Metas no disponibles por ahora" | El backend no tiene los secretos de Trustless Work: revisar `fly secrets` y `fly logs` |
| "Reclamar credencial" responde que no se pueden emitir credenciales | Credencial apagada (faltan secretos de ACTA) o pausada por topes o por saldo de la cuenta emisora (menos de 50 XLM): revisar `fly logs` |
| La meta queda en "Vencida: devolviendo los aportes" mucho tiempo | El worker reintenta con espera creciente; revisar `fly logs`. Grabar la devolución en otra toma |
| La propina falla por saldo | Pedir más USDC en https://faucet.circle.com para la wallet que paga |
