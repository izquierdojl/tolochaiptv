# Implementation Plan: Reproductor IPTV TolochaIPTV — MVP

**Branch**: `001-iptv-player-mvp` | **Date**: 2026-12-20 | **Spec**: [spec.md](./spec.md)

**Note**: This template is filled in by the `/speckit-plan` command; its definition describes the execution workflow.

## Summary

Reproductor IPTV nativo que carga listas M3U/M3U8 del usuario (URL o archivo), las presenta como
Grupos → Canales y reproduce HTTP progresivo, HLS y MPEG-TS sobre HTTP. Incluye búsqueda
instantánea tolerante a erratas, favoritos, historial, varias listas y funcionamiento sin conexión.
Se maneja con ratón, teclado o D-pad y tiene la identidad visual de pinar de la familia Tolocha.

Enfoque técnico: workspace de Cargo en Rust estable, con capas desacopladas:

- un núcleo puro (`tolocha-core`) con parser incremental tolerante, identidad estable de canal,
  búsqueda propia sobre un índice prenormalizado y la máquina de estados de reproducción;
- persistencia en SQLite y caché binaria `postcard` para el arranque en frío (`tolocha-store`);
- descargas con `ureq` en hilos de trabajo (`tolocha-net`);
- motor libmpv a través de un trait, dibujado con la render API OpenGL bajo la interfaz
  (`tolocha-player`);
- interfaz Slint con listas virtualizadas y navegación de foco propia (`tolocha-ui`);
- un binario por plataforma (`tolocha-app`).

Linux y Android (incluido Android TV) son plataformas primarias y Windows secundaria. Licencia
GPL-3.0-or-later. Detalle de decisiones en [research.md](./research.md).

## Technical Context

**Language/Version**: Rust estable 1.100.1, edición 2024, `rust-version = "1.95"` (R-01)

**Primary Dependencies**: Slint 1.19 (UI; FemtoVG en escritorio, Skia GLES en Android),
`libmpv2` 7.0 sobre libmpv ≥ 0.38, `ureq` 3.6 + rustls, `rusqlite` 0.44 (`bundled`), `postcard`
1.2, `unicode-normalization`, `encoding_rs`, `keyring-core` 1.1 + almacenes por plataforma,
`thiserror`, `anyhow` (solo binario), `log`, `blake3` (huellas), `rfd` (selector de
archivos en escritorio), `jni` (solo Android, selector SAF), `sys-locale` (idioma del sistema en
escritorio)

**Storage**: SQLite en modo WAL (listas, favoritos, historial, grupos ocultos, ajustes, índice de
logos); snapshots binarios `postcard` por lista; caché de logos en disco con LRU de 64 MB;
secretos en el llavero del sistema o en un archivo `0600` de reserva

**Testing**: `cargo test` (unitarios y de integración), `proptest` 1.12, `cargo-fuzz` 0.13
(nightly), `criterion` 0.8, `cargo-llvm-cov` (≥ 85 % en el núcleo), dobles `FakeEngine`,
`FakeFetcher`, `MemStore` y reloj simulado

**Target Platform**: Linux x86_64/aarch64 (X11 y Wayland; AppImage y Flatpak); Android API 26+
(móvil y Android TV; `arm64-v8a`, `armeabi-v7a`, `x86_64`); Windows x86_64 (secundaria)

**Project Type**: Aplicación nativa multiplataforma (escritorio + móvil + TV), workspace de
librerías y binario

**Performance Goals**: arranque en frío hasta la lista visible < 1 s con 50.000 canales en caché;
parseo de 50.000 entradas < 500 ms; zapping < 1,5 s; búsqueda < 100 ms por pulsación; interfaz a
60 fps

**Constraints**: memoria propia < 180 MB en reposo y < 250 MB reproduciendo 1080p; sin E/S en el hilo de
UI; funcionamiento sin conexión; cero telemetría; sin URLs con credenciales en pantalla ni en
registros; equipo de referencia: mini-PC x86 de gama media y TV box Android de 2 GB

