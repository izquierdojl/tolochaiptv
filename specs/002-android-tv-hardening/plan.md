# Implementation Plan: Endurecimiento y validación en Android TV

**Branch**: `002-android-tv-hardening` (sin rama propia: se trabaja en `dev`) | **Date**: 2026-12-21 |
**Spec**: [spec.md](./spec.md)

**Input**: Feature specification from `specs/002-android-tv-hardening/spec.md`

## Summary

Hacer fiable la aplicación Android en una caja Android TV de 64 bits y dejar validado lo publicado
en la 0.1.0. El trabajo de código es pequeño y concreto:

1. **Credenciales**: usar en Android el almacén `android-native-keyring-store` (Android Keystore +
   SharedPreferences cifradas), que encaja con el `keyring-core` actual, y migrar automáticamente
   las credenciales del archivo privado al almacén seguro en cuanto este responda (en todas las
   plataformas).
2. **HTTPS**: distinguir los fallos de certificado de los de red con un error nuevo
   (`FetchError::Certificate`) y su mensaje; la verificación sigue siendo estricta y sin
   excepciones.
3. **Medidas en Android**: llevar a Android las opciones de diagnóstico de escritorio (`--fps`,
   `--bench-startup`, `--bench-zap`) mediante un extra del intent, añadir `--mem` (memoria propia)
   y `--video-sync` (para el spike de sincronización), y enviar los registros a logcat.
4. **Paquete firmado**: tipo de construcción `release` en Gradle, firmado con la clave aportada como
   secretos de GitHub; sin secretos se construye el de depuración.
5. **Validación**: guía de validación de esta especificación (batería de canales, informe por
   dispositivo y matriz de paridad), que el usuario ejecuta en su hardware.

## Technical Context

**Language/Version**: Rust 1.100.1 (edición 2024); Kotlin integrado en AGP 9.3.1 para la actividad
Android.

**Primary Dependencies**: las del MVP (Slint 1.19.1, libmpv2 7.0.1 + mpv 0.42.0, ureq 3.6 con
rustls, keyring-core 1.1, jni 0.22, android-activity 0.6.2). Nuevas, solo en Android:
`android-native-keyring-store` 2.0 y `android_logger` 0.15 (research R-21, R-25).

**Storage**: SQLite y snapshot del MVP sin cambios de esquema; secretos en Android Keystore +
SharedPreferences cifradas (`io.github.izquierdojl.tolochaiptv`), con migración desde
`secrets.json`.

**Testing**: `cargo test --workspace` (pruebas de migración de secretos con un almacén falso de
`keyring-core`, prueba del mapeo de errores TLS), `cargo ndk … clippy`, emulador x86_64 para lo
automatizable y la caja real para lo que exige hardware.

**Target Platform**: Android 8.0+ (API 26) solo `arm64-v8a` y `x86_64`; Linux X11/Wayland y
Windows 10+ para la validación de la guía rápida.

**Project Type**: aplicación de escritorio y TV (workspace Cargo + proyecto Gradle mínimo).

**Performance Goals**: los del MVP (60 fps de interfaz, arranque < 1 s, cambio de canal < 1,5 s);
esta especificación los mide en la caja, no los cambia.

**Constraints**: memoria propia < 180 MB en reposo y < 250 MB a 1080p (constitución 1.2.0; único
criterio que bloquea, FR-005b); cero telemetría (los diagnósticos solo escriben en el registro
local); la clave de firma nunca en el repositorio ni en los registros.

**Scale/Scope**: listas de hasta 50.000 canales; una caja de referencia de 2 GB; cuatro plataformas
de validación.

## Constitution Check

*GATE: Must pass before Phase 0 research. Re-check after Phase 1 design.*

