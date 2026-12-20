# Enmienda 0001 — Identidad visual Tolocha

- **Versión de la constitución**: 1.0.0 → 1.1.0 (MINOR: se añade un principio)
- **Fecha**: 2026-12-20
- **Estado**: propuesta en la rama `001-iptv-player-mvp`; se ratifica al integrarse en `main`.

## Motivación

La constitución 1.0.0 no fijaba ningún criterio sobre el aspecto de la aplicación. Sin él, cada
especificación decidiría colores, tipografía y foco por separado, con riesgo de incoherencia y de
interfaces poco legibles en TV.

El responsable del proyecto quiere que el aspecto evoque un pinar o un bosque, en referencia a la
sierra de Tolocha (Bajo Aragón), y que TolochaIPTV sea reconocible como parte de la misma familia
que [TolochaRadio](https://github.com/izquierdojl/tolocharadio). TolochaRadio ya tiene una paleta
probada (verdes "pine", ocres "ochre", musgo "moss") con contrastes verificados, y un emblema de
sierra con sol; reutilizarlos da coherencia sin coste de diseño adicional.

## Cambio

- Nuevo principio **X. Identidad visual Tolocha**: pinar de Tolocha como referencia, fuente
  única de tokens en `docs/identidad-visual.md`, contraste mínimo 4,5:1, foco no dependiente solo
  del color y prohibición de recursos decorativos que comprometan el principio I.
- "Flujo de trabajo y puertas de calidad": el Constitution Check pasa a evaluar diez principios y
  la revisión de PR comprueba el uso de tokens y el contraste.

## Alternativas descartadas

- **Dejarlo solo en la especificación**: la identidad afecta a todas las funcionalidades
  futuras, no solo al MVP; debe regir de forma transversal.
- **Identidad propia distinta de TolochaRadio**: se pierde la coherencia de familia y obliga a
  rehacer el trabajo de contraste ya validado.
- **Varios temas desde el inicio**: contrario a YAGNI (principio VIII); el MVP usa solo el tema
  oscuro.

## Revisión de impacto en especificaciones existentes

| Especificación | Impacto | Acción |
|---|---|---|
| `specs/001-iptv-player-mvp` | Requisitos visuales no definidos; marcador de canal sin logo descrito como "inicial" | Añadidos FR-049 a FR-054, SC-013 y SC-014; marcador sustituido por monograma (FR-012, casos límite) |

No hay planes ni tareas generados todavía, así que no requieren cambios.
