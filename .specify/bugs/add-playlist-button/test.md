# Bug Verification: El botón «Añadir lista» no abre el formulario si ya hay listas

- **Slug**: add-playlist-button
- **Tested**: 2026-12-22
- **Assessment**: ./assessment.md
- **Fix**: ./fix.md
- **Result**: verified

## Summary

El fallo se reprodujo con el puntero en la versión anterior al arreglo (`1d0c0bf`) y ya no se
reproduce en `1776b52`. No se han visto regresiones.

## Checks Performed

| Check | Command / Action | Result | Notes |
|-------|------------------|--------|-------|
| Control (pre-fix) | Con una lista, clic en «+ Añadir lista» | fail (esperado) | Vuelve a la vista de canales |
| Reproduction (post-fix) | El mismo clic | pass | Se abre el formulario |
| Cancelar | Clic en «Cancelar» | pass | Vuelve a la gestión de listas |
| Segunda lista | Escribir la URL y «Guardar» | pass | Quedan dos listas y la nueva es la activa |
| Foco en «Eliminar» | Clic en «+ Añadir lista» | pass | Se abre el formulario, sin confirmación de borrado |
| Ruta de teclado | Flecha arriba hasta el botón y `Return` | pass | Se abre el formulario |
| New / updated tests | `cargo test --workspace` | pass | Incluye `pointer_add_opens_the_form_wherever_the_focus_is` |
| Regression suite | `cargo test --workspace` (`RUSTFLAGS="-D warnings"`) | pass | 312 pasan, 0 fallan, con un directorio de compilación nuevo |
| Lint / type-check | `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` | pass | Sin diferencias ni avisos |

La comprobación en la aplicación se hizo con compilaciones de depuración en un entorno aislado:
`kwin_wayland --virtual`, `Xwayland` propio, renderer `winit-software`, datos y bus D-Bus
separados, lista M3U local y eventos XTEST.

## Output Excerpts

```text
312 passed 0 failed 0 ignored
test pointer_add_opens_the_form_wherever_the_focus_is ... ok
test switcher_opens_on_the_active_playlist_and_activates ... ok
```

La primera ejecución de `cargo test --workspace` sobre `target/` falló antes de probar nada:

```text
Slint compilation failed: Error reading directory
".../.claude/worktrees/fix-add-playlist/crates/tolocha-ui/i18n": No such file or directory
```

## Residual Risks

- No se ha probado en pantalla táctil, Android ni Windows, ni con mando. El código corregido es
  común a todas las plataformas.
- La conexión de `mod.rs` sigue sin prueba automática; solo se ha comprobado a mano.
- `target/` guarda la ruta de un worktree que ya no existe. `cargo clean -p tolocha-ui` debería
  resolverlo (no se ha ejecutado).

## Recommendation

Cerrar el bug: verificado de extremo a extremo en Linux.
