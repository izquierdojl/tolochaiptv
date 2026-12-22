# Implementation Plan: Controles de reproducción y lista lateral de canales

**Branch**: `dev` (sin rama propia) | **Date**: 2026-12-22 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/003-player-controls/spec.md`

## Summary

Completar el reproductor con los controles habituales de mpv y una lista de canales superpuesta:

1. **Teclas**: `F` pantalla completa y `B` favorito en toda la aplicación; `M`, `I`, `C`, `A`, `S` y Espacio
   durante la reproducción, con contextos de entrada nuevos.
2. **Búfer**: retroceder, avanzar y pausar con la caché en memoria de mpv, limitada a 48 MiB. Un módulo puro
   del núcleo lleva el retraso y limita los saltos.
3. **Pistas**: menús de audio y subtítulos, con la elección guardada por canal en una tabla nueva.
4. **Lista lateral**: el controlador `Browse` actual en modo de una columna, sobre el vídeo.
5. **Pantalla y ratón**: sin salvapantallas al reproducir (R-41) y ratón oculto sobre el vídeo (R-42).
6. **Panel de dos filas**, información de la reproducción, avisos, textos y documentación.

La viabilidad del búfer, la pausa y el cambio de pista se comprobó con mpv antes de diseñar
([research.md](./research.md), R-29 a R-34).

## Technical Context

**Language/Version**: Rust 1.100.1 (edición 2024).

**Primary Dependencies**: las actuales (Slint 1.19.1, libmpv2 7.0.1, mpv 0.42.0 en los paquetes y ≥ 0.38 en
el sistema, rusqlite). Ninguna nueva.

**Storage**: SQLite, migración 0002 con la tabla `track_choices`. El búfer está solo en memoria.

**Testing**: `cargo test --workspace` con `FakeEngine` y reloj simulado; motor real contra una fuente local;
validación manual de [quickstart.md](./quickstart.md).

**Target Platform**: Linux (X11 y Wayland), Android 8.0+ de 64 bits y Windows.

**Project Type**: aplicación de escritorio y TV (workspace Cargo).

**Performance Goals**: salto < 500 ms (medido: < 50 ms); cambio de audio < 1 s (medido: 0,43 s); lista lateral
< 200 ms y 60 fps con 50.000 canales; menús < 100 ms; cambio de canal < 1,5 s.

**Constraints**: memoria propia < 250 MB a 1080p con el búfer lleno (estimación: 238 a 242 MB); ninguna
lectura de mpv en el hilo de la interfaz.

**Scale/Scope**: 34 requisitos, 6 historias; dos componentes de interfaz nuevos y dos módulos del núcleo.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principio | Cómo lo cumple el diseño | Estado |
|---|---|---|
| I. Rendimiento | Búfer con límite fijo, que hoy no existe; `--mem` y `--bench-zap` antes y después; estadísticas solo cuando se ven y leídas fuera del hilo de interfaz | ✅ con vigilancia (R-30) |
| II. Rust seguro | La lectura de nodos de mpv amplía `mpv/ffi.rs`, el módulo FFI aislado, con `// SAFETY:` | ✅ |
| III. Capas | `timeshift` y `tracks` son puros y están en el núcleo; el motor sigue tras `PlayerEngine` | ✅ |
| IV. Test-first | Pruebas antes del código en `timeshift`, `tracks`, sesión y migración; cobertura del núcleo ≥ 85 % | ✅ |
| V. Paridad de entrada | Cada acción tiene tecla, botón y vía con cruceta; `action_parity.rs` se amplía. Pantalla completa no aplica en Android | ✅ |
| VI. Multiplataforma | Mismo comportamiento; el teletexto no se ofrece en ninguna, aunque alguna libmpv lo admita | ✅ |
| VII. Privacidad | Sin conexiones nuevas; búfer solo en memoria; la información no muestra direcciones | ✅ |
| VIII. Simplicidad | Sin dependencias nuevas; la lista lateral reutiliza `Browse` y sus modelos | ✅ |
| IX. Robustez | Saltos limitados antes de enviarse; un corte agota el búfer y pasa a la reconexión actual | ✅ |
| X. Identidad visual | Componentes con los tokens de `Theme`; `docs/identidad-visual.md` recoge el panel de dos filas y la lista lateral | ✅ |

**Resultado**: se supera la puerta sin violaciones. Revaluado tras la Fase 1: sin cambios. El principio I
depende de la medida final de memoria, que bloquea la entrega; la alternativa es reducir el búfer a 40 MiB.

## Project Structure

### Documentation (this feature)

```text
specs/003-player-controls/
├── plan.md              # Este archivo
├── research.md          # Fase 0: decisiones R-29 a R-40, con medidas
├── data-model.md        # Fase 1: pistas, elección, desplazamiento temporal, capas
├── quickstart.md        # Fase 1: guía de validación
├── contracts/
│   ├── player-engine.md # Órdenes y eventos nuevos del motor
│   └── input-actions.md # Teclas por contexto y panel
├── checklists/requirements.md
└── tasks.md             # Fase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/
├── tolocha-core/src/
│   ├── timeshift.rs                     # nuevo: retraso, límites de salto y pausa
│   ├── tracks.rs                        # nuevo: Track, TrackChoice y correspondencia
│   ├── playback.rs                      # órdenes, eventos y sesión con Timeshift
│   └── ports.rs                         # Store::track_choice / set_track_choice
├── tolocha-store/src/
│   ├── migrations/0002_track_choices.sql
│   ├── db.rs, store.rs                  # versión 2 del esquema y sus consultas
├── tolocha-player/src/
│   ├── fake.rs, lib.rs                  # ampliación del trait
│   └── mpv/{engine,ffi}.rs              # opciones, órdenes, pistas, búfer y estadísticas
├── tolocha-ui/
│   ├── src/input.rs                     # acciones y contextos
│   ├── src/controllers/player.rs        # capas, panel de dos filas, menús de pistas
│   ├── src/controllers/browse.rs        # modo lateral
│   ├── src/present.rs
│   ├── ui/views/player.slint            # panel, indicadores e información
│   ├── ui/components/side_panel.slint   # nuevo
│   ├── ui/components/track_menu.slint   # nuevo
│   ├── ui/app.slint, ui/theme.slint
│   └── i18n/{es,en}/…                   # textos
└── tolocha-app/src/
    ├── app/{mod,player}.rs              # contextos, órdenes y elección de pistas
    └── platform/remote_keys.rs          # reproducción/pausa
scripts/{make-battery.sh,live-server.py}
README.md, CHANGELOG.md, docs/{uso,identidad-visual}.md
```

**Structure Decision**: se mantiene el workspace. Los módulos nuevos del núcleo aíslan las dos reglas con más
casos (retraso y correspondencia de pistas) para probarlas sin mpv.

## Orden recomendado

1. Límites del búfer en mpv y medida de memoria: es el riesgo principal y corrige un problema actual.
2. Teclas, contextos y panel de dos filas: base de todo lo demás.
3. Historias por prioridad: lista lateral (P1), pantalla completa y silencio (P1), búfer y pausa, audio,
   subtítulos (P2) e información (P3).
4. Documentación, validación y cierre para la 0.3.0.

## Complexity Tracking

Sin violaciones que justificar.
