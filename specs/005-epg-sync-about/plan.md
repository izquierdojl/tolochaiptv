# Implementation Plan: Guía, datos compartidos, copia de seguridad y «Acerca de»

**Branch**: `dev` (sin rama propia) | **Date**: 2026-12-23 | **Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/005-epg-sync-about/spec.md`

## Summary

Cuatro bloques, todos en la versión **0.5.0**:

1. **«Acerca de»**: página con la versión, consulta a GitHub a petición y, en Android, descarga e instalación del APK.
2. **Guía**: lector XMLTV por eventos, un archivo SQLite por lista, programa actual en todas las listas, programación
   por canal y parrilla.
3. **Datos compartidos**: cada dato lleva una marca de reloj lógico; los dispositivos se unen con un código y se conectan
   directamente y cifrados.
4. **Copia de seguridad**: un archivo cifrado que usa las mismas reglas de combinación.

Lo más arriesgado de la guía y del cifrado se midió antes ([research.md](./research.md), R-57, R-58 y R-66).

## Technical Context

**Language/Version**: Rust 1.100.1 (edición 2024); Kotlin en `TolochaActivity`.

**Primary Dependencies**: las actuales más `quick-xml` (guía), `snow`, `spake2` y `argon2` (datos compartidos y copia). `webbrowser`,
`flate2`, `chrono` y `chacha20poly1305` se declaran, pero ya se compilan o llegan con las anteriores.

**Storage**: SQLite, migraciones 0004 (guía) y 0005 (marcas e intercambio); `guides/<id>.sqlite`; almacén seguro para las
direcciones de guía con credenciales y la identidad del dispositivo.

**Testing**: `cargo test --workspace` con dobles y reloj simulado; tres dispositivos simulados en memoria para la combinación;
conexiones reales en `127.0.0.1`; servidores locales de versiones y guías; [quickstart.md](./quickstart.md) a mano.

**Target Platform**: Linux (X11 y Wayland), Android 8.0+ de 64 bits (`targetSdk` 36) y Windows.

**Project Type**: aplicación de escritorio y TV (workspace Cargo).

**Performance Goals**: guía de 5.000 canales y 7 días en menos de 60 s en la caja (medido en PC: 2,5 s); parrilla de 500 canales
en menos de 500 ms (medido: 7 ms de consulta); 60 fps; cambio propagado en menos de 30 s; arranque < 1 s.

**Constraints**: memoria propia < 180 MB en reposo y 250 MB en reproducción; ninguna red, disco ni cifrado en el hilo de la
interfaz; ninguna conexión sin que el usuario la pida o active.

**Scale/Scope**: 51 requisitos, 8 historias; un crate nuevo; cinco pantallas nuevas y cambios en Ajustes, listas y panel.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principio | Cómo lo cumple el diseño | Estado |
|---|---|---|
| I. Rendimiento | Guía en su propio archivo e hilo; «ahora» en un mapa de 1 MB; parrilla solo con lo visible; Argon2 con 19 MiB; `--bench-startup`, `--bench-zap` y `--mem` antes de empezar y al cerrar cada bloque | ✅ con vigilancia en la caja |
| II. Rust seguro | Sin `unsafe` nuevo; errores con `thiserror` en `tolocha-sync` | ✅ |
| III. Capas | Lector XMLTV, relojes, combinación y versiones son puros y están en el núcleo; red y disco, tras traits; Android, en `platform` | ✅ |
| IV. Test-first | TDD en `guide`, `sync` y `release`; propiedades: combinar en cualquier orden da lo mismo; fuzz de XMLTV, mensajes y archivos de copia | ✅ |
| V. Paridad de entrada | Contrato de teclas por pantalla; código solo con números; `action_parity.rs` ampliado | ✅ |
| VI. Multiplataforma | Mismo comportamiento; la instalación difiere por decisión de la especificación | ✅ |
| VII. Privacidad | Comprobar versiones y compartir, desactivados por defecto; la guía no se descarga hasta que el usuario la activa al guardar la lista o al aceptar el ofrecimiento (FR-001); secretos en el almacén seguro; copia siempre cifrada; `no_unsolicited_network.rs` y `privacy.rs` ampliados | ✅ |
| VIII. Simplicidad | Cuatro dependencias nuevas, justificadas en R-57, R-66 y R-69; las demás ya se compilaban (tabla de research.md); descubrimiento con la biblioteca estándar | ✅ (ver Complexity Tracking) |
| IX. Robustez | Un fallo no sustituye datos válidos; reintentos acotados (R-61, R-67); importación en una transacción | ✅ |
| X. Identidad visual | Tokens de `Theme`; celdas de la parrilla y progreso añadidos a `docs/identidad-visual.md`; estado con texto además de color | ✅ |

**Resultado**: se supera la puerta sin violaciones, antes de la investigación y tras el diseño.

## Project Structure

### Documentation (this feature)

```text
specs/005-epg-sync-about/
├── plan.md               # Este archivo
├── research.md           # Fase 0: decisiones R-53 a R-71, con medidas
├── data-model.md         # Fase 1: versiones, guía, marcas, dispositivos y copia
├── quickstart.md         # Fase 1: guía de validación por bloque
├── contracts/
│   ├── core-services.md  # Traits nuevos y ampliados
│   ├── guide-xmltv.md    # Qué se acepta de una guía
│   ├── sync-protocol.md  # Anuncio, unión y mensajes
│   ├── backup-format.md  # Archivo .tolocha
│   └── input-actions.md  # Teclas y pantallas
├── checklists/requirements.md
└── tasks.md              # Fase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/
├── tolocha-core/src/
│   ├── release.rs                        # C: versión publicada, comparación, texto de novedades
│   ├── guide/{mod,xmltv,matching,schedule}.rs  # A
│   ├── m3u.rs, library.rs                # A: dirección de la guía
│   ├── sync/{clock,item,merge}.rs        # B y D: marcas y combinación
│   └── ports.rs, testing.rs
├── tolocha-net/src/lib.rs                # C: tiempos de descarga de archivos grandes
├── tolocha-store/src/
│   ├── guide.rs                          # A: archivo por lista
│   ├── changes.rs, backup.rs             # B y D
│   ├── secrets.rs                        # A: SecretId
│   └── migrations/{0004_guide,0005_sync}.sql
├── tolocha-sync/                         # B, crate nuevo: discovery, pairing, channel, session
├── tolocha-ui/
│   ├── src/controllers/{about,guide,sharing,backup}.rs
│   ├── src/{input,models,present,file_picker}.rs, controllers/{settings,player,browse,context_menu,playlist_form}.rs
│   ├── ui/views/{about,channel_guide,guide_grid,sharing,backup}.slint
│   └── ui/components/{channel_row,programme_cell,code_input}.slint, i18n/
└── tolocha-app/src/
    ├── app/{about,guide,sharing,backup}.rs, guide_worker.rs
    └── platform/{mod,android,linux,windows}.rs   # abrir enlaces, instalar, multicast