| Principio | Cómo lo cumple el diseño | Estado |
|---|---|---|
| I. Rendimiento | Se mide en la caja con las mismas herramientas del MVP llevadas a Android; `--mem` usa el mismo criterio (RssAnon) que la constitución; los diagnósticos están apagados por defecto y no cuestan nada si no se piden | ✅ |
| II. Rust seguro | Sin `unsafe` nuevo: el almacén de Android hace su JNI internamente y la lectura del extra del intent reutiliza el `JavaVM` y la actividad del módulo `platform::android` con las APIs seguras de `jni`; sin `unwrap`/`expect` en producción | ✅ |
| III. Capas desacopladas | `FetchError::Certificate` vive en el puerto de `tolocha-core`; la migración de secretos vive en `tolocha-store` detrás de `SecretStore`; el almacén concreto lo elige `tolocha-app::platform` | ✅ |
| IV. Calidad test-first | Pruebas antes del código para la migración (casos: vacío, varios, fallo a medias, reintento) y para el mapeo de errores TLS; el resto es validación manual documentada | ✅ |
| V. Paridad de entrada | Sin vistas nuevas; la matriz de paridad del MVP se completa en las cuatro plataformas | ✅ |
| VI. Multiplataforma | Android solo 64 bits por decisión del usuario; la migración de secretos y el error de certificado benefician a todas las plataformas | ✅ |
| VII. Privacidad | Secretos en el almacén del sistema también en Android; el archivo en claro desaparece tras migrar; los diagnósticos escriben solo en el registro local, nunca URLs con credenciales (`RedactedUrl`); certificados no reconocidos siempre rechazados | ✅ |
| VIII. Simplicidad | Dos dependencias nuevas, solo en Android y justificadas en research.md (R-21, R-25); sin componente Kotlin nuevo para TLS (se descarta `rustls-platform-verifier` en Android, R-22) | ✅ |
| IX. Robustez | La migración es idempotente y no borra el archivo hasta que todas las entradas se han leído de vuelta del almacén; un fallo de certificado no toca el snapshot anterior | ✅ |
| X. Identidad visual | Solo un mensaje de error nuevo con los estilos existentes | ✅ |

**Resultado**: se supera la puerta sin violaciones. Revaluado tras la Fase 1: sin cambios, ✅.

## Project Structure

### Documentation (this feature)

```text
specs/002-android-tv-hardening/
├── plan.md              # Este archivo
├── research.md          # Fase 0: decisiones R-20 a R-28
├── data-model.md        # Fase 1: secretos, error de certificado, informe de validación
├── quickstart.md        # Fase 1: guía de validación en la caja y en las cuatro plataformas
├── contracts/
│   ├── diagnostics.md   # Opciones de diagnóstico y cómo pasarlas en Android
│   └── release-signing.md # Secretos de GitHub y comportamiento de la construcción
├── checklists/requirements.md
└── tasks.md             # Fase 2 (/speckit-tasks)
```

### Source Code (repository root)

```text
crates/
├── tolocha-core/src/ports.rs            # FetchError::Certificate(CertificateProblem)
├── tolocha-net/src/lib.rs               # map_error: rustls::Error → Certificate
├── tolocha-store/src/secrets.rs         # migrate_file_to_system() en open_secret_store
├── tolocha-ui/ui/…                      # texto del mensaje de certificado (es/en)
└── tolocha-app/
    ├── Cargo.toml                       # android-native-keyring-store, android_logger (solo Android)
    └── src/
        ├── lib.rs                       # android_main: logger, argumentos del intent, --mem, --video-sync
        ├── app/player.rs                # --video-sync y estadísticas de sincronía
        └── platform/android.rs          # keyring_store() real, intent_args()
platform/android/
├── app/build.gradle.kts                 # signingConfigs.release desde variables de entorno, versionCode
└── scripts/build-apk.sh                 # --release: assembleRelease si hay clave
.github/workflows/
├── android.yml                          # entrada `release` y secretos opcionales
└── release.yml                          # pasa los secretos al job Android
docs/
└── android.md                           # instalación, 64 bits, paso de depuración a lanzamiento
```

**Structure Decision**: se mantiene la estructura del MVP; no hay crates ni módulos nuevos. Los
informes de validación se guardan en `specs/002-android-tv-hardening/validation.md`.

## Complexity Tracking

Sin violaciones que justificar.
