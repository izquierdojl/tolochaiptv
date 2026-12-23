# Ramas y versiones

## Ramas

- **`dev`**: rama de integración. El trabajo diario se sube aquí. Las subidas no ejecutan ningún
  workflow: las comprobaciones se pasan en local.
- **`main`**: lo publicado. Solo recibe `dev` cuando se decide sacar una versión, mediante una
  pull request. Es ahí donde se ejecutan la CI, los benchmarks, el fuzzing y la compilación del APK.
- **Etiqueta `vX.Y.Z`** sobre `main`: genera los paquetes (AppImage, Flatpak, `.deb`, `.rpm`,
  `.msi` y APK firmado) y publica la release.

Nunca se fuerza una subida (`--force`) a `main` ni a `dev`.

## Protección de `main`

La regla `main` del repositorio (Settings → Rules) no tiene excepciones, tampoco para
administradores:

- Solo se cambia mediante pull request (sin aprobaciones obligatorias).
- No admite subidas forzadas ni borrado.
- Para fusionar tienen que pasar `Only from dev`, `Linux (fmt, clippy, tests, coverage)` y
  `cargo-deny (licenses, advisories)`.

`Only from dev` (`.github/workflows/main-guard.yml`) falla si la PR no viene de la rama `dev` de
este repositorio. Una corrección urgente también pasa por `dev`. Si se cambia el nombre de uno de
esos trabajos, hay que cambiarlo también en la regla.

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
2. Pasar en local las comprobaciones, que no gastan minutos de GitHub Actions:
   `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` y
   `cargo test --workspace`.
3. Abrir una PR de `dev` a `main`, o marcar como lista la que esté en borrador, y esperar a que
   pasen todos los workflows. Si algo falla, devolverla a borrador, decidir las correcciones,
   subirlas y marcarla de nuevo como lista.
4. Fusionarla, poner la etiqueta `vX.Y.Z` en `main` y subirla.
5. GitHub genera los paquetes y publica la release sola, con la sección del changelog como novedades. Si
   falta un paquete o el APK no va firmado, la deja en borrador y el workflow falla.

## Qué dispara la integración continua

- Subir a `dev`: nada.
- Pull request en borrador: nada (los trabajos aparecen como omitidos).
- Pull request lista para revisión: todos los workflows, y de nuevo con cada subida mientras siga
  lista. Si la PR entera solo toca documentación (`**/*.md`, `docs/`, `specs/`, `.specify/`,
  `.claude/` y `LICENSE`), solo se ejecuta la CI.
- `Only from dev` se ejecuta en toda PR hacia `main`, también en borrador; tarda segundos.
- Las versiones (etiqueta `v*`) y el fuzz semanal no dependen de lo anterior.

Los fallos propios de Windows, la cobertura y `cargo-deny` solo se ven en la pull request.
