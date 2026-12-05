# ☕ CoffeeOnChain: Propinas sobre Stellar

> **"Invitale un cafecito" a cualquier creador, pagado en USDC sobre Stellar, con recibo público y verificable.**
> Estilo Buy Me a Coffee, pero nativo de Stellar: sin plataformas que se queden con el 5%, sin pagaros con tarjeta, y con la opción de que el creador recompense al que aporta.

- **Nombre:** CoffeeOnChain
- **Tagline:** "Invitale un cafecito. On-chain." / "Drop a coffee. On-chain."
- **Sitios tentativos:** coffeeonchain.xyz · coffeeonchain.app

---

## 1. La idea en palabras simples

Un creador (streamer, developer, artista, newsletter, músico) crea su página de CoffeeOnChain con un click. Obtiene:

- **Su link público:** `coffeeonchain.xyz/tuusuario` con su foto, descripción y botones de propina.
- **Un widget para incrustar:** un botón o tarjeta flotante que se pega en cualquier web con **una línea de código** (como el botón de Stripe o el de Buy Me a Coffee).
- **Su dirección Stellar:** las propinas llegan en USDC directo a su wallet. **El dinero nunca pasa por nosotros.**

Quien quiere apoyar:

1. Abre el link o el widget, elige un monto (un cafecito = 3 USDC, o el que sea).
2. Puede dejar nombre y mensaje (opcional).
3. Conecta su wallet (Freighter, xBull, Lobstr) y paga en USDC sobre Stellar.
4. La propina aparece en el "muro de cafecitos" público y verificable del creador.

**El gancho que lo diferencia de Buy Me a Coffee:** todo es público y verificable on-chain. Cualquiera puede comprobar cuántos cafecitos le compraron de verdad a alguien. No hay cifras infladas: cada propina es una transacción real. Y el nombre lo dice: **CoffeeOnChain**: el café está en la cadena.

---

## 2. Por qué Stellar encaja (y no es decorativo)

| Necesidad del producto | Qué ofrece Stellar |
|---|---|
| Propinas de montos chicos ($1-$10) sin que la comisión se lo coma | Comisiones de centavos, casi cero |
| Dinero estable, no volátil | USDC nativo sobre Stellar |
| Persona a persona, sin intermediario que custodie | El contrato solo junta la propina y la envía directo al creador |
| Que lo use gente de LatAm y del mundo | Anchors de Stellar convierten a moneda local (colones, pesos, etc.) |
| Widget web que firma con la wallet del navegador | Freighter + Stellar Wallets Kit: experiencia tipo Stripe Checkout |

Si esto fuera en Ethereum, una propina de 3 USD podría costar más de 3 USD en gas. En Stellar cuesta una fracción de centavo. **Ese es el argumento central.**

---

## 3. Cómo funciona por dentro

```
┌────────────────────────── Navegador ──────────────────────────┐
│   Web del creador (con widget) · Página coffeeonchain.xyz/user  │
│   Stellar Wallets Kit: Freighter / xBull / Lobstr               │
└──────────────┬─────────────────────────────────────────────────┘
               │ firma la transacción
               ▼
┌───────────────────────────────────────────────────────────────┐
│   Contrato CoffeeOnChain (Soroban)                             │
│   - registrar_creador()  → crea perfil, guarda wallet destino  │
│   - propinar(creador, monto, mensaje)  → envía USDC directo     │
│   - registrar_recompensa(creador, contenido)  → token de acceso │
│   - reclamar_recompensa(token)  → desbloquea contenido extra    │
│   - muro(creador)  → lista pública de propinas                  │
└──────────────┬─────────────────────────────────────────────────┘
               │ USDC va directo a la wallet del creador
               ▼
        Wallet del creador (o cuenta multifirma)
```

**Reglas básicas del contrato:**
- La propina viaja **directamente** del que paga a la wallet del creador en la misma transacción. El contrato toca el dinero un instante, no lo custodia.
- Cada propina emite un **evento** (registro on-chain) con: monto, mensaje opcional, hash del que paga. El muro lee los eventos.
- El creador define su "precio del cafecito" y metas ("juntando 50 cafecitos para la nueva cámara").
- `require_auth` en todo: nadie puede propinar en nombre de otro ni cambiar el perfil ajeno.

---

## 4. El widget para incrustar en webs ⭐

Es la feature que más adopción puede traer, porque el creador ya tiene su web, su blog o su portfolio y no quiere mandar gente a otra plataforma.

**Cómo se usa (meta: una sola línea):**

```html
<script src="https://coffeeonchain.xyz/widget.js"
        data-creator="tuusuario"
        data-theme="dark"
        data-position="right"></script>
```

