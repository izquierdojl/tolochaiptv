# Ramas y versiones

## Ramas

- **`dev`**: rama de integración. El trabajo diario se sube aquí. Cada subida ejecuta solo la CI
  ligera (formato, clippy y tests).
- **`main`**: lo publicado. Solo recibe `dev` cuando se decide sacar una versión, mediante una
  pull request. Esa PR ejecuta además los benchmarks, el fuzzing y la compilación del APK.
- **Etiqueta `vX.Y.Z`** sobre `main`: genera los paquetes (AppImage, Flatpak, `.deb`, `.rpm`,
  `.msi` y APK de depuración) y un borrador de release.

Nunca se fuerza una subida (`--force`) a `main` ni a `dev`.

## Qué versión toca

El proyecto sigue [Versionado Semántico](https://semver.org/lang/es/). Mientras la versión
mayor sea 0, los cambios que rompen compatibilidad suben la versión menor.

| Cambio | Sube | Ejemplo |
|---|---|---|
| Errores corregidos, documentación, infraestructura, rendimiento sin cambios visibles | **parche** (`0.1.0` → `0.1.1`) | un fallo del zapping, un workflow |
| Funcionalidades nuevas que no rompen nada (una especificación nueva) | **menor** (`0.1.x` → `0.2.0`) | EPG, grabación |
| Cambia el formato de los datos guardados, de los ajustes o de la línea de órdenes de forma incompatible | **mayor** (`0.x` → `1.0.0`; después `1.x` → `2.0.0`) | otro formato de la base de datos |

La versión está en `Cargo.toml` (`[workspace.package]`) y en `CHANGELOG.md`; se cambian en `dev`
antes de abrir la PR hacia `main`.

## Sacar una versión

1. En `dev`: pasar `[Unreleased]` del changelog a la versión nueva y subir `version` en `Cargo.toml`.
2. Abrir una PR de `dev` a `main` y esperar a que pasen todos los workflows.
3. Fusionarla, poner la etiqueta `vX.Y.Z` en `main` y subirla.
4. Revisar el borrador de release y publicarlo (como pre-release mientras se prueba).

## Qué dispara la integración continua

Los cambios que solo tocan documentación (`**/*.md`, `docs/`, `specs/`, `.specify/`, `.claude/` y
`LICENSE`) no lanzan ningún workflow al subir a `dev` ni en los pull requests: no hay nada que
compilar ni probar y se ahorran minutos de GitHub Actions. Si un commit mezcla documentación y
código, sí se ejecuta. Las versiones (etiqueta `v*`) y el fuzz semanal no se ven afectados.
