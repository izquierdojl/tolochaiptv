# Bug Verification: icono de la aplicación en la ventana de Windows

- **Slug**: windows-title-icon
- **Tested**: 2026-12-23
- **Assessment**: ./assessment.md
- **Fix**: ./fix.md
- **Result**: partial

## Summary

Las comprobaciones automáticas pasan, pero la reproducción en Windows no se ha hecho. El usuario da la
corrección por buena e informará si hay algún problema.

## Checks Performed

| Check | Command / Action | Result | Notes |
|-------|------------------|--------|-------|
| Reproduction (post-fix) | Abrir la aplicación en Windows | not-run | No hay equipo Windows aquí |
| Icono en Linux con X11 | `_NET_WM_ICON` de la ventana | pass | Hecho al aplicar la corrección (ver fix.md) |
| New / updated tests | `cargo test --workspace` (`window_icon.rs`) | pass | |
| Regression suite | `cargo test --workspace` | pass | 505 pasadas, 0 fallidas |
| Lint / type-check | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | pass | |

## Output Excerpts

`test the_window_has_an_icon ... ok`

## Residual Risks

- Sin probar en Windows: barra de título, barra de tareas y Alt+Tab.
- A 16 px el emblema puede verse borroso.
- El `.exe` sigue sin icono incrustado (defecto aparte).

## Recommendation

Aceptado por el usuario sin prueba en Windows. Revisar al instalar la próxima versión.