Con eso aparece un botón flotante "☕ Drop a coffee". Al hacer click:

1. Se abre una tarjetita (modal) con el mensaje del creador y botones de monto.
2. Detecta la wallet del visitante (Freighter, xBull, o escaneo de QR para wallets móviles como Lobstr).
3. Firma y paga sin salir de la web del creador.
4. Muestra "¡Gracias!" con el link a la transacción en un explorador.

**Variantes del widget:**
- **Botón flotante** (el clásico).
- **Tarjeta embebida** para poner al final de cada artículo ("¿Te sirvió este tutorial? Invitame un cafecito").
- **Badge de GitHub / README** con el conteo de cafecitos en tiempo real.
- **Overlay para streams** (OBS): alerta en vivo cuando llega una propina, estilo StreamElements pero on-chain.

---

## 5. Features: el menú completo

### Núcleo (sin esto no hay producto)
| Feature | Qué es |
|---|---|
| Perfil de creador | Foto, nombre, bio, links, wallet destino |
| Muro de cafecitos | Lista pública de propinas con mensaje, fecha y link a la tx |
| Botones de monto | "Un cafecito 3 USDC", "Doble 6 USDC", o monto libre |
| Metas | Barra de progreso pública ("50 cafecitos para la cámara") |
| Widget web | El script incrustable de una línea |

### Recompensas y contenido para quien aporta ⭐
El creador puede premiar a quienes apoyan. Niveles de recompensa:

| Nivel | Ejemplo de recompensa |
|---|---|
| 1 cafecito | Nombre en el muro con agradecimiento |
| 3 cafecitos | Acceso a contenido exclusivo (link secreto rotado cada semana) |
| 5 cafecitos | Descarga de un recurso (PDF, preset, plantilla, código) |
| 10 cafecitos | Mención en el video / newsletter / stream |

**Cómo se implementa sin que sea un dolor:** quien acumula X cafecitos con un creador recibe un **token de acceso** (registrado en el contrato). El contenido exclusivo vive en un link normal pero protegido: el sitio verifica el token on-chain antes de mostrarlo. Sin usuarios ni contraseñas: **tu wallet es tu credencial.** Esto es muy Stellar: la identidad es la cuenta, no un email.

**Extra poderoso:** los cafecitos acumulados pueden ser el desbloqueador de una **comunidad** (canal privado de Discord con verificación de wallet, estilo Guild.xyz).

### Extras que suman
- **Propina anónima o con nombre:** el que paga elige si aparece con su handle o como "anónimo".
- **Propinas recurrentes:** "5 USDC al mes a mi newsletter favorita" con un contrato que cobra solo (pagos recurrentes nativos de Soroban).
- **Propina en vivo en streams:** overlay + lectura en voz alta del mensaje.
- **Muro embebible:** pegar tu muro de cafecitos en cualquier web, como testimonios.
- **Leaderboard de supporters:** los que más han apoyado a un creador, con rango visible ("Top fan").
- **Diferentes activos:** aceptar XLM además de USDC; el creador elige.

---

## 6. Privacidad: qué es público y qué no en Stellar ⚠️

Pregunta clave, y conviene ser honestos: **Stellar es una blockchain pública. Todo lo que pasa en cadena es visible para siempre.** Así que el diseño define qué se pone en cadena y qué se queda fuera:

### Lo que queda público on-chain (por diseño)
- La **dirección (wallet)** del que propina y del creador.
- El **monto** de cada propina.
- El **momento** de cada propina.
- Los mensajes si se escriben en cadena (los eventos).

### Lo que se mantiene fuera de la cadena (en la base de datos del frontend)
- Nombre/handle, avatar y bio del creador.
- Mensajes de propina (si el usuario eligió "mensaje privado" o el creador prefiere guardarlos off-chain).
- Emails, contenido exclusivo, lista de descargas.

### Estrategia recomendada: híbrida
| Dato | Dónde | Por qué |
|---|---|---|
| Propina + wallets | On-chain | Es el corazón: verificable, sin base de datos que mienta |
| Mensaje público | On-chain (evento) | Que el muro sea verificable de verdad |
| Mensaje privado | Off-chain | Nadie más debe poder leerlo |
| Identidad civil (nombre, email, redes) | Off-chain | Nunca se necesita en cadena |

