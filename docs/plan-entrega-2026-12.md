# Plan de entrega: Pura Vida Hackathon

**Estado:** en curso · **Escrito:** 2026-12-05 · **Cierre:** martes 8 de diciembre de 2026, 11:59 p. m. (hora de Costa Rica)

Este archivo es solo sobre **en qué orden se construye y qué tiene que ser cierto antes de entregar**. Qué entra en el MVP está en [alcance-mvp.md](alcance-mvp.md); cómo encaja todo, en [arquitectura.md](arquitectura.md); las reglas del hackathon, en [hackathon.md](hackathon.md).

## Orden

1. **Núcleo + Cavos.** Contrato en testnet, página del creador, propina directa, muro leyendo eventos, pago con wallet embebida. La demo base tiene que funcionar sola.
2. **ACTA.** Credencial de supporter y contenido exclusivo detrás de ella.
3. **Trustless Work.** Metas con escrow.
4. **Entregables.** Pitch, video de la demo, borrador del SOW, README.

Si el tiempo no alcanza, se recorta desde el paso 3 hacia arriba. El núcleo y los entregables nunca.

## Riesgos abiertos

| Riesgo | Por qué importa | Cómo se cierra |
|---|---|---|
| La wallet de Cavos no firma XDR de terceros | ACTA y Trustless Work devuelven XDR sin firmar | Probarlo con un XDR de testnet antes de integrar ACTA. Si no firma, esas acciones van con Freighter y la demo lo muestra |
| ~~Stack del frontend sin decidir~~ | Cerrado | [0006](decisiones/0006-stack-del-frontend.md) |
| ~~Almacenamiento off-chain sin decidir~~ | Cerrado (base de producción pendiente) | [0007](decisiones/0007-backend-monolito-rust.md) |
| Quién aprueba el hito de una meta | Sin eso el escrow no se libera | Decidir al integrar Trustless Work |
| Reparto de trabajo sin definir | Cinco días, varias personas en el mismo repo | Asignar cada fila de la tabla de abajo |

## Checklist antes de entregar

Nada se entrega hasta que todo esto esté tildado o recortado a propósito.

| Gate | Responsable | Estado |
|---|---|---|
| Contrato desplegado en testnet, ID anotado en [arquitectura.md](arquitectura.md#dónde-está-desplegado) | Frederic | hecho |
| Frontend publicado con URL pública | equipo | hecho |
| Backend desplegado e indexando antes del 12-dic (el RPC guarda unos 7 días desde el deploy del contrato) | equipo | hecho |
| Demo de punta a punta: crear creador, propinar, ver la propina en el muro | equipo | hecho |
| Track Cavos integrado (pago con wallet embebida) | equipo | en curso (integrado en prod, falta prueba manual final) |
| Track ACTA integrado (credencial de supporter) | equipo | hecho (E2E verificado en prod) |
| Track Trustless Work integrado (metas en escrow) | equipo | hecho (E2E verificado en prod) |
| Revisar si cada track pide algo aparte para postularse a su premio | equipo | revisado 2026-12-08: la web del hackathon y las docs públicas de los tracks no piden nada aparte; el README tiene una tabla por track con dónde probarlo y su código. Confirmar en el grupo de WhatsApp si los tracks pidieron algo ahí |
| Video de la demo | sin asignar | hecho (video del pitch y la demo publicado y enlazado en el README) |
| Pitch | sin asignar | hecho (grabado con [entrega/pitch.html](entrega/pitch.html); el guion va en las notas del orador de la presentación) |
| Scope of work con la plantilla oficial | sin asignar | hecho (Word en inglés con los datos del equipo en [entrega/sow.docx](entrega/sow.docx); falta el email de contacto, que no va en el repo público) |
| README con cómo correrlo y links a todo lo anterior | equipo | en curso (falta el link al video, marcado PENDIENTE) |
| Ningún secreto en el repo (claves, seeds, `.env`) | equipo | hecho |

Al cambiar el estado de un gate, actualizá esta tabla en el mismo PR.
