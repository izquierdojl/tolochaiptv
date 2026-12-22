# Bug Fix: El botón «Añadir lista» no abre el formulario si ya hay listas

- **Slug**: add-playlist-button
- **Fixed**: 2026-12-22
- **Assessment**: ./assessment.md
- **Status**: applied

## Summary

El clic en «+ Añadir lista» ya no activa el elemento enfocado: pone el foco en el botón y
abre el formulario, esté donde esté el foco.

## Changes

| File | Change | Notes |
|------|--------|-------|
| `crates/tolocha-ui/src/controllers/playlists.rs` | modified | nuevo `PlaylistsView::select_add()` |
| `crates/tolocha-app/src/app/mod.rs` | modified | `lists.on_add` usa `select_add` |
| `crates/tolocha-ui/tests/manage.rs` | added test | foco en la lista activa y en «Eliminar» |

## Tests Added or Updated

- `crates/tolocha-ui/tests/manage.rs::pointer_add_opens_the_form_wherever_the_focus_is` —
  `select_add()` devuelve `Add` y deja el foco en el botón, sin ejecutar el botón de fila
  enfocado.

## Local Verification

- `cargo fmt --all --check` → sin diferencias
- `cargo clippy --workspace --all-targets -- -D warnings` → sin avisos
- `cargo test --workspace` (con `RUSTFLAGS="-D warnings"`) → 312 pasan, 0 fallan
- Manual: no se ha pulsado el botón en la aplicación en marcha.

## Deviations from Assessment

Ninguna.

## Follow-ups

- Comprobar a mano: con una lista creada, pulsar «+ Añadir lista» abre el formulario, y
  cancelar vuelve a la gestión de listas.
- La prueba cubre el controlador, no la conexión de `mod.rs`.
