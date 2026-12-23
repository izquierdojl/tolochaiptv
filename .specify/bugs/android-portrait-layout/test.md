# Bug Verification: Android en vertical cortaba botones

- **Slug**: android-portrait-layout
- **Tested**: 2026-12-23
- **Assessment**: ./assessment.md
- **Fix**: ./fix.md
- **Result**: verified

## Summary

En el emulador la aplicación se mantiene en horizontal y el formulario de lista se puede completar. No
hay regresiones en las comprobaciones automáticas. El usuario da la corrección por buena.

## Checks Performed

| Check | Command / Action | Result | Notes |
|-------|------------------|--------|-------|
| Reproduction (post-fix) | Emulador Android 37, pasos manuales | pass | Hecho al aplicar la corrección (ver fix.md); no repetido ahora |
| New / updated tests | `cargo test --workspace` (`form_scroll.rs`) | pass | |
| Regression suite | `cargo test --workspace` | pass | 505 pasadas, 0 fallidas |
| Lint / type-check | `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --all --check` | pass | |

## Output Excerpts

`test the_focused_field_or_button_is_visible ... ok`

## Residual Risks

- Sin probar en un móvil real, ni el formulario en escritorio y con mando en la TV box.
- Sin comprobar en horizontal: búsqueda, diálogos, teclado numérico y textos en español.
- Las tabletas con Android 16 o posterior siguen girando a vertical.

## Recommendation

Cerrar el bug. Si aparece algún problema, el usuario lo comunicará.