**Scale/Scope**: listas de hasta 50.000 canales (se admiten más sin garantía de presupuesto),
varias listas por usuario; unas 8 vistas (bienvenida, grupos/canales, reproductor con panel,
búsqueda, gestor de listas, formulario de lista, ajustes, diálogos); 2 idiomas

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principio | Cómo lo cumple el diseño | Estado |
|---|---|---|
| I. Rendimiento | Presupuestos medidos con criterion (parseo, decodificación del snapshot, búsqueda, conciliación) y puerta de regresión del 10 % en CI; arranque a partir del snapshot binario; índice de búsqueda en segundo plano; E/S solo en hilos de trabajo; listas virtualizadas; `hwdec` activado; métricas de extremo a extremo con `--bench-startup`/`--bench-zap` en el equipo de referencia | ✅ |
| II. Rust seguro | `unsafe` solo en `tolocha-player::mpv` (FFI/GL) y en los puntos de entrada Android (`android_main` y la retrollamada JNI del selector SAF, `#[unsafe(no_mangle)]`), con `// SAFETY:`; `#![forbid(unsafe_code)]` en el resto de crates; `clippy::unwrap_used`/`expect_used` denegados fuera de tests; `thiserror` en librerías y `anyhow` en `tolocha-app`; fmt, clippy `-D warnings` y deny en CI | ✅ |
| III. Capas desacopladas | `tolocha-core` sin dependencias de UI, vídeo, red ni SQLite: define puertos (`Fetcher`, `Store`, `SecretStore`, `LogoCache`, `Clock`) y la sesión de reproducción. El motor (`PlayerEngine`, `VideoSurface`) y la UI se acceden por traits; el código de plataforma vive en `tolocha-app/src/platform/*` y `platform/android` | ✅ |
| IV. Calidad test-first | TDD en parser, `ChannelKey`, búsqueda, conciliación, `Session` y `tolocha-store`; fixtures sucios ([m3u-grammar.md](./contracts/m3u-grammar.md)); proptest y fuzzing sin pánicos; cobertura ≥ 85 % en `tolocha-core` y `tolocha-store` | ✅ |
| V. Paridad de entrada | Todo pasa por `Action` ([input-actions.md](./contracts/input-actions.md)); navegación espacial propia (Slint solo trae Tab); teclas de mando no mapeadas por Slint capturadas con el gancho de `android-activity`; test por vista de cobertura de acciones; foco con relleno, anillo y escala | ✅ |
| VI. Multiplataforma | Linux y Android en la matriz de CI que bloquea; Windows en CI sin bloquear; misma lógica y UI en todas, solo cambian el renderizador de Slint (por exigencia del backend Android) y los adaptadores de plataforma | ✅ |
| VII. Privacidad | Ninguna conexión que no sea lista, logo o stream solicitados o configurados; `SecretUrl` sin `Display`; `RedactedUrl` en registros; llavero del sistema o archivo `0600` con aviso; test de registros sin credenciales; mpv con `ytdl=no` y `load-scripts=no` | ✅ |
| VIII. Simplicidad | Cada dependencia justificada en [research.md](./research.md); sin runtime asíncrono; búsqueda propia en lugar de crates no adecuados; sin tema claro, EPG ni funciones fuera de alcance | ✅ (ver Complexity Tracking) |
| IX. Robustez | Parser tolerante sin rechazo por entrada; tiempos y reintentos explícitos (R-05, FR-019/FR-020); un fallo de actualización conserva el snapshot anterior; todo funciona desde la caché sin red | ✅ |
| X. Identidad visual | Tokens de `docs/identidad-visual.md` traducidos a un único `globals Theme` en `tolocha-ui/ui/theme.slint`; test que rechaza colores literales fuera de él; contraste verificado; sin efectos decorativos | ✅ |

**Resultado**: se supera la puerta sin violaciones. Revaluado tras la Fase 1 (diseño, contratos y
modelo de datos): sin cambios, se mantiene en ✅.

## Project Structure

### Documentation (this feature)

