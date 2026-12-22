# Implementation Plan: Películas y series: archivos de vídeo en línea

**Branch**: `dev` (sin rama propia) | **Date**: 2026-12-22 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/004-video-files/spec.md`

## Summary

Tratar las películas y episodios como lo que son, archivos con principio y fin:

1. **Reconocerlos** al abrirlos, por lo que admite el servidor y no solo por la duración, que mpv también da
   en los directos.
2. **Barra y saltos** a cualquier punto, con la caché en memoria de mpv repartida entre lo visto y lo
   pendiente, dentro del límite actual de 48 MiB.
3. **Progreso** guardado por vídeo en una tabla nueva: continuar solo, porcentaje y «Visto» en las listas, y
   marcado a mano.
4. **Final** distinguido de un corte de red, con cuenta atrás para el siguiente vídeo.

Los comportamientos de mpv de los que depende el diseño se midieron antes ([research.md](./research.md), R-43 a
R-48).

## Technical Context

**Language/Version**: Rust 1.100.1 (edición 2024).

**Primary Dependencies**: las actuales (Slint 1.19.1, libmpv2 7.0.1, mpv 0.42.0 en los paquetes y ≥ 0.38 en el
sistema, rusqlite). Ninguna nueva.

**Storage**: SQLite, migración 0003 con la tabla `video_progress`. La caché de vídeo está solo en memoria.

**Testing**: `cargo test --workspace` con `FakeEngine` y reloj simulado; motor real contra servidores locales
con y sin rangos; validación manual de [quickstart.md](./quickstart.md).

**Target Platform**: Linux (X11 y Wayland), Android 8.0+ de 64 bits y Windows.

**Project Type**: aplicación de escritorio y TV (workspace Cargo).

**Performance Goals**: salto dentro de lo cargado < 500 ms (medido: 41 a 87 ms) y fuera < 2 s (medido: hasta
1,01 s con índice); arranque < 1 s con 2.000 progresos; listas a 60 fps; cambio de canal < 1,5 s.

**Constraints**: memoria propia < 250 MB a 1080p (el total de caché no cambia respecto a 003, que midió 235
MB); el hilo de la interfaz no lee de mpv ni espera a la base de datos por el progreso.

**Scale/Scope**: 33 requisitos, 4 historias; dos módulos nuevos del núcleo y dos componentes de interfaz.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principio | Cómo lo cumple el diseño | Estado |
|---|---|---|
| I. Rendimiento | Mismo total de caché que hoy; progreso leído en un hilo de trabajo y guardado sin espera; solo se espera al cerrar, terminado el bucle de eventos y con un tope de 2 s; las filas consultan un mapa solo al dibujarse; `--mem`, `--bench-startup` y `--bench-zap` antes y después | ✅ con vigilancia (R-45) |
| II. Rust seguro | Sin `unsafe` nuevo: órdenes y propiedades por las vías que ya existen | ✅ |
| III. Capas | `video` y `progress` son puros y están en el núcleo; el motor sigue tras `PlayerEngine` y el almacén tras `Store` | ✅ |
| IV. Test-first | Pruebas antes del código en `video`, `progress`, sesión y migración; `looks_like_video` con pruebas de propiedades; cobertura del núcleo ≥ 85 % | ✅ |
| V. Paridad de entrada | Barra, pantalla final y marcado con ratón, teclado y cruceta; `action_parity.rs` se amplía | ✅ |
| VI. Multiplataforma | Mismo comportamiento; solo el aviso de segundo plano es propio de Android | ✅ |
| VII. Privacidad | Progreso solo local y sin direcciones; reconocer un vídeo en las listas no conecta; el siguiente se abre tras la cuenta atrás, que es parte de la reproducción iniciada por el usuario y se puede cancelar | ✅ |
| VIII. Simplicidad | Sin dependencias nuevas; se reutilizan sesión, panel, menú contextual y reconexión | ✅ |
| IX. Robustez | Cortes, archivos incompletos y servidores sin rangos tienen salida definida; como mucho tres reconexiones sin avanzar en el archivo (R-46) | ✅ |
| X. Identidad visual | Barra y progreso con los tokens de `Theme`; el estado lleva texto además de color; se actualiza `docs/identidad-visual.md` | ✅ |

**Resultado**: se supera la puerta sin violaciones. Revaluado tras la Fase 1 y tras el análisis previo a la
implementación, que precisó los principios I (esperas a la base de datos) y IX (reintentos acotados).

## Project Structure

### Documentation (this feature)

```text
specs/004-video-files/
├── plan.md              # Este archivo
├── research.md          # Fase 0: decisiones R-43 a R-52, con medidas
├── data-model.md        # Fase 1: clase de contenido, posición, progreso, sesión y capas
├── quickstart.md        # Fase 1: guía de validación
├── contracts/
│   ├── player-engine.md # Motor, sesión y almacén
│   └── input-actions.md # Teclas, barra, pantalla final y menú
├── checklists/requirements.md
└── tasks.md             # Fase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/
├── tolocha-core/src/
│   ├── video.rs                         # nuevo: Media, looks_like_video, Transport
│   ├── progress.rs                      # nuevo: Progress y ProgressTracker
│   ├── playback.rs                      # Ended, start_ms, reconexión en el punto, final o corte
│   ├── history.rs, ports.rs, testing.rs # borrado conjunto y métodos del almacén
├── tolocha-store/src/
│   ├── migrations/0003_video_progress.sql
│   ├── db.rs, store.rs                  # versión 3, envío sin espera y flush con tope
├── tolocha-player/src/
│   ├── fake.rs, lib.rs                  # ampliación del trait
│   └── mpv/engine.rs                    # Media, seek_to, start, límites de caché, Ended
├── tolocha-ui/
│   ├── src/input.rs                     # contextos Video, Bar y End; tecla Inicio
│   ├── src/controllers/{player,context_menu}.rs
│   ├── src/{models,present}.rs          # progreso en las filas
│   ├── ui/components/seek_bar.slint     # nuevo
│   ├── ui/components/end_panel.slint    # nuevo
│   ├── ui/components/channel_row.slint  # barra, porcentaje y «Visto»
│   ├── ui/views/{player,search}.slint
│   └── i18n/{es,en}/…                   # textos
└── tolocha-app/src/
    ├── app/{mod,player,personal}.rs     # guardar, continuar, marcar, encadenar
    └── platform/android.rs              # guardar al pasar a segundo plano
platform/android/app/src/                # TolochaActivity avisa del paso a segundo plano, como con las teclas
scripts/{make-battery.sh,file-server.py}
README.md, CHANGELOG.md, docs/{uso,identidad-visual}.md
```

**Structure Decision**: se mantiene el workspace. `Transport` va aparte de `Timeshift` porque sus reglas son
opuestas (posición absoluta frente a distancia al directo) y así el directo no se toca.

## Orden recomendado

1. Reconocer vídeos y distinguir final y corte en motor y sesión: es la base y el riesgo principal.
2. Barra y saltos (historia 1), con la medida de memoria.
3. Guardar y continuar (historia 2).
4. Progreso en las listas y marcado (historia 3).
5. Pantalla final y siguiente vídeo (historia 4). Hasta entonces, al terminar se vuelve a la lista.
6. Documentación, validación y cierre. Al añadir funciones compatibles, corresponde a una versión menor.

## Complexity Tracking

Sin violaciones que justificar.