platform/android/app/src/main/            # AndroidManifest.xml y TolochaActivity.kt
fuzz/fuzz_targets/{parse_xmltv,sync_message,backup_file}.rs
scripts/{release-server.py,make-guide.py}
README.md, CHANGELOG.md, docs/{uso,android,identidad-visual}.md
```

**Structure Decision**: se mantiene el workspace y se añade `tolocha-sync`, porque reúne red entrante y cifrado, que no caben ni
en `tolocha-net` (descargas) ni en el núcleo (sin red). La combinación queda en el núcleo, donde la usan el intercambio y la copia.

## Orden recomendado

Todo se publica junto; el orden solo reparte el trabajo y el riesgo. Cada bloque queda probado antes de empezar el
siguiente.

**«Acerca de» (C)**: `release` en el núcleo → página y comprobación → aviso opcional → descarga e instalación en Android.
La 0.5.0 aún se instala a mano; la primera actualización desde la aplicación será de la 0.5.0 a la siguiente, así que se ensaya
antes con dos APK firmados con la misma clave y `release-server.py`.

**Guía (A)**: `SecretId` y migración 0004 → lector y asociación → archivo e hilo → «ahora» en listas y panel (historia
1) → programación del canal (2) → parrilla (3).

**Copia y datos compartidos (D y B)**: la **prueba de descubrimiento** entre un PC por cable, un móvil y la
caja por wifi (R-67) decide si hace falta `mdns-sd`. Se hace cuanto antes y, como tarde, antes de programar el descubrimiento; no
bloquea la copia de seguridad. Orden: marcas y migración 0005 → combinación → copia de seguridad (historia 8), que ejercita la
combinación sin red → unión y canal → intercambio (4) → progreso e historial (5).

## Riesgos

| Riesgo | Efecto | Respuesta |
|---|---|---|
| El router no pasa multicast | Los dispositivos no se encuentran | Prueba previa y alternativa `mdns-sd` (R-67) |
| Verificación de desarrolladores de Google en 2027 | Android rechazaría instalar o actualizar el APK | Registrar el paquete; decisión del usuario (R-55) |
| Subir `targetSdk` a 37 | Se perdería el acceso a la red local | Pedir `ACCESS_LOCAL_NETWORK` en ese momento (R-67) |
| Guía enorme en la caja | Carga lenta o sin espacio | Solo canales de la lista y límites (R-57); medir en la caja |
| Un bloque se retrasa | Retrasa toda la 0.5.0 | Se trabajan en orden y el último es el más arriesgado: datos compartidos se podría dejar fuera sin tocar los demás, solo si el usuario lo decide |
| Fallo en la combinación | Pérdida de datos en todos los dispositivos | Pruebas de propiedades y copia de la base de datos antes de migrar desde la 0.4.0 y antes de la primera unión |

## Complexity Tracking

Sin violaciones. Dos decisiones añaden peso y se justifican:

| Decisión | Por qué hace falta | Alternativa más simple descartada |
|---|---|---|
| Crate `tolocha-sync` | Aísla red entrante y cifrado de lo demás | Ponerlo en `tolocha-app`: no se podría probar sin la aplicación |
| `spake2` además de `snow` | Un código de 8 dígitos sin él se averigua sin conexión en segundos | Código de 16 caracteres, inviable con el mando |
