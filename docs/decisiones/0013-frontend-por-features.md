# 0013: Frontend organizado por features, con tabla central de rutas

- **Fecha:** 2026-12-08
- **Estado:** Aceptada
- **Afecta:** `frontend/src/`

## Contexto

`pages/Home.tsx` tenía la landing y sus tarjetas en un solo archivo, y `App.tsx` mezclaba providers, marco de la página, títulos y la elección de página. A medida que se suman pantallas (metas, recompensas, perfil) eso no escala. Tomamos como base la estructura de otro proyecto del equipo (ARCSystem): `routes/`, `features/<área>/{pages,components}` y `components/{layout,ui}`.

## Decisión

- `routes/AppRouter.tsx` tiene la tabla de rutas: por cada ruta, qué renderiza y qué título pone. `routes/RootLayout.tsx` tiene los providers.
- `components/layout/AppLayout.tsx` es el marco de toda página (skip link, `Nav`, `<main>`, `Footer`).
- Cada área vive en `features/<área>/pages` y `features/<área>/components`. Empieza con `features/home`.
- Una página mantiene sus secciones adentro. Solo se saca a `components/` lo que se repite, tiene lógica propia o hace que la página pase de unas 250 líneas. En Home: `StepCard`, `TrackCard`, `ClaimForm` y `Accent`.
- `components/ui/Card.tsx` es la base de toda tarjeta (`.card`).
- El motor de navegación sigue siendo el router propio de `lib/router.ts` ([0006](0006-stack-del-frontend.md)): no se agrega `react-router`.

## Qué cuesta

- Convivencia temporal: `pages/Create` y `pages/CreatorPage` siguen en `pages/` hasta moverlas a `features/`.
- Una ruta nueva se toca en dos lugares (`parse` en `lib/router.ts` y la tabla de `AppRouter.tsx`).

## Qué no hacemos

- Cambiar cómo se ve la app: el HTML de la landing quedó idéntico (comparado en ES y EN).
- Copiar ARCSystem al pie de la letra: es un sistema de gestión con muchas pantallas protegidas; esto es una página pública.
- Mover los estilos de `styles.css` a archivos por componente: cambiaría el orden de la cascada.