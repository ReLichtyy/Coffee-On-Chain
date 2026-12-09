# Guion del pitch: CoffeeOnChain

El hackathon pide un pitch con **problema, solución y por qué este equipo es el indicado** ([hackathon.md](../hackathon.md)). No fija la duración: este guion dura unos **4 minutos** (cabe entre 3 y 5). Cada bloque tiene la slide y el texto para decir. Las slides están en [CoffeeOnChain: pitch](https://claude.ai/artifact/3fao4Yz9vCDeuri81UJQos), con este texto en las notas del orador.

Tono: cercano, en español neutro (el voseo está bien). Sin tecnicismos hasta la parte de los tracks.

## 1. Gancho (0:00 a 0:20)

**Slide:** logo de CoffeeOnChain y la frase "Invitale un cafecito. On-chain."

> ¿Alguna vez quisiste invitarle un café a alguien que te enseñó algo en internet? Un tutorial, una canción, un stream. Hoy eso pasa por una plataforma con tarjeta. Nosotros lo pasamos a Stellar.

## 2. El problema (0:20 a 1:00)

**Slide:** tres problemas, uno por línea.

> Las plataformas de propinas tienen tres problemas.
>
> Uno: cobran su comisión más la del procesador de pagos, y se quedan el dinero hasta pagarle al creador.
>
> Dos: necesitás una tarjeta aceptada internacionalmente. En Latinoamérica, mucha gente no la tiene, ni para pagar ni para cobrar.
>
> Tres: el apoyo no se puede comprobar. "Me compraron 500 cafés" es un número que muestra la plataforma.
>
> Cripto podría resolverlo, pero en muchas redes la comisión se come una propina de tres dólares, y casi nadie tiene una wallet.

## 3. La solución (1:00 a 1:40)

**Slide:** captura de la página de `/cafecito_demo` con el muro.

> CoffeeOnChain es un "Buy Me a Coffee" nativo de Stellar. Cada creador tiene su página con su precio del cafecito. Quien apoya paga en USDC y el dinero va directo de su wallet a la del creador, en la misma transacción. Nosotros nunca lo tocamos.
>
> Cada propina queda en la cadena: el muro de cafecitos es un recibo público, con el link a la transacción de cada uno. Propinas verificables, personas privadas: el nombre, la bio y el contenido exclusivo quedan fuera de la cadena.

## 4. Por qué Stellar (1:40 a 2:00)

**Slide:** "3 USDC de propina, menos de un centavo de comisión".

> Stellar es la red donde esto tiene sentido: comisiones de fracciones de centavo, USDC nativo, y anchors para llegar a moneda local más adelante. Si esto fuera en otra red, la comisión podría costar más que el café.

## 5. Los tres tracks, cada uno con un trabajo real (2:00 a 3:10)

**Slide:** tres columnas: Cavos, Trustless Work, ACTA.

> Integramos los tres tracks del hackathon, y ninguno está de adorno.
>
> **Cavos** resuelve el obstáculo número uno: no tener wallet. Entrás con tu email o con Google, Cavos te crea una wallet de Stellar y paga la comisión de red. Invitás un cafecito sin instalar nada.
>
> **Trustless Work** le da garantía a las metas. "Juntando 50 USDC para una tableta nueva." Los aportes esperan en un escrow, no en nuestra cuenta ni en la del creador. Si llega a la meta, la marca cumplida y el escrow le libera los fondos. Si vence sin llegar, el escrow le devuelve a cada persona lo que puso.
>
> **ACTA** premia a los que más apoyan. Después de tres propinas, reclamás una credencial verificable de Supporter, emitida en Stellar. Con ella, y firmando un mensaje con tu wallet (sin pagar nada), desbloqueás el contenido exclusivo del creador.

## 6. Demo en vivo o video (3:10 a 3:30)

**Slide:** link a https://coffee-on-chain.vercel.app/cafecito_demo y QR.

> Todo esto ya corre en Stellar testnet. Pueden entrar ahora a coffee-on-chain punto vercel punto app, barra cafecito_demo, y ver las propinas reales en el muro, con su transacción.

Si hay tiempo para demo en vivo, seguir las escenas 3 y 4 del [guion del video](guion-video.md) (login con Cavos y propina). Si no, mostrar el video.

## 7. Negocio y siguientes pasos (3:30 a 3:45)

**Slide:** roadmap corto.

> Hoy no cobramos comisión. El modelo es una comisión baja por propina y un plan Pro para creadores. Lo siguiente: mainnet con USDC real, un widget de una línea para cobrar desde cualquier web, y un piloto con creadores de Costa Rica. Ese es el alcance que proponemos para Instawards.

## 8. Por qué este equipo (3:45 a 4:00)

**Slide:** nombres y roles del equipo.

- **Frederic Jasmin:** contrato Soroban de propinas, primera versión de la web y la marca (logo).
- **Rihito:** backend en Rust (indexador y API), despliegue en Fly.io y Vercel, e integración de Cavos, ACTA y Trustless Work.
- **Elías** ([@Relict17-NotABot](https://github.com/Relict17-NotABot)): frontend, reestructuración del código y QA.

> Somos de Costa Rica y vivimos el problema de la tarjeta internacional: mucha gente acá no puede pagar ni cobrar con las plataformas de propinas. En una semana entregamos contrato, backend y frontend en Stellar testnet, con Cavos, ACTA y Trustless Work funcionando en producción. Frederic hizo el contrato Soroban, la primera versión de la web y la marca; Rihito, el backend en Rust, el despliegue y la integración de los tres tracks; Elías, el frontend, la reestructuración y el QA.
>
> CoffeeOnChain: invitale un cafecito. On-chain. Gracias.

## Preguntas probables del jurado

| Pregunta | Respuesta corta |
|---|---|
| ¿El contrato guarda el dinero? | No. La propina va de quien paga al creador en la misma transacción; el contrato no guarda saldo. La única excepción son las metas, que esperan en el escrow de Trustless Work, no en nuestro contrato |
| ¿Quién aprueba una meta? | La cuenta de plataforma, desde el backend, cuando el creador la marca cumplida. En el MVP la aprobación es automática; una versión real tendría revisión o voto de los aportantes |
| ¿Qué pasa si la meta no se cumple? | Al vencer, la plataforma abre una disputa y la resuelve devolviendo a cada aportante lo que puso (menos el 0,3 % de Trustless Work) |
| ¿Cavos firma todo? | Firma las propinas y el mensaje para ver el contenido exclusivo. Las metas se firman con Freighter: no probamos que Cavos firme el XDR de Trustless Work |
| ¿Qué es público? | Monto, wallets, fecha y el mensaje público de la propina. Nombre, bio y contenido exclusivo quedan fuera de la cadena |
| ¿Se puede hacer trampa con la credencial? | Solo cuentan propinas de al menos un cafecito y mínimo 1 USDC, y hay topes diarios de emisión por creador y en total |
| ¿Por qué no mainnet ya? | Testnet primero por decisión del equipo; mainnet va después de una revisión de seguridad, como parte del SOW |
