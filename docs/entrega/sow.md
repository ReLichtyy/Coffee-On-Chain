# Borrador del Scope of Work (SOW): CoffeeOnChain

Borrador para aplicar a **Instawards** (Stellar Community Fund), entregable obligatorio del Pura Vida Hackathon ([hackathon.md](../hackathon.md)). Sigue la estructura de la plantilla oficial "Instawards Statement of Work (SOW), 30-Day Scoped Engagement" (https://docs.google.com/document/d/1khVPKuIEKXWP5UiH_zcu1XJrvcbSDw4TxEeyfi3QWqw). Para entregar: hacer una copia de la plantilla y pasar este texto a sus tablas. Recomiendan revisarlo con Stellar Raven.

Lo marcado como **TODO** lo tiene que completar o confirmar el equipo: no está en el repo.

## 1. Información del proyecto y del equipo

| Campo | Valor |
|---|---|
| Project Name | CoffeeOnChain |
| Builder / Team Name | TODO |
| Primary Contact (Name + Email) | TODO |
| Ambassador Chapter | TODO |
| Ambassador Chapter Lead | TODO |
| Date Submitted | 2026-12-08 (TODO confirmar) |
| Suggested Sprint Start Date | TODO |

Links: app https://coffee-on-chain.vercel.app · demo https://coffee-on-chain.vercel.app/cafecito_demo · API https://coffeeonchain-api.fly.dev · código https://github.com/ReLichtyy/Coffee-On-Chain

## 2. Contexto: qué ya está construido (hackathon, testnet)

Durante el Pura Vida Hackathon (1 al 8 de diciembre de 2026) construimos el MVP en **Stellar testnet**:

| Pieza | Estado |
|---|---|
| Contrato Soroban `CDSFQ3FBUTEEJO7B4K7LE4AEPGK2WHSCNUKDSJCEZJHURTTN7JRNXDBG`: registrar creador, propinar en USDC directo al creador, eventos para el muro | Desplegado en testnet |
| Frontend (Vite + React): landing, crear página, página del creador con muro verificable | Publicado en Vercel |
| Backend (Rust, axum, SQLite): indexa los eventos del contrato, sirve la API, perfil off-chain firmado | Publicado en Fly.io |
| **Cavos**: login con email o Google, wallet embebida y propina sin comisión de red | Integrado |
| **Trustless Work**: metas con escrow single-release; la plataforma libera al cumplirse o devuelve los aportes si vence | Integrado (TODO: confirmar en producción) |
| **ACTA**: credencial "Supporter" tras N propinas, que desbloquea contenido exclusivo off-chain | Escrito (TODO: confirmar despliegue en producción) |

## 3. Problema y objetivo

**Problema que se aborda**

Las plataformas de propinas para creadores (estilo Buy Me a Coffee o Ko-fi) dependen de tarjetas aceptadas internacionalmente, cobran la comisión de la plataforma más la del procesador de pagos y retienen el dinero hasta pagarle al creador. En Latinoamérica eso deja afuera a mucha gente de los dos lados: quien quiere apoyar y no tiene tarjeta internacional, y quien crea y no puede cobrar. Además, el apoyo no se puede verificar: es un número que muestra la plataforma. Stellar resuelve el costo (una propina de 3 USDC paga una fracción de centavo de red) y la verificación (cada propina es una transacción pública), pero hoy casi nadie tiene una wallet de Stellar, y no existe un producto de propinas listo para que un creador lo use en producción.

**Objetivo de este Instaward**

TODO (equipo): confirmar el alcance. Propuesta: al terminar los 30 días, CoffeeOnChain funciona en **Stellar mainnet** con USDC real, creadores reales de Costa Rica reciben propinas en su página, y cualquier persona puede propinar con email o Google sin instalar nada.

## 4. Scope of Work (entregables a 30 días)

Propuesta a confirmar por el equipo. La decisión de pasar a mainnet la toma el equipo ([0001](../decisiones/0001-testnet-primero.md)); si no se aprueba, el entregable 1 se reduce a una beta pública en testnet.

### 4.1 Entregables incluidos

| Entregable | Descripción (qué se construye) | Por qué importa |
|---|---|---|
| 1. Beta en mainnet | Revisión de seguridad del contrato y del backend (claves de plataforma, firmas, límites), despliegue del contrato en mainnet con el USDC de Circle de mainnet, backend con base y backups de producción, y Cavos configurado para mainnet. Registrar una página también con Cavos (hoy solo con Freighter) | Sin mainnet no hay dinero real para los creadores. Registrar con Cavos quita el último paso que todavía pide una extensión |
| 2. Widget incrustable | `widget.js` de una línea: botón o tarjeta flotante que abre el pago en cualquier web (blog, README, stream), con la misma propina directa y el recibo on-chain | Es el multiplicador del producto: el creador cobra donde ya está su audiencia, sin mandarla a otra página |
| 3. Piloto con creadores (opcional) | Onboarding de 5 a 10 creadores de Costa Rica (TODO: definir número y perfil), con su página, una meta o recompensa para supporters, y métricas de uso | Valida que el problema es real y que el flujo funciona con gente que no es cripto-nativa |

**Fuera de alcance (explícitamente no incluido)**

- Retiro a moneda local por anchor (SINPE Móvil), propinas recurrentes y overlay para streams.
- Plan Pro, analytics avanzados y comisión de plataforma.
- App móvil nativa.
- Que el supporter firme su propia credencial de ACTA o que Cavos firme las transacciones de las metas (sigue con Freighter).
- Votación de aportantes para aprobar una meta (hoy la aprobación es automática al marcarla cumplida).

### 4.2 Presupuesto por entregable

| Monto pedido | Justificación |
|---|---|
| TODO (tope por Instaward: USD 5 000) | TODO (equipo): repartir entre horas de desarrollo, revisión de seguridad, hosting (Fly.io y Vercel), XLM para las cuentas de plataforma y de emisión de ACTA (5 XLM por credencial), y el piloto |

## 5. Plan de ejecución a 30 días

| Semana | Trabajo planeado | Resultado esperado |
|---|---|---|
| Semana 1 | Revisión de seguridad del contrato y del backend; cerrar los riesgos conocidos (precio que no emite evento, retención del RPC, backups) | Lista de hallazgos resueltos y contrato listo para mainnet |
| Semana 2 | Despliegue en mainnet (contrato, backend, frontend, Cavos); registrar páginas con Cavos | CoffeeOnChain en mainnet con una primera propina real verificable |
| Semana 3 | Widget `widget.js` y página de ejemplo para incrustarlo | Widget publicado y documentado |
| Semana 4 | Piloto con creadores, ajustes de UX, métricas y reporte | Creadores reales recibiendo propinas y reporte de resultados |

TODO (equipo): ajustar al reparto real de trabajo.

## 6. Evidencia de cumplimiento

### 6.1 Evidencia planeada

| Entregable | Tipo de evidencia | Descripción |
|---|---|---|
| 1. Beta en mainnet | ID del contrato en mainnet, hash de transacción, link a la app | Una propina real en el explorador (stellar.expert) que va directo de quien paga al creador, y el informe de la revisión de seguridad en el repo |
| 2. Widget | Repo, demo, video corto | Una página de ejemplo con el widget incrustado y una propina hecha desde él |
| 3. Piloto | Links a las páginas de los creadores, métricas | Lista de páginas activas y número de propinas, verificable en cadena |

### 6.2 Checklist de verificación (lo usa el Ambassador)

Se completa en la plantilla oficial: evidencia presente, parcial o faltante por entregable.

## 7. Siguiente paso

Después de este Instaward, lo más probable (TODO: marcar en la plantilla):

- Aplicar a SCF Build Award, con métricas del piloto y el widget en uso.
- Seguir con la fase siguiente del roadmap ([idea.md](../idea.md), sección 9): retiro a moneda local vía anchor, propinas recurrentes y overlay para streams.

## 8. Restricciones de Instawards

En la plantilla, el equipo confirma: alcance completable en 30 días o menos; Instawards financia ejecución, no exploración abierta; un proyecto recibe como máximo dos Instawards de seguimiento; cada Instaward tiene un tope de USD 5 000 y el total no puede pasar de USD 15 000.

Requisito del premio ([hackathon.md](../hackathon.md)): nadie del equipo puede tener un Instawards activo ni otro proyecto en curso financiado por el Stellar Community Fund o Instawards. TODO (equipo): confirmarlo.

## 9. Envío

El Ambassador Chapter Lead envía el SOW final por el formulario de Airtable de Instawards.
