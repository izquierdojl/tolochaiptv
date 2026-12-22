# Changelog

Todos los cambios relevantes de este proyecto se documentan en este archivo.

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa
[Versionado Semántico](https://semver.org/lang/es/).

## [Unreleased]

### Fixed

- Un canal ya no se queda en «Cargando…» ni se corta a los 10 segundos, ni deja así a los
  siguientes, tras cambiar de canal muy rápido, salir del reproductor nada más abrirlo o abrir
  una URL que devuelve otra lista M3U.

## [0.2.0] - 2026-12-22

### Added

- Android: las credenciales (usuario, contraseña o token de las listas) se guardan cifradas con una
  clave del Android Keystore, en lugar de en un archivo privado.
- Las credenciales que una versión anterior dejó en `secrets.json` pasan solas al almacén seguro del
  sistema (Android, Linux y Windows) cuando este responde; el archivo se borra solo si todas se
  han comprobado.
- Mensajes específicos cuando el certificado HTTPS de un servidor no es válido (caducado, de otro
  servidor, autofirmado o de una autoridad no reconocida); la aplicación no ofrece continuar.
- Diagnóstico: `--mem` (memoria propia cada 5 s, en Linux y Android) y `--video-sync` (modo de
  sincronización del vídeo; con `--fps` registra los contadores de temporización). Los nombres de
  los campos de las líneas de medida son estables dentro de una versión menor.
- `--display-fps` pasa a mpv la tasa de refresco de la pantalla para `--video-sync display-resample`;
  en Android se lee del sistema.
- Android: las opciones de diagnóstico se pasan con el extra `tolocha.args` del intent y los
  resultados salen por `logcat` (etiqueta `TolochaIPTV`).
- Android: el APK de lanzamiento se firma con la clave del proyecto (secretos de GitHub); sin la
  clave, o en un pull request, se construye el de depuración. `versionCode` crece con la versión.
- Guía para Android y Android TV (`docs/android.md`) y script que genera la batería de canales de
  prueba (`scripts/make-battery.sh`).

### Changed

- Android: solo se admiten dispositivos de 64 bits (ARM de 64 bits y x86_64). ARM de 32 bits queda
  descartado.
- Los informes de `--bench-startup` y `--bench-zap` también se registran con el prefijo `bench`.
- CI: las subidas a `dev` y los pull requests en borrador no ejecutan ningún workflow, y los pull
  requests que solo tocan documentación tampoco.
- CI: el fuzzing semanal dura 15 minutos en lugar de una hora.

### Fixed

- El botón «Añadir lista» de la gestión de listas abre el formulario aunque ya haya listas.
- `fuzz.yml` tenía `workflow_dispatch` dentro del bloque `concurrency` y GitHub lo rechazaba en cada
  push.

## [0.1.0] - 2026-12-21

### Added

- Listas M3U por URL o archivo, varias a la vez, con actualización manual, al arrancar o diaria, y
  copia guardada para usarlas sin conexión.
- Navegación por grupos, búsqueda tolerante a erratas, favoritos ordenables e historial.
- Reproducción con libmpv: zapping, número de canal, panel con estado, reconexión automática.
- Logotipos de canal con caché en disco.
- Ajustes de idioma (español e inglés), canal al arrancar y grupos ocultos.
- Manejo completo con ratón, teclado, táctil y cruceta.
- APK de depuración para Android (ARM de 64 bits y x86_64): importa listas por URL o con el selector
  de documentos, reproduce con decodificación por hardware cuando el dispositivo la ofrece y
  entiende las teclas de canal, buscar e información del mando. No funciona en sistemas de 32 bits.
- Credenciales en el almacén seguro del sistema (en Android, todavía en un fichero privado de la
  app) y fuera de los registros.
- Modos de diagnóstico `--fps`, `--bench-startup` y `--bench-zap`.
- Paquetes AppImage, Flatpak, `.deb`, `.rpm` e instalador `.msi` para Windows.
- Workspace de Cargo con los crates `tolocha-core`, `tolocha-store`, `tolocha-net`,
  `tolocha-player`, `tolocha-ui` y `tolocha-app`.
- Configuración de CI: formato, clippy, cargo-deny, tests, cobertura, fuzzing y benchmarks.