```text
specs/001-iptv-player-mvp/
├── plan.md              # Este archivo
├── research.md          # Fase 0: decisiones, versiones y spikes
├── data-model.md        # Fase 1: entidades, identidad, máquinas de estado, esquema
├── quickstart.md        # Fase 1: guía de validación de extremo a extremo
├── contracts/
│   ├── m3u-grammar.md   # Gramática aceptada, rechazo global, fixtures
│   ├── core-services.md # Puertos y servicios del núcleo, concurrencia, errores
│   ├── player-engine.md # PlayerEngine, VideoSurface, sesión de reproducción
│   └── input-actions.md # Acciones y su paridad ratón/teclado/D-pad
├── checklists/
│   └── requirements.md
└── tasks.md             # Fase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
Cargo.toml                    # workspace: miembros, perfiles, lints comunes
rust-toolchain.toml           # 1.100.1
deny.toml                     # licencias compatibles con GPLv3, avisos
LICENSE                       # GPL-3.0
CHANGELOG.md

crates/
├── tolocha-core/             # librería pura (forbid unsafe)
│   ├── src/
│   │   ├── model.rs          # Playlist, Group, Channel, ChannelKey, Favorite…
│   │   ├── m3u/              # parser incremental, atributos, codificación
│   │   ├── normalize.rs      # NFKD, sufijos de calidad, claves
│   │   ├── identity.rs       # ChannelKey y conciliación
│   │   ├── search/           # índice prenormalizado + OSA acotada
│   │   ├── library.rs        # alta/edición/borrado/actualización/activación
│   │   ├── navigator.rs      # grupos visibles, vecinos, número de canal
│   │   ├── favorites.rs, history.rs, refresh.rs
│   │   ├── playback.rs       # Session (máquina de estados)
│   │   ├── redact.rs         # SecretUrl, RedactedUrl
│   │   └── ports.rs          # Fetcher, Store, SecretStore, LogoCache, Clock
│   ├── tests/                # integración + fixtures/
│   └── benches/              # criterion: parse_50k, search, reconcile
├── tolocha-store/            # rusqlite + postcard + caché de logos + secretos
│   ├── src/{db.rs, migrations/, snapshot.rs, logos.rs, secrets.rs}
│   ├── tests/
│   └── benches/              # snapshot_decode_50k
├── tolocha-net/              # Fetcher sobre ureq (timeouts, cabeceras, streaming)
├── tolocha-player/           # PlayerEngine + VideoSurface; mpv/ (único unsafe) + fake.rs
├── tolocha-ui/               # Slint: ui/*.slint, theme.slint, i18n/*.po, focus.rs, input.rs, models.rs
└── tolocha-app/              # binario/cdylib: ensamblado, DI, platform/{linux,android,windows}.rs, diagnóstico --bench-*

fuzz/                         # cargo-fuzz: parse_m3u, normalize
platform/
├── android/                  # proyecto Gradle: manifiesto (leanback, banner), jniLibs, scripts de libmpv
└── linux/                    # manifiesto Flatpak, receta AppImage, .desktop, iconos
assets/branding/              # emblem.svg y derivados
docs/                         # identidad-visual.md, enmiendas/
.github/workflows/            # ci.yml, fuzz.yml, bench.yml, android.yml, release.yml
```

**Structure Decision**: workspace de Cargo con seis crates en `crates/`. Son los cinco propuestos
más `tolocha-net`, que aísla la pila HTTP/TLS. La dirección de las dependencias es única:

```text
tolocha-app ─► tolocha-ui ─► tolocha-core
     │  ├────► tolocha-player ─► tolocha-core
     │  ├────► tolocha-store ──► tolocha-core
     │  └────► tolocha-net ────► tolocha-core
```

`tolocha-core` no depende de ningún otro crate del proyecto. La integración nativa de cada
plataforma (proyecto Gradle, empaquetado de Linux) vive en `platform/`.

## Fases de implementación (orientativas para /speckit-tasks)

1. **Fundamentos**: workspace, lints, CI (fmt, clippy, deny, tests, cobertura) y spikes S-1 a S-4
   ([research.md](./research.md#spikes-obligatorios-antes-de-construir-encima)). Los spikes S-1 y
   S-3 son bloqueantes para la UI de reproducción.
2. **Núcleo con TDD** (historias 1–3): modelo, parser y fixtures, normalización e identidad,
   navegador, búsqueda, sesión de reproducción, `tolocha-store` y `tolocha-net`.
3. **Interfaz y motor** (historias 1–3): tema, foco y acciones, vistas de lista, reproductor con
   panel superpuesto y errores, búsqueda, `MpvEngine`.
4. **P2** (historias 4–6): favoritos con reordenación, historial y continuar, varias listas y
   actualización en segundo plano.
5. **P3 y cierre** (historia 7): ajustes, i18n, empaquetado (AppImage, Flatpak, APK/AAB),
   validación con [quickstart.md](./quickstart.md) en el equipo de referencia.

## Complexity Tracking

> Sin violaciones de la constitución. Se registran las decisiones que añaden complejidad para que
> la revisión las tenga presentes.

| Decisión | Por qué se necesita | Alternativa más simple descartada porque |
|---|---|---|
| Sexto crate `tolocha-net` | Que núcleo y almacén compilen y se prueben sin TLS ni red | Ponerlo en `tolocha-store` mezclaría responsabilidades y obligaría a compilar rustls en sus tests |
| Dos renderizadores de Slint (FemtoVG en escritorio, Skia en Android) | El backend Android de Slint solo admite Skia; FemtoVG es más ligero en escritorio | Skia en todas partes: más tamaño y memoria en escritorio sin beneficio funcional |
| Navegación de foco propia | Slint solo trae navegación con Tab; la paridad D-pad (principio V) lo exige | `slint-spatial-focus` está abandonado |
| Búsqueda con OSA acotada propia | Ningún crate mantenido ofrece tolerancia a erratas acotada y rápida | `nucleo` no tolera erratas; `strsim` no acota; `triple_accel` está abandonado |
