# Changelog

Todos los cambios relevantes de este proyecto se documentan en este archivo.

El formato sigue [Keep a Changelog](https://keepachangelog.com/es-ES/1.1.0/) y el proyecto usa
[Versionado Semántico](https://semver.org/lang/es/).

## [Unreleased]

## [0.1.0] - sin publicar

### Added

- Listas M3U por URL o archivo, varias a la vez, con actualización manual, al arrancar o diaria, y
  copia guardada para usarlas sin conexión.
- Navegación por grupos, búsqueda tolerante a erratas, favoritos ordenables e historial.
- Reproducción con libmpv: zapping, número de canal, panel con estado, reconexión automática.
- Logotipos de canal con caché en disco.
- Ajustes de idioma (español e inglés), canal al arrancar y grupos ocultos.
- Manejo completo con ratón, teclado, táctil y cruceta.
- Credenciales en el almacén seguro del sistema y fuera de los registros.
- Modos de diagnóstico `--fps`, `--bench-startup` y `--bench-zap`.
- Recetas de AppImage, Flatpak, `.deb`, `.rpm` e instalador `.msi` para Windows.
- Workspace de Cargo con los crates `tolocha-core`, `tolocha-store`, `tolocha-net`,
  `tolocha-player`, `tolocha-ui` y `tolocha-app`.
- Configuración de CI: formato, clippy, cargo-deny, tests, cobertura, fuzzing y benchmarks.