**Limitaciones de privacidad que hay que decirle al usuario:**
- Si alguien sabe que tu wallet es tuya, **puede ver todo tu historial de propinas** a todos los creadores. (Igual que con cualquier blockchain.)
- Para crear verdadera distancia entre identidad y wallet, un usuario puede usar **una cuenta Stellar distinta** para propinar. El producto puede incluso facilitarlo: un modo "propinar desde otra cuenta" con un click.
- Mensajes on-chain son **permanentes**: no se borran. Por eso el mensaje privado va off-chain.
- Si el producto crece, se puede explorar la privacidad selectiva (Stellar tiene investigación en esta área), pero **para el MVP lo honesto es: monto y wallets públicos, identidad y mensajes privados por diseño.**

**Regla de oro del copy:** "Propinas verificables, personas privadas." Que sea el eslogan y la promesa del producto.

---

## 7. Negocio: cómo gana dinero CoffeeOnChain

| Modelo | Cómo | Comentario |
|---|---|---|
| **Comisión baja** | 1% de cada propina (vs 5% de Buy Me a Coffee + tarifas de pago) | El pitch: "te quedás con el 99%" |
| **Plan Pro** | Suscripción mensual del creador: analytics, widgets premium, overlays de stream, múltiples metas | Recurrente y predecible |
| **Servicios para empresas/creadores grandes** | Campañas de matching ("cada cafecito se duplica"), widgets personalizados | B2B, no bloquea a los chicos |

**Por qué es defendible:** Buy Me a Coffee y Ko-fi cobran 5% y dependen de tarjetas de crédito (que excluyen a medio mundo y bloquean a los creadores de "adult content" o sancionados). CoffeeOnChain cobra 1%, funciona global, y el recibo es público. En LatAm, donde las tarjetas internacionales son un lujo, cobrar en USDC por Stellar es una ventaja real, no un lujo técnico.

---

## 8. Riesgos y objeciones honestas

| Riesgo / objeción | Realidad y respuesta |
|---|---|
| La gente no tiene wallet de Stellar | Es el obstáculo #1. Mitigación: wallet embebida con passkey (Stellar soporta Passkeys), y el widget acepta QR para Lobstr móvil. Aun así, el MVP apunta a la audiencia cripto-friendly primero (devs, streamers cripto, newsletters de cripto) |
| ¿Y si no me llega el dinero? | Es el argumento a favor: va directo a tu wallet, no pasa por nuestra caja. Que sea el slide #3 del pitch |
| USDC puede asustar | Mostrar los montos en dólares ("3 USDC ≈ $3") y ofrecer retiro a moneda local vía anchor |
| Competencia ya existente | Buy Me a Coffee/Ko-fi no aceptan cripto nativo; las plataformas de propinas cripto existentes son de Ethereum/Solana con fees altos o custodia. El nicho "propinas baratas en USDC con widget embebible" está abierto en Stellar |
| Regulatorio | Consultar (el creador recibe donaciones, no es intermediación de pago si el dinero nunca pasa por nosotros: ventaja de la arquitectura directa). No soy abogado: validar con uno antes de escalar |

---

## 9. Roadmap

### Fase 1: MVP (2-4 semanas con IA)
- Contrato Soroban: registrar creador, propinar en USDC, eventos para el muro.
- Página pública del creador con muro, metas y botones de monto.
- Conexión con Freighter (Stellar Wallets Kit).
- Testnet primero, mainnet con USDC real cuando esté todo probado.

### Fase 2: El widget (el multiplicador)
- `widget.js` incrustable con una línea.
- Modal de pago con detección de wallet y QR para móvil.
- Badge para READMEs de GitHub.

### Fase 3: Recompensas
- Tokens de acceso por cafecitos acumulados.
- Contenido exclusivo con verificación de wallet.
- Integración con Discord (verificación de wallet para canales privados).

### Fase 4: Crecimiento
- Overlay para streams (OBS).
- Propinas recurrentes.
- Retiro a moneda local vía anchor (SINPE Móvil en Costa Rica).
- Plan Pro con analytics.

---

## 10. Checklist para arrancar

- [ ] Verificar dominio `coffeeonchain.xyz` / `.app` y handles (@CoffeeOnChain en X)
- [ ] Validar con 5-10 creadores: ¿aceptarían propinas en USDC? ¿qué les frena?
- [ ] Contrato Soroban en testnet: registrar + propinar + eventos
- [ ] Página de creador + muro leyendo eventos
- [ ] Integrar Stellar Wallets Kit (Freighter primero)
- [ ] Widget de una línea con modal de pago
- [ ] Decisión de privacidad documentada: qué va on-chain y qué no
- [ ] Prueba end-to-end en mainnet con USDC real (montos chicos)
- [ ] Onboarding de los primeros 10 creadores a mano

---

*Documento de trabajo. Stellar y Soroban evolucionan: validar APIs y mejores prácticas contra la documentación oficial antes de construir cada fase.*